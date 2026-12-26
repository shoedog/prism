//! `ValueFeed` edges: the cross-line hop of a wrapped assignment (stmt-span S2-min, issue #1093).
//!
//! The syntax certificate is `ast::wrapped_value`. Here a certified read and its target become one
//! edge from the read's Use to the target's Def when one owner holds both: same file, function and
//! function start, exactly the certified paths, exactly the certified lines. No node is created,
//! and a missing endpoint gives no edge. Python, Go, JavaScript, TypeScript and TSX.
//!
//! JavaScript, TypeScript and TSX certify bytes too, since one line can hold several nodes of a
//! name (`g(x, ...x)`, a captured variable's zero-width copy): each end is the node with exactly
//! those bytes, and exactly one pair of them in one owner, else no edge.
//!
//! Only the two forward walkers read the edge, each in a second stage that starts when its first,
//! which does not know the edge, has ended: `trace_feeds.rs` for the taint walk (and the boundary
//! classification of what it adds), `dfg_forward_reachable_with_ledger` for the flat one. Nothing
//! the line rule reaches changes. The hop is reported as `Relation::AssignmentPropagation`, as the
//! line rule's is. Labels, statistics, chop, the backward walks and every other reader select edges
//! by kind and do not see it; a raw `edge_count` of the graph counts it.

use std::collections::BTreeMap;

use petgraph::graph::{DiGraph, Edge, NodeIndex};
use petgraph::visit::EdgeRef;

use super::{CodePropertyGraph, CpgEdge, CpgNode, ReturnFlowMode, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::{ParsedFile, ValueFeedRole, WrappedValue};

type Locations = BTreeMap<(String, usize), Vec<NodeIndex>>;

impl CodePropertyGraph {
    /// Adds the edges of every parsed file, the last step of the assembly; whether there are any.
    pub(super) fn add_value_feeds(
        files: &BTreeMap<String, ParsedFile>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        locations: &Locations,
    ) -> bool {
        use rayon::prelude::*;
        let ordered: Vec<_> = files.iter().collect();
        let certified: Vec<(&String, Vec<WrappedValue>)> = crate::build_pool::per_item(&ordered)
            .map(|(path, parsed)| (*path, parsed.wrapped_values()))
            .collect();
        let mut feeds: BTreeMap<(NodeIndex, NodeIndex), ValueFeedRole> = BTreeMap::new();
        for (file, values) in &certified {
            for value in values {
                let target = (&value.target, value.target_line, VarAccess::Def);
                let defs = occurrences(graph, locations, file, target, value.target_span);
                for read in &value.reads {
                    let read_at = (&read.path, read.line, VarAccess::Use);
                    let mut pairs = Vec::new();
                    for from in occurrences(graph, locations, file, read_at, read.span) {
                        let owned = defs.iter().filter(|&&to| same_owner(graph, from, to));
                        pairs.extend(owned.map(|&to| (from, to)));
                    }
                    // Certified bytes name one node of each end, or nothing.
                    if read.span.is_some() && pairs.len() != 1 {
                        continue;
                    }
                    for pair in pairs {
                        // Two reads of one path on one line are one node: the first role.
                        let role = feeds.entry(pair).or_insert(read.role);
                        *role = (*role).min(read.role);
                    }
                }
            }
        }
        let any = !feeds.is_empty();
        for ((from, to), role) in feeds {
            graph.add_edge(from, to, CpgEdge::ValueFeed(role));
        }
        any
    }

    /// The targets a wrapped read feeds across lines, in a fixed order; the flag is the line rule's
    /// shortcut suppression, for a walk with return flow on.
    pub(super) fn value_feed_targets(
        &self,
        node: NodeIndex,
        mode: ReturnFlowMode,
    ) -> Vec<(NodeIndex, bool)> {
        if !self.value_feeds {
            return Vec::new();
        }
        let mut out: Vec<_> = self
            .graph
            .edges(node)
            .filter(|edge| matches!(edge.weight(), CpgEdge::ValueFeed(_)))
            .map(|edge| edge.target())
            .collect();
        out.sort_by_key(|target| target.index());
        out.into_iter()
            .map(|to| {
                let on = mode == ReturnFlowMode::On;
                (to, on && self.shortcut_suppressed(node, to))
            })
            .collect()
    }

    pub(super) fn feeds_across_lines(&self, node: NodeIndex) -> bool {
        self.value_feeds
            && (self.graph.edges(node)).any(|edge| matches!(edge.weight(), CpgEdge::ValueFeed(_)))
    }
}

/// Whether a graph read from the cache has value feeds.
pub(super) fn has_value_feeds(graph: &DiGraph<CpgNode, CpgEdge>) -> bool {
    // Assembly usually appends these last, so search from the end.
    let feed = |edge: &Edge<CpgEdge>| matches!(edge.weight, CpgEdge::ValueFeed(_));
    graph.raw_edges().iter().rev().any(feed)
}

/// The variable nodes of exactly this path, access and line, and of exactly these bytes where
/// there are some, whatever their owner.
fn occurrences(
    graph: &DiGraph<CpgNode, CpgEdge>,
    locations: &Locations,
    file: &str,
    (path, line, access): (&AccessPath, usize, VarAccess),
    span: Option<(usize, usize)>,
) -> Vec<NodeIndex> {
    let at = locations.get(&(file.to_string(), line));
    at.into_iter()
        .flatten()
        .copied()
        .filter(|&node| {
            matches!(&graph[node], CpgNode::Variable { path: p, access: a, start_byte, end_byte, .. }
                if p == path && *a == access
                    && span.is_none_or(|span| span == (*start_byte, *end_byte)))
        })
        .collect()
}

fn same_owner(graph: &DiGraph<CpgNode, CpgEdge>, a: NodeIndex, b: NodeIndex) -> bool {
    let owner = |node| match &graph[node] {
        CpgNode::Variable {
            function,
            function_start_line,
            ..
        } => Some((function, *function_start_line)),
        _ => None,
    };
    owner(a).is_some() && owner(a) == owner(b)
}

#[cfg(test)]
#[path = "value_feed_tests.rs"]
mod value_feed_tests;

#[cfg(test)]
#[path = "value_feed_stage_tests.rs"]
mod value_feed_stage_tests;

#[cfg(test)]
#[path = "value_feed_js_tests.rs"]
mod value_feed_js_tests;
