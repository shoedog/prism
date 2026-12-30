//! Index the Go element-store lane from the graph's retained definition occurrences.
//!
//! The DFG uses the same DataFlow label vocabulary for both these and ordinary edges.
//! In Go, ordinary reaching definitions keep the path. The field-contribution lane
//! refuses index targets. The element-store lane joins a Def spanning the indexed
//! target `m[k]` to a whole-name Use of `m` in the same owner. A composite literal's
//! synthetic projection stands at its binding, and an anchored Def has an empty span.
//! A parallel ordinary edge to the same place takes precedence.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;

use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, FlowDoubt, VarAccess};
use crate::access_path::ARRAY_FIELD;
use crate::data_flow::DataFlowGraph;
use crate::languages::Language;

const LABEL: FlowConfidence = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);

pub(in crate::cpg) fn is_element_store(
    graph: &DiGraph<CpgNode, CpgEdge>,
    def: NodeIndex,
    read: NodeIndex,
    edge: &CpgEdge,
) -> bool {
    if !matches!(edge, CpgEdge::DataFlow(label) if *label == LABEL) {
        return false;
    }
    let (
        CpgNode::Variable {
            path: stored,
            access: VarAccess::Def,
            file,
            function,
            function_start_line,
            start_byte,
            end_byte,
            ..
        },
        CpgNode::Variable {
            path: used,
            access: VarAccess::Use,
            file: used_file,
            function: used_function,
            function_start_line: used_start,
            ..
        },
    ) = (&graph[def], &graph[read])
    else {
        return false;
    };
    stored.fields == [ARRAY_FIELD]
        && used.is_simple()
        && stored.base == used.base
        && end_byte.saturating_sub(*start_byte) > stored.base.len()
        && (file, function, function_start_line) == (used_file, used_function, used_start)
        && Language::from_path(file) == Some(Language::Go)
}

#[derive(Default)]
pub(super) struct ElementStoreEdges(BTreeMap<NodeIndex, BTreeSet<NodeIndex>>);

impl ElementStoreEdges {
    pub(super) fn new(dfg: &DataFlowGraph, graph: &DiGraph<CpgNode, CpgEdge>) -> Self {
        if !dfg
            .rd_function_stats()
            .values()
            .any(|s| s.recall.elements() != 0)
        {
            return Self::default();
        }
        let mut stores = BTreeMap::<_, BTreeSet<_>>::new();
        for edge in graph.edge_references() {
            if is_element_store(graph, edge.source(), edge.target(), edge.weight()) {
                stores
                    .entry(edge.source())
                    .or_default()
                    .insert(edge.target());
            }
        }
        stores.retain(|&from, targets| {
            for edge in graph.edges(from) {
                if matches!(edge.weight(), CpgEdge::DataFlow(_))
                    && !is_element_store(graph, from, edge.target(), edge.weight())
                {
                    targets.remove(&edge.target());
                }
            }
            !targets.is_empty()
        });
        Self(stores)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn has_targets(&self, from: NodeIndex) -> bool {
        self.0.contains_key(&from)
    }

    pub(super) fn targets(
        &self,
        from: NodeIndex,
    ) -> impl Iterator<Item = (NodeIndex, FlowConfidence)> + '_ {
        self.0
            .get(&from)
            .into_iter()
            .flatten()
            .map(|&to| (to, LABEL))
    }

    pub(super) fn contains(&self, from: NodeIndex, to: NodeIndex) -> bool {
        !self.is_empty()
            && self
                .0
                .get(&from)
                .is_some_and(|targets| targets.contains(&to))
    }
}

impl CodePropertyGraph {
    pub(crate) fn has_element_stores(&self) -> bool {
        !self.element_store_edges.is_empty()
    }

    pub(super) fn last_stage_edge(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        label: FlowConfidence,
    ) -> bool {
        self.constructor_argument(from, to).is_some()
            || (!label.is_exact() && self.element_store_edges.contains(from, to))
    }
}
