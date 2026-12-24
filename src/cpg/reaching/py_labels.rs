//! The labels of certified Python pairs (Refs #1085, S4.2 and S4.3): a pair of a bare name whose owner has a
//! certified graph and that fails no condition of `cfg/py_pair.rs` takes the label its own graph gives.
//! Everything else keeps the label of the line graph: refused owners and pairs, fields and indexes, and every
//! owner whose solve is refused (`RdUnavailable` returns before this runs).
//! Labels only: the edges, `reaching_edges` and the recall facts stay the line graph's.
//!
//! On the graph a definition and a read each stand on one node, by byte:
//! - one node for both: `sameline`, also when the value comes round a loop (`n = n + 1`);
//! - a definition that the entry does not reach: `cfg_incomplete`;
//! - a definition that is live where the read's node starts: `exact`;
//! - a route from the definition to the read, each one cut by a kill: `killed`, with the lowest line on which
//!   a statement that overwrites the value starts. The value itself arrives there, so a store that runs only
//!   after the read (its own statement's, or one further on in the loop) is none;
//! - no route: `cfg_incomplete`.
//!
//! A route may go round a loop: `exact` says that the value can arrive, in this turn or a later one. An `exact`
//! read above its definition is counted as loop-carried (`loop_carried_edges`, `dfg_label_loop_carried`): the
//! lines of the nodes are disjoint and ascend, so only a back edge leads there. The count is of positions; it
//! says nothing about a pair whose read stands below and is live only in the next turn.
//!
//! The label replaces what `py_bind::Binds::withhold` left, on purpose. That rule keeps every import from
//! `exact`, because the line graph often has no node for it, and in a file that names a hidden reader (`eval`,
//! `exec`, `locals`, ..), where any spelling of a name counts as a read, `for` targets too. Here an import is a
//! node, and the syntax decides what a read is, whatever else the file names.
use super::census_pass::Pass;
use super::graph::BitSet;
use super::py_inputs::{self, PyInputs};
use super::py_trace::{self, Labels};
use super::reach_memo::Reachability;
use super::{solve_reaching_sets, DefSite};
use crate::ast::ParsedFile;
use crate::cfg::py_owner::{PyNode, ENTRY};
use crate::cpg::binding_facts::BindingFacts;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::FlowEdge;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The label of `edge`: its graph's where the pair is certified, else `line_graph`.
pub(super) fn or_line_graph(
    labels: &mut Option<PyLabels>,
    edge: &FlowEdge,
    line_graph: FlowConfidence,
) -> FlowConfidence {
    let label = labels.as_mut().and_then(|labels| labels.label(edge));
    label.unwrap_or(line_graph)
}

/// For the trace: the label the line graph alone gives `edge`, one of those stored under its ends.
pub(super) fn note(labels: &mut Option<PyLabels>, edge: &FlowEdge, line_graph: FlowConfidence) {
    if let Some((_, before)) = labels.as_mut().and_then(|labels| labels.trace.as_mut()) {
        let ends = (edge.from.clone(), edge.to.clone());
        let label = before.entry(ends).or_insert(line_graph);
        *label = label.worst(line_graph);
    }
}

/// Writes the trace of the labels that `stored` has instead of the noted ones.
pub(super) fn write_moves(labels: Option<PyLabels>, stored: &Labels) {
    if let Some((head, before)) = labels.and_then(|labels| labels.trace) {
        py_trace::moved(head, &before, stored);
    }
}

pub(super) struct PyLabels {
    inputs: PyInputs,
    /// (definition byte, name, index), sorted: the solver's definitions that have a node.
    defs: Vec<(usize, String, usize)>,
    /// Per name, the nodes that store it, each behind the line it starts on. A node kills no other name.
    stores: BTreeMap<String, BTreeSet<(usize, usize)>>,
    live_in: Vec<BitSet>,
    reachable: BitSet,
    paths: Reachability<'static>,
    /// The owner's fields and the labels noted; `None` without the trace.
    trace: Option<(serde_json::Value, Labels)>,
}

