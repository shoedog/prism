//! The value declared by `for _, v := range xs`, for assertions on `v`.

use super::asserted_operand::{carried_operand, unparenthesized};
use super::method_result_receiver::written_owner;
use super::receiver_declaration::typed;
use super::receiver_index::{
    decompose_go_selector_chain, screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts,
    GoReceiverPrereqOrigin,
};
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind};
use crate::languages::Language;
use crate::resolution::{GoOwnerIdentity, ReceiverRecovery};
use std::collections::BTreeMap;
use std::ops::Range;

pub(crate) type CollectionElements = BTreeMap<String, Option<Range<usize>>>;

pub(super) fn range_value_owner(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    at: usize,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
    let parsed = ctx.parsed;
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    let left = name.parent()?;
    let range = left.parent().filter(|node| node.kind() == "range_clause")?;
    let mut cursor = left.walk();
    let value = left
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
        .nth(1)?;
    if value.start_byte() != at {
        return None;
    }
    let collection = unparenthesized(range.child_by_field_name("right")?)?;
    let (base, hops) = if collection.kind() == "identifier" {
        (collection, Vec::new())
    } else {
        decompose_go_selector_chain(collection, parsed)?
    };
    if hops.len() > 2 {
        return None;
    }
    let binding = binding_at(parsed, parsed.node_text(&base), base.start_byte());
    let at = binding.decl?.start;
    if hops.is_empty() {
        let declared = parsed.go_declared_local(at);
        if declared.call.is_some() || declared.assertion || declared.clause {
            return None;
        }
        let (written, recovery) = declared.written?;
        if recovery == ReceiverRecovery::VarDecl && !var_local {
            return None;
        }
        let element = typed(
            collection_element(facts, &written)?.to_owned(),
            None,
            recovery,
        );
        return screen_go_receiver_prerequisites(
            ctx,
            element,
            GoReceiverPrereqOrigin::AssertionDeclaration(at),
            facts,
        )
        .0
        .recovered?
        .owner_identity;
    }
    let graph = facts.satisfiers.graph();
    let owner = if binding.kind == GoBindingKind::Receiver {
        graph.go_header_receiver_owner(ctx, base, facts)?
    } else {
        written_owner(ctx, facts, at, var_local)?
    };
    let project: &super::receiver_index_visibility::ProjectGoField<'_> =
        &|raw| collection_element(facts, raw);
    let element = graph
        .go_walk_written_fields(ctx, facts, owner, &hops, Some(project))
        .ok()?;
    carried_operand(ctx, facts, element)
}

fn collection_element<'a>(facts: &GoReceiverFacts<'_>, raw: &'a str) -> Option<&'a str> {
    let raw = raw.trim();
    let mut entries = facts.collection_elements.lock().unwrap();
    let range = entries
        .entry(raw.to_owned())
        .or_insert_with(|| parse_element(raw));
    raw.get(range.clone()?)
}

/// Use the Go grammar for the element, including keys and lengths with nested brackets.
fn parse_element(raw: &str) -> Option<Range<usize>> {
    if !raw.starts_with('[') && !raw.starts_with("map") {
        return None;
    }
    let prefix = "package p\nvar _ ";
    let source = format!("{prefix}{raw}\n");
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&Language::Go.tree_sitter_language())
        .ok()?;
    let tree = parser.parse(source, None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let collection = root
        .named_child(1)?
        .named_child(0)?
        .child_by_field_name("type")?;
    let field = match collection.kind() {
        "array_type" | "slice_type" => "element",
        "map_type" => "value",
        _ => return None,
    };
    let element = collection.child_by_field_name(field)?;
    if !matches!(element.kind(), "type_identifier" | "qualified_type") {
        return None;
    }
    Some(element.start_byte() - prefix.len()..element.end_byte() - prefix.len())
}
