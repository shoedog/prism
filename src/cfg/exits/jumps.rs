//! `switch` and `match`, and where `break` and `continue` lead (#1137).
//!
//! The graph draws the header of a `switch` to the first statement of the body only, gives a
//! `break` no edge out of it, and has no edges for the jumps of Python, of Java, and of a JS/TS
//! function that holds a `try`.

use super::branches::Apart;
use super::{is_block, is_switch, is_try, line, Entry, ExitSteps, Exits, Try};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The lines of the jumps to one statement.
struct Target<'t> {
    node: Node<'t>,
    /// Those that end it.
    ends: Vec<usize>,
    /// Those that start its next round.
    rounds: Vec<usize>,
}

/// By the id of the statement they lead to.
#[derive(Default)]
pub(super) struct Jumps<'t>(BTreeMap<usize, Target<'t>>);

impl<'t> Exits<'t> {
    /// The header leads to every arm and, when no arm must match, to what follows; so does an arm
    /// that completes, unless it runs into the next one.
    pub(super) fn switch_statement(&self, node: Node<'t>, steps: &mut ExitSteps) {
        let header = [line(node)];
        let after = self.after(node);
        let arms = self.arms(node);
        if !arms.iter().any(|arm| self.is_default(*arm)) {
            self.step(steps, header.to_vec(), &after);
        }
        let mut next = after.clone();
        for arm in arms.into_iter().rev() {
            if is_separate(arm) {
                next = after.clone();
            }
            let mut entry = Entry::default();
            let mut cursor = arm.walk();
            let label = arm.child_by_field_name("value");
            entry.first = arm
                .named_children(&mut cursor)
                .filter(|part| Some(*part) != label)
                .find_map(|part| self.starts(part, &mut entry.rows));
            if entry.first.is_some() {
                self.step(steps, self.block_completions(arm, &[]), &next);
                next = entry;
            }
            self.step(steps, header.to_vec(), &next);
        }
    }

    /// Note where `node` leads when it is a jump.
    pub(super) fn jump(&self, node: Node<'t>, jumps: &mut Jumps<'t>) {
        let Some(target) = self.jump_target(node) else {
            return;
        };
        let target = jumps.0.entry(target.id()).or_insert(Target {
            node: target,
            ends: Vec::new(),
            rounds: Vec::new(),
        });
        if node.kind() == "continue_statement" {
            target.rounds.push(line(node));
        } else {
            target.ends.push(line(node));
        }
    }

    pub(super) fn jumps(&self, jumps: Jumps<'t>, steps: &mut ExitSteps) {
        for target in jumps.0.into_values() {
            if !target.ends.is_empty() {
                self.step(steps, target.ends, &self.after(target.node));
            }
            let decision = Entry {
                first: Some(self.decision_line(target.node)),
                ..Entry::default()
            };
            self.step(steps, target.rounds, &decision);
        }
    }

