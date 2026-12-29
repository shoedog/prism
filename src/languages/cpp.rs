//! Names of C++ functions that are no plain identifiers (#529).

use tree_sitter::Node;

/// The name of an operator, or of a destructor that stands outside of its class. A function with
/// several qualifiers, `a::S::operator==`, stays without a name: its owner would lose the scopes.
pub(super) fn operator_or_destructor<'a>(function: &Node<'a>) -> Option<Node<'a>> {
    named(function).map(|(name, _)| name)
}

/// The class that such a function writes before its name.
pub(super) fn written_owner<'a>(function: &Node<'a>) -> Option<Node<'a>> {
    named(function)?.1
}

fn named<'a>(function: &Node<'a>) -> Option<(Node<'a>, Option<Node<'a>>)> {
    let mut next = function.child_by_field_name("declarator")?;
    while next.kind() != "function_declarator" {
        next = next.child_by_field_name("declarator").or_else(|| {
            let mut cursor = next.walk();
            let inner = next
                .named_children(&mut cursor)
                .find(|n| n.kind().ends_with("_declarator"));
            inner
        })?;
    }
    let name = next.child_by_field_name("declarator")?;
    let (name, scope) = match name.kind() {
        "qualified_identifier" => (
            name.child_by_field_name("name")?,
            name.child_by_field_name("scope"),
        ),
        _ => (name, None),
    };
    (name.kind() == "operator_name" || (scope.is_some() && name.kind() == "destructor_name"))
        .then_some((name, scope))
}

/// Whether `name` came from `operator_or_destructor`: `~S`, `operator()`, `operator new`.
pub(crate) fn is_operator_or_destructor(name: &str) -> bool {
    name.starts_with('~')
        || name.strip_prefix("operator").is_some_and(|rest| {
            // `operator$hook` is a plain name for some compilers, and so is one with an accent.
            let plain = |c: char| c == '_' || c == '$' || !c.is_ascii() || c.is_alphanumeric();
            !rest.starts_with(plain) && !rest.is_empty()
        })
}
