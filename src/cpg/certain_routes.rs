//! The certain way of a flat walk to a place that a doubtful way reached first.
//!
//! [`CodePropertyGraph::flow_walk`] keeps the first way to each place, which is the one with the
//! fewest steps. A longer way of exact data-flow edges alone would then never be shown, and the
//! finding at its end would be graded by the short way, below what is known of it. The walk itself
//! stays as it is: what it reaches, in which stage, and its way to every other place. Here it only
//! notes each exact step from a place with a certain way to a place without one, and when it is over
//! the certain ways go on from there.
//!
//! A later step is certain when every data-flow edge between its two ends is exact, as the walks with
//! returns read parallel edges. In the way of the walk itself the edge counts that the walk took. Constructor continuation gives no way to a place that an
//! earlier stage reached. An assignment on one line and a cross-line hop have no label and are
//! never certain.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::{CodePropertyGraph, CpgEdge, FlowConfidence};

/// What the walk tells while it runs.
pub(super) struct CertainRoutes {
    /// The places whose way in the walk is certain.
    shown: BTreeSet<NodeIndex>,
    /// Exact steps out of them to places that the walk had already reached by a doubtful way.
    late: Vec<(NodeIndex, NodeIndex)>,
}

/// The step into a place, as the walk keeps it.
type Entry = (NodeIndex, Option<FlowConfidence>);

impl CertainRoutes {
    pub(super) fn new(start: NodeIndex) -> Self {
        Self {
            shown: BTreeSet::from([start]),
            late: Vec::new(),
        }
    }

    fn certain(&self, (parent, label): Entry) -> bool {
        label.is_some_and(FlowConfidence::is_exact) && self.shown.contains(&parent)
    }

    /// The walk reached `node` for the first time.
    pub(super) fn first(&mut self, node: NodeIndex, entry: Entry) {
        if self.certain(entry) {
            self.shown.insert(node);
        }
    }

    /// The walk came to `node` once more.
    pub(super) fn again(&mut self, node: NodeIndex, entry: Entry) {
        if self.certain(entry) && !self.shown.contains(&node) {
            self.late.push((entry.0, node));
        }
    }

    /// The step before each place that only a later way reaches with certainty. Going back over them
    /// leads to a place whose way in the walk is certain. `constructed` are the places that the walk
    /// reached by constructor continuation only.
    pub(super) fn finish(
        self,
        cpg: &CodePropertyGraph,
        constructed: &BTreeSet<NodeIndex>,
    ) -> BTreeMap<NodeIndex, NodeIndex> {
        let mut routes = BTreeMap::new();
        let mut exact = BTreeMap::new();
        let mut queue = VecDeque::from(self.late);
        while let Some((from, node)) = queue.pop_front() {
            if self.shown.contains(&node) || routes.contains_key(&node) {
                continue;
            }
            let steps = exact.entry(from).or_insert_with(|| exact_steps(cpg, from));
            if !steps.contains(&node) {
                continue;
            }
            let constructor = cpg.constructor_argument(from, node).is_some();
            let earlier_stage = !constructed.contains(&node);
            if earlier_stage && (constructor || constructed.contains(&from)) {
                continue;
            }
            routes.insert(node, from);
            let next = exact.entry(node).or_insert_with(|| exact_steps(cpg, node));
            queue.extend(next.iter().map(|to| (node, *to)));
        }
        routes
    }
}

/// Where the data-flow edges out of `from` lead if all of them to that place are exact. One pass
/// over the edges, however many places there are.
fn exact_steps(cpg: &CodePropertyGraph, from: NodeIndex) -> BTreeSet<NodeIndex> {
    let mut steps = BTreeMap::new();
    for edge in cpg.graph.edges(from) {
        if let CpgEdge::DataFlow(label) = edge.weight() {
            *steps.entry(edge.target()).or_insert(true) &= label.is_exact();
        }
    }
    let exact = steps.into_iter().filter(|(_, exact)| *exact);
    exact.map(|(to, _)| to).collect()
}

#[cfg(test)]
#[path = "certain_routes_tests.rs"]
mod tests;
