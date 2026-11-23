//! C values contribute only independent writes or explicitly retained legacy bundles.
use super::declarations::contains;
use super::*;

pub(super) fn declaration(mut node: Option<Node<'_>>) -> Option<Node<'_>> {
    while let Some(n) = node {
        if matches!(n.kind(), "declaration" | "init_declarator") {
            return Some(n);
        }
        node = n.parent();
    }
    None
}

fn callee(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        let mut children = node
            .named_children(&mut cursor)
            .filter(|n| n.kind() != "comment");
        let inner = children.next()?;
        if children.next().is_some() {
            return None;
        }
        node = inner;
    }
    (node.kind() == "identifier").then_some(node)
}

pub(super) fn opaque(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    let name = if node.kind() == "call_expression" {
        node.child_by_field_name("function").and_then(callee)
    } else if node.kind() == "function_declarator" {
        node.child_by_field_name("declarator").and_then(callee)
    } else {
        (node.kind() == "identifier").then_some(node)
    };
    name.is_some_and(|n| request.census.get(request.file.node_text(&n)).is_some())
}

pub(super) fn evaluation(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "sizeof_expression" | "alignof_expression" | "typeof_specifier" | "generic_expression"
    ) || node.kind() == "call_expression"
        && node
            .child_by_field_name("function")
            .and_then(callee)
            .is_some_and(|n| {
                matches!(
                    request.file.node_text(&n),
                    "typeof"
                        | "__typeof__"
                        | "typeof_unqual"
                        | "__builtin_constant_p"
                        | "__builtin_types_compatible_p"
                        | "__builtin_choose_expr"
                )
            })
}

pub(super) fn protected(
    request: &Request<'_, '_>,
    mut node: Option<Node<'_>>,
    span: &PathSpan,
) -> bool {
    while let Some(n) = node {
        if evaluation(request, n) || opaque(request, n) || n.kind() == "update_expression" {
            return true;
        }
        if n.kind() == "assignment_expression"
            && n.child_by_field_name("left")
                .is_some_and(|lhs| contains(lhs, span.start_byte, span.end_byte))
        {
            return true;
        }
        node = n.parent();
    }
    false
}

pub(super) fn calls(
    request: &Request<'_, '_>,
    node: Option<Node<'_>>,
) -> Vec<(String, LegacyMacroStatus)> {
    node.and_then(call_context)
        .map(|n| context::macro_calls(request, n))
        .unwrap_or_default()
}

pub(super) fn call_context(mut n: Node<'_>) -> Option<Node<'_>> {
    loop {
        if matches!(
            n.kind(),
            "init_declarator" | "declaration" | "assignment_expression"
        ) {
            return Some(n);
        }
        n = n.parent()?;
    }
}
