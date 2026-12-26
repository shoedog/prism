//! The element of a slice, array or map whose type is written (#1180): the one reader of that
//! type, and the ordinary calls on such an element (`xs[i].M()`, `v.M()` after `v := xs[i]`,
//! `v, ok := m[k]` or `for _, v := range xs`).

use super::asserted_operand::{carried_operand, unparenthesized};
use super::method_result_receiver::{covered_owner, written_owner};
use super::receiver_declaration::typed;
use super::receiver_index::{
    decompose_go_selector_chain, screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts,
    GoReceiverPrereqOrigin,
};
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_sites::GoSiteBinding;
use crate::call_graph::{CallGraph, CallSite};
use crate::languages::Language;
use crate::resolution::{GoOwnerIdentity, ReceiverClassification, ReceiverRecovery};
use std::collections::BTreeMap;
use std::ops::Range;
use tree_sitter::Node;

pub(crate) type CollectionElements = BTreeMap<String, Option<Range<usize>>>;

/// The element type of one collection, read where it is written: a later rule for another
/// element form reads `written` in `file` at `scope`.
pub(super) struct GoElementType {
    /// The element as written (`M` or `api.M`), in `file`.
    #[allow(dead_code)]
    pub(super) written: String,
    #[allow(dead_code)]
    pub(super) file: String,
    /// The byte of the declaration whose scope reads the name; `None` for a struct field, whose
    /// type is read in the file block.
    #[allow(dead_code)]
    pub(super) scope: Option<usize>,
    pub(super) owner: GoOwnerIdentity,
    /// The collection is a map.
    pub(super) map: bool,
}

/// The element of the collection type `raw`, written by the declaration at byte `at` of the
/// caller's file.
pub(super) fn local_element(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    raw: &str,
    recovery: ReceiverRecovery,
    at: usize,
) -> Option<GoElementType> {
    let written = collection_element(facts, raw)?.to_owned();
    let element = typed(written.clone(), None, recovery);
    let origin = GoReceiverPrereqOrigin::AssertionDeclaration(at);
    let owner = screen_go_receiver_prerequisites(ctx, element, origin, facts)
        .0
        .recovered?
        .owner_identity?;
    Some(GoElementType {
        written,
        file: ctx.caller_file.to_owned(),
        scope: Some(at),
        owner,
        map: is_map(raw),
    })
}

/// The owner of the element of the collection at the end of `hops` from the struct `holder`,
/// each element type read in the file that declares its struct.
pub(super) fn field_element_owner(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    holder: GoOwnerIdentity,
    hops: &[String],
) -> Option<GoOwnerIdentity> {
    let project: &super::receiver_index_visibility::ProjectGoField<'_> =
        &|raw| collection_element(facts, raw);
    let element = facts
        .satisfiers
        .graph()
        .go_walk_written_fields(ctx, facts, holder, hops, Some(project))
        .ok()?;
    carried_operand(ctx, facts, element)
}

/// The element of the collection in field `name` of the struct `holder`.
fn field_element(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    holder: GoOwnerIdentity,
    name: &String,
) -> Option<GoElementType> {
    let owner = field_element_owner(ctx, facts, holder.clone(), std::slice::from_ref(name))?;
    let file = facts
        .declaration_kinds
        .get(&holder)?
        .declaring_file
        .as_deref()?;
    let raw = facts
        .field_types
        .get(&holder)?
        .iter()
        .find(|declaration| declaration.defining_file == file)?
        .fields
        .get(name)?;
    Some(GoElementType {
        written: collection_element(facts, raw)?.to_owned(),
        file: file.to_owned(),
        scope: None,
        owner,
        map: is_map(raw),
    })
}

/// A collection written as a name or as one or two fields of a name.
pub(super) fn collection_path<'t>(
    parsed: &ParsedFile,
    collection: Node<'t>,
) -> Option<(Node<'t>, Vec<String>)> {
    if collection.kind() == "identifier" {
        return Some((collection, Vec::new()));
    }
    decompose_go_selector_chain(collection, parsed).filter(|(_, hops)| hops.len() <= 2)
}

/// The collection of the range clause whose value variable starts at byte `at`.
pub(super) fn range_value_collection(parsed: &ParsedFile, at: usize) -> Option<Node<'_>> {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    let left = name.parent()?;
    let range = left.parent().filter(|node| node.kind() == "range_clause")?;
    let value = *list_items(left).get(1)?;
    if value.start_byte() != at {
        return None;
    }
    unparenthesized(range.child_by_field_name("right")?)
}

/// The collection indexed by the short declaration of the name at byte `at`, and whether only a
/// map gives that declaration (`v, ok := m[k]`).
fn indexed_initializer(parsed: &ParsedFile, at: usize) -> Option<(Node<'_>, bool)> {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    let left = name.parent()?;
    let declaration = left
        .parent()
        .filter(|node| node.kind() == "short_var_declaration")?;
    let names = list_items(left);
    let values = list_items(declaration.child_by_field_name("right")?);
    if names.first()?.start_byte() != at || names.len() > 2 || values.len() != 1 {
        return None;
    }
    let value = unparenthesized(values[0])?;
    (value.kind() == "index_expression").then_some(())?;
    Some((value.child_by_field_name("operand")?, names.len() == 2))
}

