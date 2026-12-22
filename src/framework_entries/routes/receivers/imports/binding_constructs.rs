//! A positive certificate for the block-local terminal exemption: every binding construct of
//! the terminal's name must be one the lexical write scan classifies (`writes::targets`, the
//! case-pattern captures). A construct the scan does not classify can bind the name unseen,
//! so its presence anywhere in the file withholds the exemption.
use super::super::writes::{match_captures, targets};
use super::{normalized, ParsedFile};
use crate::framework_entries::routes::python::walk;
use tree_sitter::Node;

/// True when some binding construct of the file holds an identifier spelled `spelling` that
/// the scan does not classify: one inside a target region that `targets` neither yields nor
/// reads through a yielded attribute or subscript (a `list_splat` in a `with` target, any
/// kind off the closed list), a case pattern position that is neither a capture nor a value
/// read, or a declared PEP 695 type-parameter list (an annotation scope of its own). Scope is
/// not consulted: the check is file-wide and only withholds.
pub(super) fn unclassified_binding(file: &ParsedFile, nodes: &[Node<'_>], spelling: &str) -> bool {
    nodes.iter().any(|&node| {
        if let Some(list) = declared_type_parameters(node) {
            return spelled(file, list, spelling).next().is_some();
        }
        if node.kind() == "case_pattern"
            && node
                .parent()
                .is_some_and(|parent| parent.kind() == "case_clause")
        {
            let captures = match_captures(node);
            return spelled(file, node, spelling)
                .any(|id| !captures.contains(&id) && !case_read(id));
        }
        regions(node).into_iter().any(|region| {
            let classified = targets(region);
            spelled(file, region, spelling).any(|id| {
                !classified.iter().any(|target| {
                    target.start_byte() <= id.start_byte() && id.end_byte() <= target.end_byte()
                })
            })
        })
    })
}

/// The type-parameter list a `def`, a `class` or a `type` alias declares (never one of an
/// annotation's subscript, which the grammar also parses as a `generic_type`).
fn declared_type_parameters(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "function_definition" | "class_definition" => node.child_by_field_name("type_parameters"),
        "type_alias_statement" => {
            let left = node.child_by_field_name("left")?;
            let generic = left.named_child(0).filter(|n| n.kind() == "generic_type")?;
            (0..generic.named_child_count())
                .filter_map(|index| generic.named_child(index))
                .find(|child| child.kind() == "type_parameter")
        }
        _ => None,
    }
}

/// The target regions of a binding construct, the same positions `write_targets` and the
/// parameter scan read (`targets` decides which identifiers inside them bind).
fn regions(node: Node<'_>) -> Vec<Node<'_>> {
    let field = |name| node.child_by_field_name(name).into_iter().collect();
    match node.kind() {
        "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => field("left"),
        "named_expression" => field("name"),
        "as_pattern" | "except_clause" => field("alias"),
        "except_group_clause" => node.named_child(1).into_iter().collect(),
        "delete_statement" | "global_statement" | "nonlocal_statement" => named(node),
        "parameters" | "lambda_parameters" => named(node)
            .into_iter()
            .filter_map(|parameter| match parameter.kind() {
                "default_parameter" | "typed_default_parameter" | "typed_parameter" => {
                    parameter.named_child(0)
                }
                _ => Some(parameter),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A value read inside a case pattern: a dotted value pattern (`Color.RED`), the class of a
/// class pattern, or the keyword of a keyword pattern.
fn case_read(id: Node<'_>) -> bool {
    let Some(parent) = id.parent() else {
        return false;
    };
    (parent.kind() == "dotted_name" && parent.named_child_count() > 1)
        || (parent.kind() == "keyword_pattern" && parent.named_child(0) == Some(id))
        || std::iter::successors(Some(parent), Node::parent)
            .take_while(|node| node.kind() != "case_clause")
            .any(|node| {
                node.parent().is_some_and(|class| {
                    class.kind() == "class_pattern" && class.named_child(0) == Some(node)
                })
            })
}

fn named(node: Node<'_>) -> Vec<Node<'_>> {
    (0..node.named_child_count())
        .filter_map(|index| node.named_child(index))
        .filter(|child| !child.is_extra())
        .collect()
}

fn spelled<'n>(
    file: &'n ParsedFile,
    region: Node<'n>,
    spelling: &'n str,
) -> impl Iterator<Item = Node<'n>> + 'n {
    walk(region).into_iter().filter(move |node| {
        node.kind() == "identifier" && normalized(file.node_text(node)) == spelling
    })
}
