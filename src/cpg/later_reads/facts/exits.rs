use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn is_case(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "expression_case" | "type_case" | "communication_case" | "default_case"
    )
}

fn body_stops<'tree>(node: Node<'tree>, stops: impl Fn(Node<'tree>) -> bool) -> bool {
    let mut cursor = node.walk();
    let Some(list) = node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "statement_list")
    else {
        return false;
    };
    let last = list
        .named_child_count()
        .checked_sub(1)
        .and_then(|i| list.named_child(i));
    for statement in std::iter::successors(last, Node::prev_named_sibling) {
        if stops(statement) {
            return true;
        }
        // A goto can enter at this label and bypass earlier statements.
        if statement.kind() == "labeled_statement" {
            break;
        }
    }
    false
}

/// A syntactically terminating Go statement cannot reach its immediate successor.
/// Only the enclosing construct consumes its breaks. A switch arm may pass control
/// to the next arm, which must also terminate to make the switch terminate.
pub(super) fn never_completes(
    node: Node<'_>,
    break_targets: &BTreeSet<usize>,
    switch_arm: bool,
) -> bool {
    let stops = |child| never_completes(child, break_targets, switch_arm);
    match node.kind() {
        "return_statement" | "goto_statement" | "break_statement" | "continue_statement" => true,
        "fallthrough_statement" => switch_arm,
        "labeled_statement" => node
            .named_children(&mut node.walk())
            .find(|child| !child.is_extra() && child.kind() != "label_name")
            .is_some_and(stops),
        "block" | "expression_case" | "type_case" | "communication_case" | "default_case" => {
            body_stops(node, stops)
        }
        "if_statement" => {
            node.child_by_field_name("consequence").is_some_and(stops)
                && node.child_by_field_name("alternative").is_some_and(stops)
        }
        "expression_switch_statement" | "type_switch_statement" | "select_statement" => {
            let mut cursor = node.walk();
            let mut has_default = false;
            !break_targets.contains(&node.id())
                && node
                    .named_children(&mut cursor)
                    .filter(|&child| is_case(child))
                    .all(|case| {
                        has_default |= case.kind() == "default_case";
                        never_completes(
                            case,
                            break_targets,
                            node.kind() == "expression_switch_statement",
                        )
                    })
                && has_default
        }
        "for_statement" => {
            !break_targets.contains(&node.id())
                && node
                    .named_children(&mut node.walk())
                    .filter(|child| !child.is_extra())
                    .all(|child| {
                        child.kind() == "block"
                            || child.kind() == "for_clause"
                                && child.child_by_field_name("condition").is_none()
                    })
        }
        _ => false,
    }
}
