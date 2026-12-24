//! How the walk with the steps of `try` alone reads a `switch` and a `break` (#1131).
//!
//! The answers of that walk are final for the one with every step, which reads both in `jumps`
//! with more care: a pattern that takes every value, stacked labels, the `else` of a loop. What is
//! read here must not change with it, or a finding of the earlier walk could.

use super::{is_block, line, Exits};
use tree_sitter::Node;

impl<'t> Exits<'t> {
    pub(super) fn switch_completions_of_try_walk(&self, node: Node<'t>) -> Vec<usize> {
        let own = [line(node)];
        let mut ends = Vec::new();
        self.breaks_of_try_walk(node, &mut ends);
        let mut cursor = node.walk();
        let body = node
            .child_by_field_name("body")
            .or_else(|| node.named_children(&mut cursor).find(|c| is_block(*c)));
        let Some(body) = body else {
            return own.to_vec();
        };
        let mut cursor = body.walk();
        let arms: Vec<_> = body
            .named_children(&mut cursor)
            .filter(|c| !c.is_extra())
            .collect();
        let separate = |arm: &Node<'_>| matches!(arm.kind(), "case_clause" | "switch_rule");
        for (index, arm) in arms.iter().enumerate() {
            // Only the last of the arms that run into each other completes the statement.
            if separate(arm) || index + 1 == arms.len() {
                ends.extend(self.block_completions(*arm, &own));
            }
        }
        if !arms.iter().any(|arm| self.is_default_of_try_walk(*arm)) {
            ends.extend(own);
        }
        ends
    }

    /// An arm taken whatever the value is.
    fn is_default_of_try_walk(&self, arm: Node<'_>) -> bool {
        if arm.kind() == "switch_default" {
            return true;
        }
        let text = self.parsed.node_text(&arm);
        let rest = text.strip_prefix("default").or_else(|| {
            let pattern = text.strip_prefix("case")?.trim_start();
            pattern
                .strip_prefix('_')
                .filter(|_| arm.kind() == "case_clause")
        });
        rest.is_some_and(|rest| rest.trim_start().starts_with([':', '-']))
    }

    /// The lines of the `break` statements that end `target`.
    pub(super) fn breaks_of_try_walk(&self, target: Node<'t>, out: &mut Vec<usize>) {
        let jumps = self.nodes_under(target).into_iter();
        let ending = jumps
            .filter(|n| n.kind() == "break_statement")
            .filter(|jump| self.break_target(*jump) == Some(target.id()));
        out.extend(ending.map(line));
    }

    fn break_target(&self, jump: Node<'_>) -> Option<usize> {
        let mut cursor = jump.walk();
        let label = jump.named_children(&mut cursor).find(|c| !c.is_extra());
        let mut node = jump;
        while let Some(parent) = node.parent() {
            node = parent;
            let found = match label {
                Some(label) => {
                    node.kind() == "labeled_statement"
                        && node.named_child(0).is_some_and(|own| {
                            self.parsed.node_text(&own) == self.parsed.node_text(&label)
                        })
                }
                None => {
                    self.parsed.language.is_loop_node(node.kind())
                        || matches!(node.kind(), "switch_statement" | "switch_expression")
                }
            };
            if found {
                return Some(node.id());
            }
        }
        None
    }
}
