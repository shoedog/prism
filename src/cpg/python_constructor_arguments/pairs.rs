//! Binding metadata is keyed by node pair. Keep only exclusive claims.

use super::{Binding, CallSite, CpgEdge, CpgNode, DiGraph, NodeIndex};
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};

#[derive(Default)]
pub(in crate::cpg) struct PairClaims {
    bindings: BTreeMap<(usize, usize), Binding>,
    ambiguous: BTreeSet<(usize, usize)>,
}

impl PairClaims {
    pub(in crate::cpg) fn claim(
        &mut self,
        graph: &DiGraph<CpgNode, CpgEdge>,
        from: NodeIndex,
        to: NodeIndex,
        site: &CallSite,
        position: usize,
    ) {
        let pair = (from.index(), to.index());
        if self.ambiguous.contains(&pair)
            || graph
                .edges_connecting(from, to)
                .any(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        {
            return;
        }
        match self.bindings.entry(pair) {
            Entry::Vacant(entry) => {
                entry.insert(Binding {
                    site: site.clone(),
                    position,
                });
            }
            Entry::Occupied(entry)
                if entry.get().site != *site || entry.get().position != position =>
            {
                entry.remove();
                self.ambiguous.insert(pair);
            }
            Entry::Occupied(_) => {}
        }
    }

    pub(in crate::cpg) fn finish(self) -> BTreeMap<(usize, usize), Binding> {
        self.bindings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ParsedFile;
    use crate::cpg::{CodePropertyGraph, VarAccess};
    use crate::languages::Language;

    #[test]
    fn constructor_pair_stays_ambiguous_after_a_repeated_claim() {
        let source = "class C:\n    def __init__(self, x):\n        print(x)\ndef run(t):\n    C(t)\n    C(t)\n";
        let files = BTreeMap::from([(
            "app.py".into(),
            ParsedFile::parse("app.py", source, Language::Python).unwrap(),
        )]);
        let cpg = CodePropertyGraph::build(&files);
        let calls: Vec<_> = cpg
            .call_graph
            .python_constructors
            .incoming()
            .map(|(_, site)| site)
            .collect();
        let from = cpg
            .graph
            .node_indices()
            .find(|&node| {
                matches!(
                    cpg.node(node),
                    CpgNode::Variable {
                        access: VarAccess::Use,
                        line: 5,
                        ..
                    }
                )
            })
            .unwrap();
        let to = cpg
            .graph
            .node_indices()
            .find(|&node| {
                matches!(
                    cpg.node(node),
                    CpgNode::Variable {
                        access: VarAccess::Def,
                        line: 2,
                        ..
                    }
                )
            })
            .unwrap();
        // Force both call records to claim the same pair to exercise the final
        // ownership check independently of the source-occurrence check.
        let mut graph = cpg.graph;
        graph.retain_edges(|graph, edge| graph.edge_endpoints(edge) != Some((from, to)));
        let mut claims = PairClaims::default();
        claims.claim(&graph, from, to, calls[0], 0);
        claims.claim(&graph, from, to, calls[0], 0);
        assert_eq!(claims.bindings.len(), 1);
        claims.claim(&graph, from, to, calls[1], 0);
        claims.claim(&graph, from, to, calls[0], 0);
        assert!(claims.finish().is_empty());
    }
}
