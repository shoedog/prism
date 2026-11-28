//! Shared fixtures of the old-visit observer and joined-census controls (S2-WC).
//!
//! Children come from `standin_children`, a test stand-in for the language adapters: it
//! proves only a bare-identifier argument whose reaching definition is a formal of the callable
//! that holds the call, then runs the real receipt and `NameSinks::select`.

use super::*;
use crate::algorithms::taint::sink_rules::census::{
    join, Admission, Census, Child, Decision, Parent, Refusal,
};
use crate::algorithms::taint::sink_rules::old_visits::{
    with_fixture_paths, Family, Observation, Observer, Tag, Visit,
};
use crate::algorithms::taint::{run, TaintConfig};
use prism::cpg::CpgContext;
use prism::diff::DiffInput;
use std::collections::BTreeMap;

pub(super) struct Run {
    pub(super) files: BTreeMap<String, ParsedFile>,
    pub(super) admitted: Vec<Admission>,
    pub(super) observation: Observation,
}

/// Run the real taint admission with the fixture paths and the observer on.
pub(super) fn observe(
    files: &[(&str, &str, Language)],
    config: &TaintConfig,
    build_paths: impl FnOnce(&BTreeMap<String, ParsedFile>) -> Vec<FlowPath>,
) -> Run {
    let files: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|&(name, source, language)| {
            (
                name.to_string(),
                ParsedFile::parse(name, source, language).unwrap(),
            )
        })
        .collect();
    let paths = build_paths(&files);
    let ctx = CpgContext::build(&files, None);
    let diff = DiffInput::parse_unified_diff("");
    let mut observation = Observation::default();
    let mut admitted = Vec::new();
    with_fixture_paths(paths, || {
        let observer = Observer::enable();
        let result = run::slice(&ctx, &diff, config).unwrap();
        observation = observer.finish();
        admitted = result
            .findings
            .iter()
            .map(|f| Admission {
                input: "fixture".into(),
                variant: "baseline".into(),
                file: f.file.clone(),
                line: f.line,
                category: f.category.clone().unwrap_or_default(),
                severity: f.severity.clone(),
            })
            .collect();
    });
    drop(ctx);
    Run {
        files,
        admitted,
        observation,
    }
}

pub(super) fn config(file: &str, line: usize, extra: &[&str]) -> TaintConfig {
    TaintConfig {
        sources: vec![(file.into(), line)],
        extra_sinks: extra.iter().map(|s| s.to_string()).collect(),
        taint_from_diff: false,
        ..TaintConfig::default()
    }
}

/// The byte offset of `needle` inside the first occurrence of `context`.
pub(super) fn at(parsed: &ParsedFile, context: &str, needle: &str) -> usize {
    let base = parsed.source.find(context).expect("fixture context");
    base + context.find(needle).expect("fixture needle")
}

pub(super) fn loc(
    parsed: &ParsedFile,
    name: &str,
    offset: usize,
    kind: VarAccessKind,
    function_start_line: usize,
    width: bool,
) -> VarLocation {
    VarLocation {
        file: parsed.path.clone(),
        function: "f".into(),
        function_start_line,
        line: parsed.source[..offset].matches('\n').count() + 1,
        path: AccessPath::simple(name),
        start_byte: offset,
        end_byte: offset + if width { name.len() } else { 0 },
        kind,
    }
}

pub(super) fn flow(from: VarLocation, to: VarLocation) -> FlowPath {
    FlowPath {
        edges: vec![FlowEdge { from, to }],
        cleansed_for: BTreeSet::new(),
    }
}

/// A one-edge path `x` (def at `def_ctx`) -> `x` (use inside `use_ctx`).
pub(super) fn x_path(
    parsed: &ParsedFile,
    def: (&str, usize),
    use_at: (&str, usize),
    width: bool,
) -> FlowPath {
    let from = loc(
        parsed,
        "x",
        at(parsed, def.0, "x"),
        VarAccessKind::Def,
        def.1,
        true,
    );
    let to = loc(
        parsed,
        "x",
        at(parsed, use_at.0, "x"),
        VarAccessKind::Use,
        use_at.1,
        width,
    );
    flow(from, to)
}

pub(super) fn parent_of(visit: &Visit) -> Parent {
    Parent {
        file: visit.file.clone(),
        line: visit.line,
        family: visit.family,
        tag: visit.tag.clone(),
        span: visit.detector.expect("located visit"),
    }
}

pub(super) fn owner_node<'a>(parsed: &'a ParsedFile, node: Node<'a>) -> Node<'a> {
    owner(parsed, node)
}

