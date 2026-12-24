//! The type of the operand `x` of a call `x.(T).M()` (#1155), where its declaration gives one: a
//! value in `x` has the methods of that type too (`resolution/go/asserted_operand.rs`).

use super::import_sites::GoSiteBinding;
use super::receiver_declaration::typed;
use super::receiver_index::{
    classify_go_receiver_expanded_with_partition, screen_go_receiver_prerequisites, GoReceiverCtx,
    GoReceiverFacts, GoReceiverPrereqOrigin,
};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::resolution::{
    owner_key, peel_type, GoOwnerIdentity, ReceiverClassifier, ReceiverRecovery,
    ReceiverRecoveryConfig,
};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// By file and span of the call, the type of the asserted operand.
pub(crate) type GoAssertedOperands = BTreeMap<String, BTreeMap<(usize, usize), GoOwnerIdentity>>;

/// The operand of the assertion `call` is made on, and the span of the assertion.
pub(super) fn asserted_operand<'t>(
    parsed: &ParsedFile,
    call: Node<'t>,
) -> Option<(Node<'t>, (usize, usize))> {
    let assertion = unparenthesized(parsed.call_function_qualifier(&call)?)?;
    (assertion.kind() == "type_assertion_expression").then_some(())?;
    let operand = unparenthesized(assertion.child_by_field_name("operand")?)?;
    Some((operand, (assertion.start_byte(), assertion.end_byte())))
}

fn unparenthesized(mut node: Node<'_>) -> Option<Node<'_>> {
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
                let scope = (caller, parsed, fn_node);
                let owner = operand_type(scope, site, facts, classifier.as_ref(), config.var_local);
                if let Some(owner) = owner {
                    let file = out.entry(caller.file.clone()).or_default();
                    file.insert((site.start_byte, site.end_byte), owner);
                }
            }
        }
        out
    }
}

/// The type that the receiver classification gives the operand; for a name declared as
/// `x := v.(I)` or `x, ok := v.(I)`, which gives a receiver no type, the `I` written there.
fn operand_type(
    (caller, parsed, fn_node): (&FunctionId, &ParsedFile, Node<'_>),
    site: &CallSite,
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
    let root = parsed.tree.root_node();
    let mut call = root.descendant_for_byte_range(site.start_byte, site.end_byte)?;
    while call.kind() != "call_expression" {
        call = call.parent().filter(|up| up.end_byte() == site.end_byte)?;
    }
    let (operand, span) = asserted_operand(parsed, call)?;
    let recv_var = parsed.language.go_receiver_var(&fn_node);
    let ctx = GoReceiverCtx {
        parsed,
        fn_node,
        qualifier: parsed.node_text(&operand),
        receiver_expr: operand,
        call_line: site.line,
        call_start_byte: span.0,
        call_end_byte: span.1,
        recv_var: recv_var.as_ref().map(|name| parsed.node_text(name)),
        file_imports: facts.names.imports.get(&caller.file),
        caller_file: &caller.file,
    };
    let written = match facts.names.receiver_binding(&caller.file, span)? {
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
