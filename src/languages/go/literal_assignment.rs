//! Write targets and indexed receivers in Go literal bodies.

use tree_sitter::Node;

pub(crate) fn is_target(node: Node<'_>) -> bool {
    let target = through_parentheses(node);
    // Rule U in a named function only proves direct identifier writes.
    if node.kind() == "identifier" && node != target {
        return false;
    }
    let Some(parent) = target.parent() else {
        return false;
    };
    let write = match parent.kind() {
        "var_spec" => parent
            .children_by_field_name("name", &mut parent.walk())
            .any(|name| name == target)
            .then_some(parent),
        "expression_list" => parent.parent().filter(|statement| {
            (statement.kind() == "short_var_declaration"
                || statement.kind() == "assignment_statement"
                    && statement
                        .child_by_field_name("operator")
                        .is_some_and(|op| op.kind() == "="))
                && statement.child_by_field_name("left") == Some(parent)
        }),
        _ => None,
    };
    write.is_some_and(|mut statement| {
        if statement.has_error() {
            return false;
        }
        while let Some(owner) = statement.parent() {
            match owner.kind() {
                "func_literal" => return true,
                "function_declaration" | "method_declaration" => return false,
                _ => statement = owner,
            }
        }
        false
    })
}

pub(crate) fn is_indexed_receiver(node: Node<'_>) -> bool {
    let operand = through_parentheses(node);
    operand.parent().is_some_and(|selector| {
        selector.kind() == "selector_expression"
            && selector.child_by_field_name("operand") == Some(operand)
            && is_target(selector)
    })
}

fn through_parentheses(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        node = parent;
    }
    node
}