    /// Java's `switch` is a wrapper to the graph, which leads to the first statement in it. Give
    /// that one the steps of the header.
    pub(super) fn headers(&self, switches: &[Node<'t>], steps: &mut ExitSteps) {
        for &node in switches {
            let of_header = steps.complete.get(&line(node)).cloned().unwrap_or_default();
            let first = self.arms(node).into_iter().find_map(|arm| {
                let first = self.starts(arm, &mut BTreeSet::new())?;
                Some((first, line(arm)..=arm.end_position().row + 1))
            });
            if let Some((first, rows)) = first {
                let steps = steps.header.entry(first).or_default();
                steps.extend(of_header.into_iter().map(|entry| (rows.clone(), entry)));
            }
        }
    }

    pub(super) fn switch_completions(&self, node: Node<'t>) -> Vec<usize> {
        let own = [line(node)];
        let mut ends = Vec::new();
        self.breaks(node, &mut ends);
        let arms = self.arms(node);
        for (index, arm) in arms.iter().enumerate() {
            // Only the last of the arms that run into each other completes the statement.
            if is_separate(*arm) || index + 1 == arms.len() {
                ends.extend(self.block_completions(*arm, &own));
            }
        }
        if !arms.iter().any(|arm| self.is_default(*arm)) {
            ends.extend(own);
        }
        ends
    }

    /// The arms of a `switch` that do not fall through, with those behind them.
    pub(super) fn apart(&self, node: Node<'t>) -> Vec<Apart<'t>> {
        let mut apart = Apart::all(&self.arms(node));
        apart.retain(|Apart { part, .. }| {
            is_separate(*part) || self.block_completions(*part, &[line(*part)]).is_empty()
        });
        apart
    }

    fn arms(&self, node: Node<'t>) -> Vec<Node<'t>> {
        let mut cursor = node.walk();
        let body = node
            .child_by_field_name("body")
            .or_else(|| node.named_children(&mut cursor).find(|c| is_block(*c)));
        let Some(body) = body else {
            return Vec::new();
        };
        let mut cursor = body.walk();
        let arms = body.named_children(&mut cursor);
        arms.filter(|c| !c.is_extra()).collect()
    }

    /// An arm taken whatever the value is.
    fn is_default(&self, arm: Node<'_>) -> bool {
        if arm.kind() == "case_clause" {
            // A name as the whole pattern, `_` among them.
            let text = self.parsed.node_text(&arm);
            let pattern = text.strip_prefix("case").unwrap_or(text).trim_start();
            let end = pattern.find(|c: char| !c.is_alphanumeric() && c != '_');
            let (name, rest) = pattern.split_at(end.unwrap_or(pattern.len()));
            return name.starts_with(|c: char| c.is_alphabetic() || c == '_')
                && !matches!(name, "True" | "False" | "None")
                && rest.trim_start().starts_with(':');
        }
        let mut cursor = arm.walk();
        let mut labels = arm.named_children(&mut cursor);
        arm.kind() == "switch_default"
            || self.parsed.node_text(&arm).starts_with("default")
            || labels.any(|label| {
                label.kind() == "switch_label" && self.parsed.node_text(&label).ends_with("default")
            })
    }

    /// The lines of the `break` statements that end `target`.
    pub(super) fn breaks(&self, target: Node<'t>, out: &mut Vec<usize>) {
        let jumps = self.nodes_under(target).into_iter();
        let ending = jumps
            .filter(|n| n.kind() == "break_statement")
            .filter(|jump| self.jump_target(*jump) == Some(target));
        out.extend(ending.map(line));
    }

    /// The statement a `break` ends, or whose next round a `continue` starts. None
    /// when a `finally` on the way leaves by itself.
    fn jump_target(&self, jump: Node<'t>) -> Option<Node<'t>> {
        let looping = |kind: &str| self.parsed.language.is_loop_node(kind);
        let wanted: &dyn Fn(&str) -> bool = match jump.kind() {
            "break_statement" => &|kind| looping(kind) || is_switch(kind),
            "continue_statement" => &looping,
            _ => return None,
        };
        let mut cursor = jump.walk();
        let label = jump.named_children(&mut cursor).find(|c| !c.is_extra());
        let mut node = jump;
        while let Some(parent) = node.parent() {
            if is_try(parent) && node.kind() != "finally_clause" {
                let finalizer = Try::of(parent).finalizer;
                if finalizer.is_some_and(|f| self.block_completions(f, &[line(f)]).is_empty()) {
                    return None;
                }
            }
            node = parent;
            let found = match label {
                Some(label) => {
                    node.kind() == "labeled_statement"
                        && node.named_child(0).is_some_and(|own| {
                            self.parsed.node_text(&own) == self.parsed.node_text(&label)
                        })
                }
                // A `match` is no target.
                None => node.kind() != "match_statement" && wanted(node.kind()),
            };
            if found && jump.kind() == "continue_statement" && label.is_some() {
                let mut cursor = node.walk();
                let mut inner = node.named_children(&mut cursor);
                return inner.find(|inner| looping(inner.kind()));
            }
            if found {
                return Some(node);
            }
        }
        None
    }
}

/// Arms that never run into the next one.
fn is_separate(arm: Node<'_>) -> bool {
    matches!(arm.kind(), "case_clause" | "switch_rule")
}