fn list_items(list: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
        .collect()
}

/// The collection that gives the receiver its value, and whether it has to be a map.
fn receiver_collection<'a>(
    ctx: &GoReceiverCtx<'a>,
    facts: &GoReceiverFacts<'_>,
) -> Option<(Node<'a>, bool)> {
    let parsed: &'a ParsedFile = ctx.parsed;
    let receiver = unparenthesized(ctx.receiver_expr)?;
    if receiver.kind() == "index_expression" {
        return Some((receiver.child_by_field_name("operand")?, false));
    }
    (receiver.kind() == "identifier").then_some(())?;
    let at = match facts.names.receiver_binding(ctx.caller_file, ctx.span()) {
        Some(GoSiteBinding::Local(kind, at))
            if matches!(kind.as_str(), "range" | "short_var" | "init_statement") =>
        {
            (*at)?
        }
        Some(_) => return None,
        // A parenthesized receiver has no stored binding.
        None => {
            let binding = binding_at(parsed, parsed.node_text(&receiver), receiver.start_byte());
            matches!(
                binding.kind,
                GoBindingKind::Range | GoBindingKind::ShortVar | GoBindingKind::InitStatement
            )
            .then_some(())?;
            binding.decl?.start
        }
    };
    match range_value_collection(parsed, at) {
        Some(collection) => Some((collection, false)),
        None => indexed_initializer(parsed, at),
    }
}

/// The written type of the parameter or `var` whose name starts at byte `at`: not one taken
/// from a value, and not a variadic parameter's.
fn written_type<'a>(
    parsed: &'a ParsedFile,
    at: usize,
    kind: &GoBindingKind,
    var_local: bool,
) -> Option<(&'a str, ReceiverRecovery)> {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    let declaration = name.parent()?;
    let recovery = match (kind, declaration.kind()) {
        (GoBindingKind::Parameter | GoBindingKind::ClosureParameter, "parameter_declaration") => {
            ReceiverRecovery::TypedParam
        }
        (GoBindingKind::Var, "var_spec") if var_local => ReceiverRecovery::VarDecl,
        _ => return None,
    };
    let ty = declaration.child_by_field_name("type")?;
    Some((parsed.node_text(&ty), recovery))
}

/// The element of `collection` for an ordinary call: a parameter or a `var` with a written
/// type, or written fields of the method's receiver, of such a parameter or of such a `var`.
fn admitted_element(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    collection: Node<'_>,
    var_local: bool,
) -> Option<GoElementType> {
    let parsed = ctx.parsed;
    let (base, hops) = collection_path(parsed, unparenthesized(collection)?)?;
    let binding = binding_at(parsed, parsed.node_text(&base), base.start_byte());
    let at = binding.decl?.start;
    let Some((last, prefix)) = hops.split_last() else {
        let (raw, recovery) = written_type(parsed, at, &binding.kind, var_local)?;
        return local_element(ctx, facts, raw, recovery, at);
    };
    let graph = facts.satisfiers.graph();
    let mut holder = if binding.kind == GoBindingKind::Receiver {
        graph.go_header_receiver_owner(ctx, base, facts)?
    } else {
        written_type(parsed, at, &binding.kind, var_local)?;
        written_owner(ctx, facts, at, var_local)?
    };
    // Every struct on the way has a readable package and one owner in the caller's builds.
    for hop in prefix {
        covered_owner(facts, ctx.caller_file, &holder).then_some(())?;
        holder = graph
            .go_walk_written_fields(ctx, facts, holder, std::slice::from_ref(hop), None)
            .ok()?;
    }
    covered_owner(facts, ctx.caller_file, &holder).then_some(())?;
    field_element(ctx, facts, holder, last)
}

impl CallGraph {
    /// The receiver of a call on an element of a written collection, when the element type is
    /// an interface with a certain implementer. `None`: the site keeps the update it had.
    pub(super) fn go_collection_receiver(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
        var_local: bool,
    ) -> Option<ReceiverClassification> {
        let (collection, map_only) = receiver_collection(ctx, facts)?;
        let element = admitted_element(ctx, facts, collection, var_local)?;
        if map_only && !element.map {
            return None;
        }
        let owner = element.owner;
        let interface = self.go_dispatching_interface(ctx, facts, &owner, site)?;
        let covered = [&owner, &interface]
            .into_iter()
            .all(|named| covered_owner(facts, ctx.caller_file, named));
        covered.then(|| typed(owner.name.clone(), Some(owner), ReceiverRecovery::SliceElem))
    }
}

fn is_map(raw: &str) -> bool {
    raw.trim_start().starts_with("map")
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
