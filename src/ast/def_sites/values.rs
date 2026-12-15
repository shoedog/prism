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

fn invoked_name(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "call_expression" {
        node.child_by_field_name("function").and_then(callee)
    } else if node.kind() == "function_declarator" {
        node.child_by_field_name("declarator").and_then(callee)
    } else {
        (node.kind() == "identifier").then_some(node)
    }
}

/// C: `Some(true)` for an uncertified in-repo macro, `Some(false)` for a certified pure one (#818 S1m).
fn opaque(request: &Request<'_, '_>, node: Node<'_>, clean: bool) -> Option<bool> {
    let facts = request
        .census
        .get(request.file.node_text(&invoked_name(node)?))?;
    Some(!context::certified(
        request,
        facts,
        clean && !node.has_error(),
    ))
}

/// C++: any in-repo macro invocation is an opaque boundary (#818 S2; no purity certification).
pub(super) fn names_macro(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    invoked_name(node).is_some_and(|n| request.census.get(request.file.node_text(&n)).is_some())
}

pub(super) fn macro_callee<'tree>(
    request: &Request<'_, '_>,
    node: Node<'tree>,
) -> Option<Node<'tree>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let fun = node.child_by_field_name("function")?;
    callee(fun)
        .or_else(|| fun.child_by_field_name("name"))
        .or_else(|| fun.child_by_field_name("field"))
        .filter(|name| request.census.get(request.file.node_text(name)).is_some())
}

pub(super) fn opaque_invocation(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    macro_callee(request, node).is_some()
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Protected,
    Ordinary,
    PureMacro,
}

pub(super) fn classify(
    request: &Request<'_, '_>,
    mut node: Option<Node<'_>>,
    span: &PathSpan,
    clean: bool,
    ordinary_regions: &[usize],
) -> Value {
    let mut value = Value::Ordinary;
    while let Some(n) = node {
        if evaluation(request, n) && !ordinary_regions.contains(&n.id())
            || n.kind() == "update_expression"
        {
            return Value::Protected;
        }
        match opaque(request, n, clean) {
            Some(true) => return Value::Protected,
            Some(false) => value = Value::PureMacro,
            None => {}
        }
        if n.kind() == "assignment_expression"
            && n.child_by_field_name("left")
                .is_some_and(|lhs| contains(lhs, span.start_byte, span.end_byte))
        {
            return Value::Protected;
        }
        node = n.parent();
    }
    value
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
