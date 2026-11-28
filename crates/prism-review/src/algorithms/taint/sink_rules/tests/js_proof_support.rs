//! Fixtures of the JS-family local identity adapter rows (S2-JS Part 1).
//!
//! The paths are injected, labeled as such, except in the two audit rows, whose edges come from
//! the observed admission run. Every decision under test is the adapter's (`js_proof`).

use super::census_support::{parent_of, Run};
use super::*;
use crate::algorithms::taint::sink_rules::census::{Child, Decision, Refusal};
use crate::algorithms::taint::sink_rules::js_proof::{
    bind, prove, Input, ProofRefusal, SiteGuards, StableWitness,
};
use crate::algorithms::taint::sink_rules::old_visits::{Family, Tag};
use crate::algorithms::taint::TaintConfig;
use crate::algorithms::taint_sinks::SinkClassifier;

pub(super) fn parse(source: &str, language: Language) -> ParsedFile {
    let name = match language {
        Language::JavaScript => "a.js",
        Language::TypeScript => "a.ts",
        _ => "a.tsx",
    };
    let parsed = ParsedFile::parse(name, source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    parsed
}

/// Parse without requiring a clean tree (recovery rows).
pub(super) fn parse_lenient(source: &str) -> ParsedFile {
    ParsedFile::parse("a.js", source, Language::JavaScript).unwrap()
}

/// Every named leaf node with this text, whatever its kind, in source order.
pub(super) fn tokens_named<'a>(parsed: &'a ParsedFile, text: &str) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(current) = stack.pop() {
        if current.is_named() && current.child_count() == 0 && parsed.node_text(&current) == text {
            found.push(current);
        }
        let mut cursor = current.walk();
        let children: Vec<_> = current.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    found
}

/// Every `identifier` node with this text, in source order.
pub(super) fn identifiers<'a>(parsed: &'a ParsedFile, text: &str) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(current) = stack.pop() {
        if current.kind() == "identifier" && parsed.node_text(&current) == text {
            found.push(current);
        }
        let mut cursor = current.walk();
        let children: Vec<_> = current.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    found
}

/// The operation, target and role a read feeds, when it is a direct argument or assigned value.
pub(super) fn operation_of<'a>(read: Node<'a>) -> Option<(Node<'a>, Node<'a>, Role<'a>)> {
    let parent = read.parent()?;
    let target_of = |head: Node<'a>| match head.kind() {
        "member_expression" => head.child_by_field_name("property"),
        _ => Some(head),
    };
    match parent.kind() {
        "arguments" => {
            let call = parent.parent()?;
            let target = target_of(call.child_by_field_name("function")?)?;
            let mut cursor = parent.walk();
            let slot = parent
                .named_children(&mut cursor)
                .filter(|node| node.kind() != "comment")
                .position(|node| node == read)?;
            Some((call, target, Role::Argument(slot)))
        }
        "assignment_expression" if parent.child_by_field_name("right") == Some(read) => {
            let target = target_of(parent.child_by_field_name("left")?)?;
            Some((parent, target, Role::AssignmentValue))
        }
        _ => None,
    }
}

pub(super) fn site_for<'a>(
    parsed: &'a ParsedFile,
    read: Node<'a>,
) -> Result<Bound<'a>, ProofRefusal> {
    let (operation, target, role) = operation_of(read).expect("fixture read feeds an operation");
    bind(parsed, operation, target, role, FLAT)
}

/// Bind the read's site, then prove it from `path`'s edge 0 at physical line `line`.
pub(super) fn prove_read<'a, 'p>(
    parsed: &'a ParsedFile,
    line: usize,
    read: Node<'a>,
    path: &'p FlowPath,
) -> Result<Occurrence<'a, 'p>, ProofRefusal> {
    prove_with(parsed, line, read, path, &SiteGuards::default())
}

pub(super) fn prove_with<'a, 'p>(
    parsed: &'a ParsedFile,
    line: usize,
    read: Node<'a>,
    path: &'p FlowPath,
    guards: &SiteGuards,
) -> Result<Occurrence<'a, 'p>, ProofRefusal> {
    let site = site_for(parsed, read)?;
    let input = Input::Edge {
        path,
        edge_index: 0,
    };
    prove(parsed, (&parsed.path, line), site, read, input, guards)
}

/// Whether the receipt accepts the witness on its admitted key.
pub(super) fn accepted(parsed: &ParsedFile, line: usize, witness: Occurrence<'_, '_>) -> bool {
    collect_rules(
        parsed,
        line,
        &admitted(parsed, &[line]),
        [witness],
        select_eval,
    )
    .len()
        == 1
}

pub(super) fn reason(result: Result<Occurrence<'_, '_>, ProofRefusal>) -> Refusal {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(refusal) => refusal.census_reason(),
    }
}

