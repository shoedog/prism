//! The label that the certified graph of a JS/TS/TSX function gives a pair of a bare name (Refs #1092, slice
//! J1a). Nothing but the trace reads it yet: no stored label comes from it.
//!
//! The definitions are the stores of [`JsNames`], not the solver's records. A definition and a read each stand
//! on one node:
//! - one node for both: `sameline`;
//! - a definition that the entry does not reach: `cfg_incomplete`;
//! - a definition that is live where the read's node starts: `exact`, every test being free;
//! - a route from the definition to the read, each one cut: `killed`, with the lowest line of a store that the
//!   value reaches and that leads to the read;
//! - no route: `cfg_incomplete`.
//!
//! A definition and a line have one label. The reads of the name on that line must get the same kind of
//! label, else the pair is refused (`reads_disagree`); two `killed` reads take the lower line.
use super::graph::BitSet;
use super::reach_memo::Reachability;
use super::{solve_reaching_sets, RD_MAX_DEFS, RD_MAX_LINES};
use crate::ast::ParsedFile;
use crate::cfg::js_names::{Binding, Failed, JsNames};
use crate::cfg::js_owner::{self, JsGraph, ENTRY};
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::FlowEdge;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) struct JsLabels {
    graph: JsGraph,
    names: JsNames,
    live_in: Vec<BitSet>,
    /// Per node, the definitions its sure stores overwrite.
    kill: Vec<BitSet>,
    reachable: BitSet,
    paths: Reachability<'static>,
    /// Per binding, the nodes that overwrite it, each behind the line of its store.
    kills: BTreeMap<usize, BTreeSet<(usize, usize)>>,
}

impl JsLabels {
    /// The reason why no pair of `owner` has a label.
    pub(super) fn solve(parsed: &ParsedFile, owner: Node<'_>) -> Result<Self, &'static str> {
        if !matches!(
            parsed.language,
            Language::JavaScript | Language::TypeScript | Language::Tsx
        ) {
            return Err("not_js");
        }
        let graph = js_owner::certify(parsed, owner, RD_MAX_LINES)?;
        let names = JsNames::of(parsed, owner, &graph)?;
        let count = names.stores().len();
        if count > RD_MAX_DEFS {
            return Err("too_many_stores");
        }
        let nodes = graph.nodes.len();
        let mut successors = vec![Vec::new(); nodes];
        let mut predecessors = vec![Vec::new(); nodes];
        for (from, list) in graph.successors.iter().enumerate() {
            for &to in list {
                successors[from].push((to, false));
                predecessors[to].push(from);
            }
        }
        let mut gen = vec![BitSet::new(count); nodes];
        let mut kill = vec![BitSet::new(count); nodes];
        let mut defs = BTreeMap::<usize, BitSet>::new();
        let mut kills = BTreeMap::<usize, BTreeSet<_>>::new();
        for (index, own) in names.stores().iter().enumerate() {
            let Binding::Local(binding) = own.binding else {
                continue;
            };
            gen[own.store.node].insert(index);
            defs.entry(binding)
                .or_insert_with(|| BitSet::new(count))
                .insert(index);
            if own.store.sure {
                let stores = kills.entry(binding).or_default();
                stores.insert((own.store.line, own.store.node));
            }
        }
        for (binding, stores) in &kills {
            for &(_, node) in stores {
                kill[node].union_with(&defs[binding]);
            }
        }
        let (live_in, reachable) =
            solve_reaching_sets(&gen, &kill, &predecessors, &successors, ENTRY, count);
        Ok(JsLabels {
            graph,
            names,
            live_in,
            kill,
            reachable,
            paths: Reachability::new(successors),
            kills,
        })
    }

    pub(super) fn graph(&self) -> &JsGraph {
        &self.graph
    }

    /// The label of `edge`, or the condition that keeps the label it has.
    pub(super) fn label(&mut self, edge: &FlowEdge) -> Result<FlowConfidence, Failed> {
        let (from, to) = (&edge.from, &edge.to);
        if !from.path.is_simple() || !to.path.is_simple() {
            return Err(Failed::Path);
        }
        if from.path.base != to.path.base {
            return Err(Failed::OtherName);
        }
        let pair = self.names.pair(&from.path.base, from.start_byte, to.line)?;
        let mut reads = pair.reads.iter();
        let mut label = self.at(pair.def, *reads.next().ok_or(Failed::NoRead)?);
        for &read in reads {
            label = match (label, self.at(pair.def, read)) {
                (one, other) if one == other => one,
                (
                    FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: one }),
                    FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: other }),
                ) => FlowConfidence::NameOnly(FlowDoubt::Killed {
                    kill_line: one.min(other),
                }),
                _ => return Err(Failed::ReadsDisagree),
            };
        }
        if pair.reads_formal && matches!(label, FlowConfidence::NameOnly(FlowDoubt::Killed { .. }))
        {
            return Err(Failed::ReadsDisagree);
        }
        Ok(label)
    }

    /// The label of the store number `def` at the read in `node`.
    fn at(&mut self, def: usize, node: usize) -> FlowConfidence {
        let own = &self.names.stores()[def];
        let def_node = own.store.node;
        let doubt = if def_node == node {
            FlowDoubt::SameLine
        } else if !self.reachable.contains(def_node) {
            FlowDoubt::CfgIncomplete
        } else if self.live_in[node].contains(def) {
            return FlowConfidence::Exact;
        } else if !self.paths.path_exists(def_node, node) {
            FlowDoubt::CfgIncomplete
        } else {
            // By line: the first store that the definition reaches and that leads to the read has the lowest.
            // There is one: the first kill on any route.
            let (kill, live_in, paths) = (&self.kill, &self.live_in, &mut self.paths);
            let Binding::Local(binding) = own.binding else {
                unreachable!("an admitted pair has a local binding");
            };
            let mut stores = self.kills.get(&binding).into_iter().flatten();
            let line = stores.find_map(|&(line, store)| {
                let cuts = kill[store].contains(def)
                    && live_in[store].contains(def)
                    && paths.reaches_target(store, node);
                cuts.then_some(line)
            });
            line.map_or(FlowDoubt::CfgIncomplete, |line| FlowDoubt::Killed {
                kill_line: line as u32,
            })
        };
        FlowConfidence::NameOnly(doubt)
    }
}

#[cfg(test)]
#[path = "js_labels_tests.rs"]
mod tests;