impl PyLabels {
    /// `None`: no label of this owner comes from its graph.
    pub(super) fn solve(
        pass: Pass,
        parsed: &ParsedFile,
        owner: Node<'_>,
        defs: &[DefSite],
        facts: &BindingFacts,
    ) -> Option<Self> {
        if parsed.language != Language::Python {
            return None;
        }
        let inputs = py_inputs::build(parsed, owner, defs, facts).ok()?;
        let nodes = inputs.graph.nodes.len();
        let mut successors = vec![Vec::new(); nodes];
        let mut predecessors = vec![Vec::new(); nodes];
        for (from, list) in inputs.graph.successors.iter().enumerate() {
            for &to in list {
                successors[from].push((to, false));
                predecessors[to].push(from);
            }
        }
        let (gen, kill) = (&inputs.gen, &inputs.kill);
        let (live_in, reachable) =
            solve_reaching_sets(gen, kill, &predecessors, &successors, ENTRY, defs.len());
        let mut stores = BTreeMap::<String, BTreeSet<_>>::new();
        for (def, node) in defs.iter().zip(&inputs.placed) {
            let Some(node) = *node else { continue };
            if let PyNode::Lines(line, _) | PyNode::Bind(line) = inputs.graph.nodes[node] {
                let nodes = stores.entry(def.path.base.clone()).or_default();
                nodes.insert((line, node));
            }
        }
        let placed = defs.iter().enumerate().filter(|(index, def)| {
            inputs.placed[*index].is_some() && def.path.is_simple() && !def.alias_derived
        });
        let mut defs: Vec<_> = placed
            .map(|(index, def)| (def.start_byte, def.path.base.clone(), index))
            .collect();
        defs.sort_unstable();
        Some(PyLabels {
            inputs,
            defs,
            stores,
            live_in,
            reachable,
            paths: Reachability::new(successors),
            trace: py_trace::moves(pass, parsed, owner).map(|head| (head, Labels::new())),
        })
    }

    /// The label of a certified pair; `None` when the pair is not certified.
    fn label(&mut self, edge: &FlowEdge) -> Option<FlowConfidence> {
        let (from, to) = (&edge.from, &edge.to);
        let names = &self.inputs.names;
        let failed = names.conditions((&from.path, from.start_byte), (&to.path, to.line));
        if !failed.is_empty() {
            return None;
        }
        let name = from.path.base.as_str();
        let at = self.defs.binary_search_by(|(byte, base, _)| {
            (*byte, base.as_str()).cmp(&(from.start_byte, name))
        });
        let index = self.defs[at.ok()?].2;
        let def_node = self.inputs.placed[index]?;
        // The reads of one line stand on one node: no line belongs to two statements.
        let read = names.reads[name].iter().find(|read| read.line == to.line)?;
        let use_node = self.inputs.graph.node_at(read.byte)?;
        let doubt = if def_node == use_node {
            FlowDoubt::SameLine
        } else if !self.reachable.contains(def_node) {
            FlowDoubt::CfgIncomplete
        } else if self.live_in[use_node].contains(index) {
            return Some(FlowConfidence::Exact);
        } else if !self.paths.path_exists(def_node, use_node) {
            FlowDoubt::CfgIncomplete
        } else {
            // The nodes that store the name, by line: the first where the definition is live and that leads to
            // the read has the lowest. There is one: the first kill on any route.
            let (kill, live_in, paths) = (&self.inputs.kill, &self.live_in, &mut self.paths);
            let mut stores = self.stores.get(name).into_iter().flatten();
            let line = stores.find_map(|&(line, node)| {
                #[cfg(test)]
                super::reach_memo_tests::visit();
                let kills = kill[node].contains(index)
                    && live_in[node].contains(index)
                    && paths.reaches_target(node, use_node);
                kills.then_some(line)
            });
            line.map_or(FlowDoubt::CfgIncomplete, |line| FlowDoubt::Killed {
                kill_line: line as u32,
            })
        };
        Some(FlowConfidence::NameOnly(doubt))
    }
}
