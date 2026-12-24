//! The arms of an `if` (#1151).
//!
//! The graph joins the last statement of an arm to the next row of the function, which is the
//! next arm when the `if` ends an arm itself, and the header to the first two arms only, so not
//! to the later ones of an `elif` chain, not to what follows such a chain, and not to an arm that
//! starts with a wrapper such as a `with`.

use super::{line, Entry, ExitSteps, Exits, Try};
use crate::cfg::build_cfg_edges;
use std::collections::BTreeSet;
use tree_sitter::Node;

impl<'t> Exits<'t> {
    /// The steps of `nodes` that the graph does not have: from the header of an `if` to each arm,
    /// and from every completion to what follows. The `switch` of C and C++ needs the second only.
    pub(super) fn branches(&self, nodes: &[Node<'t>], steps: &mut ExitSteps) {
        let mut found: BTreeSet<(usize, Entry)> = BTreeSet::new();
        for &node in nodes {
            let after = self.after(node);
            for arm in arms_of_if(node) {
                found.insert((line(node), self.arm_entry(arm, &after)));
            }
            // An `else if` completes where the outer `if` does.
            let inner = |p: Node<'_>| matches!(p.kind(), "else_clause" | "if_statement");
            if !node.parent().is_some_and(inner) {
                let ends = self.completions(node).into_iter();
                found.extend(ends.map(|end| (end, after.clone())));
            }
        }
        if found.is_empty() {
            return;
        }
        let graph = self.graph();
        for (from, to) in found {
            let new = |first| from != first && !graph.contains(&(from, first));
            if !to.rows.is_empty() || to.first.is_some_and(new) {
                self.step(steps, vec![from], &to);
            }
        }
    }

    /// The joins of the graph from a part to one it never runs into.
    pub(super) fn false_joins(
        &self,
        apart: impl Iterator<Item = Apart<'t>>,
    ) -> BTreeSet<(usize, usize)> {
        let mut found = BTreeSet::new();
        for Apart { part, next, last } in apart {
            // A row the part shares with its header or the next one tells nothing, nor does the
            // last one, which can hold what follows.
            let from = line(part).max(part.parent().map_or(0, line) + 1);
            let to = line(next)..(last.end_position().row + 1).max(line(next) + 1);
            if from < to.start {
                let joins = self.graph().range((from, 0)..(to.start, 0));
                found.extend(joins.filter(|(_, at)| to.contains(at)));
            }
        }
        found
    }

    fn graph(&self) -> &BTreeSet<(usize, usize)> {
        self.graph.get_or_init(|| {
            let edges = build_cfg_edges(self.parsed).into_iter();
            edges.map(|edge| (edge.from_line, edge.to_line)).collect()
        })
    }

    /// Where control comes to in an arm, which can be a statement without a block.
    fn arm_entry(&self, arm: Node<'t>, after: &Entry) -> Entry {
        let mut entry = Entry::default();
        entry.first = self.starts(arm, &mut entry.rows);
        match entry.first {
            Some(_) => entry,
            None => self.entry(arm, after),
        }
    }
}

/// The blocks of an `if`, in order.
pub(super) fn arms_of_if(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    let first = node.children_by_field_name("consequence", &mut cursor);
    let mut arms: Vec<_> = first.collect();
    let mut cursor = node.walk();
    for arm in node.children_by_field_name("alternative", &mut cursor) {
        let elif = (arm.kind() == "elif_clause").then(|| arm.child_by_field_name("consequence"));
        arms.push(elif.flatten().unwrap_or(arm));
    }
    arms
}

/// A part of a statement and the first and last of those behind it that it does not run into.
pub(super) struct Apart<'t> {
    pub(super) part: Node<'t>,
    pub(super) next: Node<'t>,
    pub(super) last: Node<'t>,
}

impl<'t> Apart<'t> {
    pub(super) fn all(parts: &[Node<'t>]) -> Vec<Self> {
        let pairs = parts.windows(2).map(|pair| Self {
            part: pair[0],
            next: pair[1],
            last: parts[parts.len() - 1],
        });
        pairs.collect()
    }

    /// The body of a `try` and its handlers, and the handlers and the `else`. A raise of the body
    /// has its own step. Handlers of an `except*` run one after the other.
    pub(super) fn of_try(node: Node<'t>) -> Vec<Self> {
        let parts = Try::of(node);
        let mut first: Vec<_> = parts.body.into_iter().collect();
        first.extend(&parts.handlers);
        let mut apart = Self::all(&first);
        if parts.is_group {
            apart.truncate(parts.body.iter().count());
            let otherwise = parts.otherwise.into_iter();
            apart.extend(otherwise.flat_map(|last| {
                let pairs = parts.handlers.iter().map(move |part| (*part, last));
                pairs.map(|(part, last)| Self {
                    part,
                    next: last,
                    last,
                })
            }));
            return apart;
        }
        let mut second = parts.handlers;
        second.extend(parts.otherwise);
        apart.extend(Self::all(&second));
        apart
    }
}
