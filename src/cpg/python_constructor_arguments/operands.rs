//! Use the projected operand and its base, each within its own source bytes.

use super::*;
use tree_sitter::Node;

pub(super) fn argument_nodes(
    site: &CallSite,
    caller: &ParsedFile,
    mut value: Node<'_>,
    lookup: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Vec<NodeIndex> {
    while value.kind() == "parenthesized_expression" {
        let mut cursor = value.walk();
        let Some(child) = value
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())
        else {
            return Vec::new();
        };
        value = child;
    }
    let mut base = value;
    while matches!(base.kind(), "attribute" | "subscript") {
        let field = if base.kind() == "attribute" {
            "object"
        } else {
            "value"
        };
        let Some(child) = base.child_by_field_name(field) else {
            return Vec::new();
        };
        base = child;
    }
    if base.kind() != "identifier" {
        return Vec::new();
    }
    let span = value.byte_range();
    let full = caller
        .bounded_argument_member_path_at(span.start, span.end)
        .unwrap_or_else(|| AccessPath::from_expr(caller.node_text(&value)));
    let bare = AccessPath::simple(caller.node_text(&base));
    let projected = (!full.is_simple()).then_some((full, span));
    [(bare, base.byte_range())]
        .into_iter()
        .chain(projected)
        .filter_map(|(path, span)| {
            CodePropertyGraph::argument_var_node_in_span_with_exact(
                &site.caller,
                caller,
                &path,
                &span,
                lookup,
                exact,
                graph,
            )
        })
        .filter(|&from| {
            matches!(&graph[from], CpgNode::Variable {
            access: VarAccess::Use, start_byte, end_byte, ..
        } if start_byte < end_byte)
        })
        .collect()
}
