//! The type of the operand `x` of a call `x.(T).M()` (#1155), where its declaration gives one: a
//! value in `x` has the methods of that type too (`resolution/go/asserted_operand.rs`).

use super::import_sites::GoSiteBinding;
use super::method_result_receiver::declaration_root;
use super::receiver_declaration::typed;
use super::receiver_index::{
    classify_go_receiver_expanded_with_partition, decompose_go_selector_chain,
    screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts, GoReceiverPrereqOrigin,
};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin};
use crate::resolution::go::receiver_base::enclosing_receiver;
use crate::resolution::{
    dir_of, owner_key, peel_type, GoOwnerIdentity, ReceiverClassifier, ReceiverRecovery,
    ReceiverRecoveryConfig,
};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// By file and call span, a known operand. A local entry without an owner imposes no
/// method requirements, either because the operand is empty or the local can change.
pub(crate) type GoAssertedOperands =
    BTreeMap<String, BTreeMap<(usize, usize), Option<GoOwnerIdentity>>>;

// Keep the CPG layout. '[' cannot end a Go declaration name. This marks an
// operand read by the expanded field/range reader, where the legacy direct
// ladder did not narrow the candidate pool.
fn direct_proof_only_operand(mut owner: GoOwnerIdentity) -> GoOwnerIdentity {
    owner.name.push('[');
    owner
}

pub(crate) fn decode_direct_operand(owner: &GoOwnerIdentity) -> (GoOwnerIdentity, bool) {
    let mut owner = owner.clone();
    let proof_only = owner.name.ends_with('[');
    if proof_only {
        owner.name.pop();
    }
    (owner, proof_only)
}

/// The operand of the assertion `call` is made on, and the span of the assertion.
pub(super) fn asserted_operand<'t>(
    parsed: &ParsedFile,
    call: Node<'t>,
) -> Option<(Node<'t>, (usize, usize))> {
    let assertion = unparenthesized(parsed.call_function_qualifier(&call)?)?;
    assertion_operand(assertion)
}

pub(super) fn assertion_operand(assertion: Node<'_>) -> Option<(Node<'_>, (usize, usize))> {
    (assertion.kind() == "type_assertion_expression").then_some(())?;
    let operand = unparenthesized(assertion.child_by_field_name("operand")?)?;
    Some((operand, (assertion.start_byte(), assertion.end_byte())))
}

pub(super) fn unparenthesized(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        node = node.named_child(0)?;
    }
    Some(node)
}

/// Whether the site can be a call on an asserted value, by its text.
pub(super) fn may_be_asserted(site: &CallSite) -> bool {
    let receiver = site.qualifier.as_deref();
    site.origin == CallSiteOrigin::Source && receiver.is_some_and(|text| text.contains(".("))
}

impl CallGraph {
    pub(crate) fn go_asserted_operands(
        &self,
        files: &BTreeMap<String, ParsedFile>,
        facts: &GoReceiverFacts<'_>,
        config: &ReceiverRecoveryConfig,
    ) -> GoAssertedOperands {
        let classifier = config.classifier();
        let mut out = GoAssertedOperands::new();
        for (caller, sites) in &self.calls {
            if !caller.file.ends_with(".go") || !sites.iter().any(may_be_asserted) {
                continue;
            }
            let Some(parsed) = files.get(&caller.file) else {
                continue;
            };
            let Some(fn_node) = crate::anon_owner::node_for_id(parsed, caller) else {
                continue;
            };
            for site in sites.iter().filter(|site| may_be_asserted(site)) {
                let Some(operand) = call_operand(parsed, site) else {
                    continue;
                };
                let scope = (caller.file.as_str(), parsed, fn_node, site.line);
                let owner = read_direct_operand(
                    scope,
                    operand,
                    facts,
                    classifier.as_ref(),
                    config.var_local,
                );
                if let Some(owner) = owner {
                    let file = out.entry(caller.file.clone()).or_default();
                    file.insert((site.start_byte, site.end_byte), owner);
                }
            }
        }
        if config.var_local {
            super::assertion_locals::read_local_operands(
                files,
                facts,
                classifier.as_ref(),
                &mut out,
            );
        }
        out
    }
}

