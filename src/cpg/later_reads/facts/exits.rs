use crate::ast::tree_helpers::unwrap_parenthesized;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

fn is_case(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "expression_case" | "type_case" | "communication_case" | "default_case"
    )
}

fn body_stops<'tree>(node: Node<'tree>, mut stops: impl FnMut(Node<'tree>) -> bool) -> bool {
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
pub(super) struct ExitFacts<'a, F> {
    break_targets: &'a BTreeSet<usize>,
    builtin_panic: F,
    arms: BTreeMap<(usize, bool), bool>,
}

impl<'tree, F: FnMut(Node<'tree>) -> bool> ExitFacts<'_, F> {
    pub(super) fn new(break_targets: &BTreeSet<usize>, builtin_panic: F) -> ExitFacts<'_, F> {
        ExitFacts {
            break_targets,
            builtin_panic,
            arms: BTreeMap::new(),
        }
    }

    pub(super) fn never_completes(&mut self, node: Node<'tree>) -> bool {
        self.stops(node, false)
    }

    fn case_stops(&mut self, case: Node<'tree>, fallthrough: bool) -> bool {
        let key = (case.id(), fallthrough);
        if let Some(&stops) = self.arms.get(&key) {
            return stops;
        }
        let stops = body_stops(case, |child| self.stops(child, fallthrough));
        self.arms.insert(key, stops);
        stops
    }

    fn stops(&mut self, node: Node<'tree>, switch_arm: bool) -> bool {
        match node.kind() {
            "return_statement" | "goto_statement" | "break_statement" | "continue_statement" => {
                true
            }
            "fallthrough_statement" => switch_arm,
            "labeled_statement" => node
                .named_children(&mut node.walk())
                .find(|child| !child.is_extra() && child.kind() != "label_name")
                .is_some_and(|child| self.stops(child, switch_arm)),
            "block" => body_stops(node, |child| self.stops(child, switch_arm)),
            "expression_statement" => node
                .named_children(&mut node.walk())
                .find(|child| !child.is_extra())
                .map(unwrap_parenthesized)
                .filter(|child| child.kind() == "call_expression")
                .and_then(|call| call.child_by_field_name("function"))
                .and_then(super::super::bare)
                .is_some_and(&mut self.builtin_panic),
            "if_statement" => {
                node.child_by_field_name("consequence")
                    .is_some_and(|child| self.stops(child, switch_arm))
                    && node
                        .child_by_field_name("alternative")
                        .is_some_and(|child| self.stops(child, switch_arm))
            }
            "expression_switch_statement" | "type_switch_statement" | "select_statement" => {
                let mut cursor = node.walk();
                // A select has no unselected path, even when it has no arms.
                let mut covers_dispatch = node.kind() == "select_statement";
                !self.break_targets.contains(&node.id())
                    && node
                        .named_children(&mut cursor)
                        .filter(|&child| is_case(child))
                        .all(|case| {
                            covers_dispatch |= case.kind() == "default_case";
                            self.case_stops(case, node.kind() == "expression_switch_statement")
                        })
                    && covers_dispatch
            }
            "for_statement" => {
                !self.break_targets.contains(&node.id())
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
}