/// Stand-in adapter for configured and wrapper names (see the module doc).
pub(super) fn standin_children(run: &Run, file: &str, config: &TaintConfig) -> Vec<Child> {
    let parsed = &run.files[file];
    let names = NameSinks::new(&config.extra_sinks, &[]);
    let mut out: Vec<Child> = Vec::new();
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
        let owner = owner_node(parsed, call);
        let path = &run.observation.rounds[visit.round][path_index];
        let edge = &path.edges[edge_index];
        let formals = owner
            .child_by_field_name("parameters")
            .map(|n| n.byte_range())
            .unwrap_or_default();
        let from = &edge.from;
        let proved = from.kind == VarAccessKind::Def
            && from.function_start_line == owner_line(parsed, call)
            && formals.start <= from.start_byte
            && from.end_byte <= formals.end;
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
            let decision = if proved {
                let bound = Bound::from_binder(
                    call,
                    node(parsed, call, parsed.node_text(&target)),
                    arg,
                    Role::Argument(slot),
                    detector,
                );
                let occurrence = Occurrence::from_adapter(
                    parsed,
                    (&parsed.path, visit.line),
                    owner,
                    bound,
                    arg,
                    destination_at(path, edge_index),
                );
                let rows = collect_rules(
                    parsed,
                    visit.line,
                    &admitted(parsed, &[visit.line]),
                    [occurrence],
                    |witness, rows| names.select(witness, rows),
                );
                Decision::proved(&rows)
            } else {
                Decision::Refused(Refusal::UnresolvedBinding)
            };
            out.push(Child {
                parent: parent_of(visit),
                operand: (arg.start_byte(), arg.end_byte()),
                slot: Some(slot),
                decision,
                edge: Some((visit.round, path_index, edge_index)),
            });
        }
    }
    out
}

pub(super) fn destination_at<'a, 'p>(path: &'p FlowPath, edge_index: usize) -> Provenance<'a, 'p> {
    Provenance::Path {
        path,
        edge_index,
        route: PathRoute::Destination,
        proof: PathProof::ExactPoint,
    }
}

pub(super) fn census_of(run: &Run, children: &[Child]) -> Census {
    join(&run.admitted, &run.observation, children, &run.files)
}

pub(super) const AUDIT: &str = "function f(x) {\n  audit(x);\n}\n";
pub(super) const AUDIT_AFTER_G: &str =
    "function g(x) {\n  return x;\n}\nfunction f(x) {\n  audit(x);\n}\n";

pub(super) fn audit_run(
    source: &str,
    paths: usize,
    spanless: usize,
    other_callable: bool,
) -> (Run, TaintConfig) {
    let config = config("a.js", 1, &["=audit"]);
    let f_line = if other_callable { 4 } else { 1 };
    let run = observe(
        &[("a.js", source, Language::JavaScript)],
        &config,
        |files| {
            let parsed = &files["a.js"];
            let def = if other_callable {
                ("function g(x)", 1)
            } else {
                ("function f(x)", 1)
            };
            (0..paths)
                .map(|i| x_path(parsed, def, ("audit(x)", f_line), i >= spanless))
                .collect()
        },
    );
    (run, config)
}

pub(super) fn synthetic(unlocated: usize) -> Observation {
    Observation {
        rounds: vec![Vec::new()],
        visits: (0..unlocated)
            .map(|_| Visit {
                round: 0,
                file: "a.js".into(),
                line: 2,
                family: Family::Configured,
                tag: Tag::Name("=audit".into()),
                detector: None,
                path: None,
                operand: None,
                guard: Vec::new(),
            })
            .collect(),
    }
}

pub(super) const GO_EXEC: &str = "package main\nimport \"os/exec\"\nfunc f(x string) {\n\t_ = exec.Command(\"sh\", \"-c\", x).Run()\n\t_ = exec.Command(x).Run()\n}\n";

pub(super) fn visits_of(run: &Run, family: Family) -> Vec<&Visit> {
    run.observation
        .visits
        .iter()
        .filter(|v| v.family == family)
        .collect()
}

pub(super) fn entry_in(
    tag: &Tag,
    language: &str,
    table: &str,
    call_path: &str,
    tables: &[&[prism::frameworks::SinkPattern]],
) {
    let Tag::Entry {
        language: l,
        table: t,
        ordinal,
    } = tag
    else {
        panic!("not an entry tag: {tag:?}");
    };
    assert_eq!((l.as_str(), *t), (language, table));
    let table = tables
        .iter()
        .find_map(|rows| rows.get(*ordinal).filter(|row| row.call_path == call_path));
    assert!(table.is_some(), "{call_path} at {ordinal}");
}

pub(super) const GO_GIN: &str = "package main\n\nimport \"github.com/gin-gonic/gin\"\n\nfunc handler(c *gin.Context) {\n\tc.File(c.Param(\"f\"))\n}\n";
pub(super) const GO_OPEN: &str =
    "package main\nimport \"os\"\nfunc f(x string) {\n\t_ = os.Open(x)\n}\n";