pub(super) fn read_direct_operand(
    scope: (&str, &ParsedFile, Node<'_>, usize),
    operand: (Node<'_>, (usize, usize)),
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    var_local: bool,
) -> Option<Option<GoOwnerIdentity>> {
    direct_operand_type(scope, operand, facts, classifier, var_local).or_else(|| {
        let owner = operand_type(scope, operand, facts, classifier, var_local)??;
        Some(Some(direct_proof_only_operand(owner)))
    })
}

fn call_operand<'a>(parsed: &'a ParsedFile, site: &CallSite) -> Option<(Node<'a>, (usize, usize))> {
    let root = parsed.tree.root_node();
    let mut call = root.descendant_for_byte_range(site.start_byte, site.end_byte)?;
    while call.kind() != "call_expression" {
        call = call.parent().filter(|up| up.end_byte() == site.end_byte)?;
    }
    asserted_operand(parsed, call)
}

/// Read the operand at the assertion, whether the assertion directly receives the
/// call or initializes the call's receiver.
// Preserve the direct operand facts that the pre-local-assertion ladder read.
fn direct_operand_type(
    (caller_file, parsed, fn_node, line): (&str, &ParsedFile, Node<'_>, usize),
    (operand, span): (Node<'_>, (usize, usize)),
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    var_local: bool,
) -> Option<Option<GoOwnerIdentity>> {
    let recv_var = parsed.language.go_receiver_var(&fn_node);
    let ctx = GoReceiverCtx {
        parsed,
        fn_node,
        qualifier: parsed.node_text(&operand),
        receiver_expr: operand,
        call_line: line,
        call_start_byte: span.0,
        call_end_byte: span.1,
        recv_var: recv_var.as_ref().map(|name| parsed.node_text(name)),
        file_imports: facts.names.imports.get(caller_file),
        caller_file,
        names: None,
    };
    let written = match facts.names.receiver_binding(caller_file, span)? {
        GoSiteBinding::Local(kind, Some(at)) if operand.kind() == "identifier" && kind != "var" => {
            let declaration = parsed.go_declared_local(*at);
            declaration
                .written
                .filter(|_| declaration.assertion)
                .map(|(ty, _)| ty)
        }
        _ => None,
    };
    let (classification, evidence, origin) = match written {
        Some(ty) => (
            typed(
                owner_key(&peel_type(&ty)),
                None,
                ReceiverRecovery::TypeAssertion,
            ),
            Default::default(),
            GoReceiverPrereqOrigin::CallerFile,
        ),
        None => classify_go_receiver_expanded_with_partition(&ctx, classifier, facts, var_local),
    };
    let (known, screened, drop) =
        screen_go_receiver_prerequisites(&ctx, classification, origin, facts);
    if [evidence, screened]
        .iter()
        .any(|e| e.conflict || e.uncertain)
        || drop.is_some()
        || known.proof_shadowed
    {
        return None;
    }
    known.recovered?.owner_identity.map(Some)
}

pub(super) fn operand_type(
    (caller_file, parsed, fn_node, line): (&str, &ParsedFile, Node<'_>, usize),
    (operand, span): (Node<'_>, (usize, usize)),
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    var_local: bool,
) -> Option<Option<GoOwnerIdentity>> {
    let recv_var = parsed.language.go_receiver_var(&fn_node);
    let ctx = GoReceiverCtx {
        parsed,
        fn_node,
        qualifier: parsed.node_text(&operand),
        receiver_expr: operand,
        call_line: line,
        call_start_byte: span.0,
        call_end_byte: span.1,
        recv_var: recv_var.as_ref().map(|name| parsed.node_text(name)),
        file_imports: facts.names.imports.get(caller_file),
        caller_file,
        names: None,
    };
    let binding = facts.names.receiver_binding(caller_file, span)?;
    let graph = facts.satisfiers.graph();
    if let Some((base, _)) = decompose_go_selector_chain(operand, parsed) {
        let name = enclosing_receiver(base).and_then(|r| r.child_by_field_name("name"));
        if matches!(binding, GoSiteBinding::Local(kind, Some(at))
            if kind == "receiver" && name.is_some_and(|name| *at == name.start_byte()))
        {
            let owner = graph.go_receiver_field_owner(&ctx, facts).ok()?;
            return carried_operand(&ctx, facts, owner).map(Some);
        }
    }
    let written = match binding {
        GoSiteBinding::Local(kind, Some(at))
            if operand.kind() == "identifier" && kind == "range" =>
        {
            return super::assertion_range::range_value_owner(&ctx, facts, *at, var_local)
                .map(Some);
        }
        GoSiteBinding::Local(_, Some(at)) if operand.kind() == "identifier" => {
            let declared = parsed.go_declared_local(*at);
            // Use the lexical scope and imports at the type's declaration, including
            // the enclosing callable when the assertion is in a closure.
            declared
                .written
                .filter(|(_, recovery)| var_local || *recovery != ReceiverRecovery::VarDecl)
                .filter(|_| declared.call.is_none())
                .map(|(ty, recovery)| (ty, recovery, *at))
        }
        _ => None,
    };
    if written
        .as_ref()
        .is_some_and(|(ty, _, at)| empty_operand_type(&ctx, facts, ty, *at))
    {
        return Some(None);
    }
    let (classification, evidence, origin) = match written {
        Some((ty, recovery, at)) => (
            typed(owner_key(&peel_type(&ty)), None, recovery),
            Default::default(),
            GoReceiverPrereqOrigin::AssertionDeclaration(at),
        ),
        None => classify_go_receiver_expanded_with_partition(&ctx, classifier, facts, var_local),
    };
    let (known, screened, drop) =
        screen_go_receiver_prerequisites(&ctx, classification, origin, facts);
    let doubt = [evidence, screened]
        .iter()
        .any(|e| e.conflict || e.uncertain);
    if doubt || drop.is_some() || known.proof_shadowed {
        return None;
    }
    known.recovered?.owner_identity.map(Some)
}

fn empty_operand_type(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    raw: &str,
    at: usize,
) -> bool {
    let file = ctx.caller_file;
    if raw.starts_with("interface")
        && raw
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq("interface{}".chars())
    {
        return true;
    }
    if raw.trim() != "any" || facts.dot_import_files.contains(file) {
        return false;
    }
    let Some(scope) = declaration_root(ctx.parsed.tree.root_node(), at) else {
        return false;
    };
    if ctx.parsed.go_type_parameter_binds_receiver(&scope, "any")
        || ctx.parsed.go_local_type_shadows(&scope, "any", at)
    {
        return false;
    }
    facts.names.profiles.get(file).is_some_and(|profile| {
        !facts.declaration_kinds.contains_key(&GoOwnerIdentity {
            package_dir: dir_of(file).to_owned(),
            package_clause: profile.package_clause.clone(),
            name: "any".to_owned(),
        })
    })
}

pub(super) fn carried_operand(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    owner: GoOwnerIdentity,
) -> Option<GoOwnerIdentity> {
    let field = typed(
        owner.name.clone(),
        Some(owner),
        ReceiverRecovery::FieldTyped,
    );
    screen_go_receiver_prerequisites(ctx, field, GoReceiverPrereqOrigin::CarriedOwner, facts)
        .0
        .recovered?
        .owner_identity
}