/// The nominal flat classifier's verdict on a target token.
pub(super) fn nominal(parsed: &ParsedFile, target: Node<'_>) -> Option<(&'static str, String)> {
    let text = parsed.node_text(&target);
    SinkClassifier::default()
        .classify(&parsed.path, parsed, target, text, &["exec", "get_user"])
        .map(|hit| (hit.rule(), hit.cwe().unwrap_or("none").to_string()))
}

/// The adapter's children for the configured and wrapper visits of a run, from the real
/// observed edges: identifier arguments only, as the former stand-in did.
pub(super) fn js_children(run: &Run, file: &str, config: &TaintConfig) -> Vec<Child> {
    let parsed = &run.files[file];
    let names = NameSinks::new(&config.extra_sinks, &[]);
    let mut out = Vec::new();
    for visit in &run.observation.visits {
        if !matches!(visit.family, Family::Configured | Family::Wrapper) {
            continue;
        }
        let (Some(span), Some((path_index, Some(edge_index)))) = (visit.detector, visit.path)
        else {
            continue;
        };
        let target = parsed
            .tree
            .root_node()
            .descendant_for_byte_range(span.0, span.1)
            .unwrap();
        let call = successors(Some(target), Node::parent)
            .find(|n| n.kind() == "call_expression")
            .unwrap();
        let arguments = call.child_by_field_name("arguments").unwrap();
        let path = &run.observation.rounds[visit.round][path_index];
        let mut cursor = arguments.walk();
        for (slot, arg) in arguments.named_children(&mut cursor).enumerate() {
            if arg.kind() != "identifier" {
                continue;
            }
            let detector = match visit.tag.clone() {
                Tag::Name(name) if visit.family == Family::Wrapper => {
                    Detector::Wrapper(Box::leak(name.into_boxed_str()))
                }
                Tag::Name(name) => Detector::Configured(Box::leak(name.into_boxed_str())),
                _ => unreachable!(),
            };
            let decision = match bind(parsed, call, target, Role::Argument(slot), detector)
                .and_then(|site| {
                    let input = Input::Edge { path, edge_index };
                    let key = (parsed.path.as_str(), visit.line);
                    prove(parsed, key, site, arg, input, &SiteGuards::default())
                }) {
                Ok(occurrence) => {
                    let rows = collect_rules(
                        parsed,
                        visit.line,
                        &admitted(parsed, &[visit.line]),
                        [occurrence],
                        |witness, rows| names.select(witness, rows),
                    );
                    Decision::proved(&rows)
                }
                Err(refusal) => Decision::Refused(refusal.census_reason()),
            };
            out.push(Child {
                parent: parent_of(visit),
                operand: Some((arg.start_byte(), arg.end_byte())),
                slot: Some(slot),
                decision,
                edge: Some((visit.round, path_index, edge_index)),
            });
        }
    }
    out
}

/// A stable-local provenance whose witness is minted for `reached` (and the edge's own source
/// and destination), bound to this parse, the read's callable and the edge.
pub(super) fn stable<'p>(
    parsed: &ParsedFile,
    path: &'p FlowPath,
    edge_index: usize,
    reached: Node<'_>,
) -> Provenance<'static, 'p> {
    let edge = &path.edges[edge_index];
    let span = |node: Node<'_>| (node.start_byte(), node.end_byte());
    let witness = StableWitness::for_test(
        parsed,
        owner(parsed, reached),
        edge,
        (edge.from.start_byte, edge.from.end_byte),
        span(reached),
        (edge.to.start_byte, edge.to.end_byte),
    );
    witnessed(path, edge_index, witness)
}

pub(super) fn witnessed<'p>(
    path: &'p FlowPath,
    edge_index: usize,
    witness: StableWitness,
) -> Provenance<'static, 'p> {
    Provenance::Path {
        path,
        edge_index,
        route: PathRoute::Destination,
        proof: PathProof::JsStableLocal(witness),
    }
}

pub(super) fn line_of(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

/// The adapter's refusal for `read`, proved from an edge out of `from`.
pub(super) fn refusal_from<'a>(
    parsed: &'a ParsedFile,
    from: Node<'a>,
    read: Node<'a>,
) -> Option<ProofRefusal> {
    let path = path_to(parsed, from, read);
    prove_read(parsed, line_of(read), read, &path).err()
}

/// The positive control: the same edge proves the read and the receipt accepts it.
pub(super) fn assert_proved<'a>(parsed: &'a ParsedFile, from: Node<'a>, read: Node<'a>) {
    let path = path_to(parsed, from, read);
    let line = line_of(read);
    let witness = prove_read(parsed, line, read, &path)
        .unwrap_or_else(|refusal| panic!("{}: {refusal:?}", parsed.source));
    assert!(accepted(parsed, line, witness), "{}", parsed.source);
}
