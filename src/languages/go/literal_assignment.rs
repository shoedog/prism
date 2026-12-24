//! Direct write-only targets in Go literal bodies.

use tree_sitter::Node;

pub(crate) fn write_field(statement: Node<'_>) -> Option<&'static str> {
    match statement.kind() {
        "var_spec" => Some("name"),
        "short_var_declaration" => Some("left"),
        "assignment_statement"
            if statement
                .child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "=") =>
        {
            Some("left")
        }
        _ => None,
    }
    .filter(|_| !statement.has_error())
}

pub(crate) fn write_statement(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    if parent.kind() == "expression_list" {
        let statement = parent.parent()?;
        let field = write_field(statement)?;
        return (statement.child_by_field_name(field) == Some(parent)).then_some(statement);
    }
    let field = write_field(parent)?;
    parent
        .children_by_field_name(field, &mut parent.walk())
        .any(|target| target == node)
        .then_some(parent)
}

pub(crate) fn plain_selector(mut node: Node<'_>) -> bool {
    while node.kind() == "selector_expression" {
        let Some(operand) = node.child_by_field_name("operand") else {
            return false;
        };
        node = operand;
    }
    node.kind() == "identifier"
}
