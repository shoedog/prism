//! The type of the operand `x` of a call `x.(T).M()` (#1155), where its declaration gives one: a
//! value in `x` has the methods of that type too (`resolution/go/asserted_operand.rs`).

use super::import_sites::GoSiteBinding;
use super::receiver_declaration::typed;
use super::receiver_index::{
    classify_go_receiver_expanded_with_partition, decompose_go_selector_chain,
    screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts, GoReceiverPrereqOrigin,
};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin};
use crate::resolution::go::receiver_base::enclosing_receiver;
use crate::resolution::{
    owner_key, peel_type, GoOwnerIdentity, ReceiverClassifier, ReceiverRecovery,
    ReceiverRecoveryConfig,
};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// By file and call span, a known operand. A local entry without an owner imposes no
/// method requirements, either because the operand is empty or the local can change.
pub(crate) type GoAssertedOperands =
    BTreeMap<String, BTreeMap<(usize, usize), Option<GoOwnerIdentity>>>;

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
                let owner =
                    operand_type(scope, operand, facts, classifier.as_ref(), config.var_local);
                if let Some(owner) = owner {
                    let file = out.entry(caller.file.clone()).or_default();
                    file.insert((site.start_byte, site.end_byte), Some(owner));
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
pub(super) fn operand_type(
    (caller_file, parsed, fn_node, line): (&str, &ParsedFile, Node<'_>, usize),
    (operand, span): (Node<'_>, (usize, usize)),
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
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
    };
    let binding = facts.names.receiver_binding(caller_file, span)?;
    let graph = facts.satisfiers.graph();
    if let Some((base, _)) = decompose_go_selector_chain(operand, parsed) {
        if let Some(name) = enclosing_receiver(base).and_then(|r| r.child_by_field_name("name")) {
            if parsed.node_text(&name) == parsed.node_text(&base) {
                if !matches!(binding, GoSiteBinding::Local(kind, Some(at))
                    if kind == "receiver" && *at == name.start_byte())
                {
                    return None;
                }
                let owner = graph.go_receiver_field_owner(&ctx, facts).ok()?;
                return carried_operand(&ctx, facts, owner);
            }
        }
    }
    let written = match binding {
        GoSiteBinding::Local(kind, Some(at))
            if operand.kind() == "identifier" && kind == "range" =>
        {
            return super::assertion_range::range_value_owner(&ctx, facts, *at, var_local);
        }
        GoSiteBinding::Local(_, Some(at)) if operand.kind() == "identifier" => {
            parsed.go_asserted_type(*at)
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
    let doubt = [evidence, screened]
        .iter()
        .any(|e| e.conflict || e.uncertain);
    if doubt || drop.is_some() || known.proof_shadowed {
        return None;
    }
    known.recovered?.owner_identity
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
