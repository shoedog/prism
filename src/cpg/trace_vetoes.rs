//! The return vetoes of a fallback replay. The framed walk records, for each return hop
//! `(from, to)` that reached the frame rule, whether some arrival answered a mismatch (a certified
//! return into a call other than the one its top frame entered) and whether some arrival answered
//! anything else (a matching pop, or undecided: no certificate, a base stack, a top frame of
//! another callee). The flags are taken at the rule, before the depth cap, so an arrival the cap
//! later refuses still counts. A root whose framed projection drops a node is walked again
//! node-keyed (`walk_root!`), and that replay keeps the hops every arrival agreed on: a hop with a
//! mismatch and nothing else gets no successor and a `return_not_entered_site` cut, published at
//! the end of the replay only when its receiver is not in the root's frontier (as a framed root
//! publishes a refused return). A hop no arrival asked about is not vetoed. One set per root and
//! walk, never shared between roots or between the primary and the sanitizer-bypass walk.
//!
//! A veto can change which arrival reaches a node first, so a replay with a vetoed hop runs
//! [`ReplayState`]: the node-keyed walk, except that a later arrival with fewer (but at least one)
//! crossings than the one that took the node replaces it and expands the node again. Only the cuts and boundaries of
//! each node's last expansion are published; what earlier expansions reached stays reached. A
//! replay with no vetoed hop is the node-keyed walk exactly. With explicit
//! `PRISM_TAINT_WALK_PROOFS_REAL=return_flow` a fallback root prints
//! `taint-walk-frames-replay vetoed=<n> mixed=<m> unreached_visited=<k>` after its replay: the
//! vetoed hops, the hops with a mismatch and another answer, and the nodes the framed pass visited
//! that the replay did not reach.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use petgraph::graph::NodeIndex;

use super::trace_cuts::{CrossingLedger, TraceCut};
use super::trace_walk::{Hop, NodeState, ReturnStep, WalkRun, WalkState};
use super::{CodePropertyGraph, FlowConfidence, Trace};

#[cfg(test)]
#[path = "trace_vetoes_tests.rs"]
mod trace_vetoes_tests;

/// What the arrivals that asked the frame rule about one hop answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Asked {
    /// Some arrival: `Mismatch`.
    mismatch: bool,
    /// Some arrival: a matching pop or undecided (`Next`).
    other: bool,
}

/// The per-root return vetoes: recorded by the framed pass, consulted by its replay.
#[derive(Debug, Default)]
pub(super) struct ReturnVetoes {
    asked: BTreeMap<(NodeIndex, NodeIndex), Asked>,
    /// The nodes the framed pass visited; `Some` only once that pass fell back.
    fallback: Option<BTreeSet<NodeIndex>>,
    /// The replay's vetoed hops, published when the replay is over.
    deferred: Vec<(TraceCut, Option<FlowConfidence>)>,
}

impl ReturnVetoes {
    /// One arrival's answer for the return hop `hop`.
    pub(super) fn record(&mut self, hop: (NodeIndex, NodeIndex), step: ReturnStep) {
        let asked = self.asked.entry(hop).or_default();
        match step {
            ReturnStep::Mismatch => asked.mismatch = true,
            ReturnStep::Next(_) => asked.other = true,
        }
    }

    /// Whether every arrival that asked about `hop` answered a mismatch (and one did).
    pub(super) fn vetoes(&self, hop: (NodeIndex, NodeIndex)) -> bool {
        self.asked
            .get(&hop)
            .is_some_and(|asked| asked.mismatch && !asked.other)
    }

    /// Whether some hop is vetoed (the replay then runs [`ReplayState`]).
    pub(super) fn any(&self) -> bool {
        self.asked.keys().any(|&hop| self.vetoes(hop))
    }

    /// The vetoed hops.
    pub(super) fn certified(&self) -> BTreeSet<(NodeIndex, NodeIndex)> {
        self.asked
            .keys()
            .copied()
            .filter(|&hop| self.vetoes(hop))
            .collect()
    }

    /// The hops some arrival answered with a mismatch and some other arrival did not.
    pub(super) fn mixed(&self) -> usize {
        self.asked
            .values()
            .filter(|asked| asked.mismatch && asked.other)
            .count()
    }

    /// The framed pass that recorded `self` fell back after visiting `visited`.
    pub(super) fn fell_back(&mut self, visited: BTreeSet<NodeIndex>) {
        self.fallback = Some(visited);
    }

    /// A vetoed hop of the replay, published by [`Self::publish`].
    pub(super) fn defer(&mut self, cut: TraceCut, label: Option<FlowConfidence>) {
        self.deferred.push((cut, label));
    }

    /// The end of the replay of `root`: each deferred cut whose receiver the root did not reach
    /// is published with its ledger line, then the diagnostic line of a fallback root. An ordinary
    /// node-keyed walk has neither and returns at once.
    pub(super) fn publish(
        &mut self,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
    ) {
        if self.deferred.is_empty() && self.fallback.is_none() {
            return;
        }
        let reached = |trace: &Trace, node| {
            trace
                .frontier_by_root
                .get(&root)
                .is_some_and(|frontier| frontier.contains(&node))
        };
        for (cut, label) in std::mem::take(&mut self.deferred) {
            if reached(trace, cut.to) {
                continue;
            }
            let (from, to, relation, depth, reason) =
                (cut.from, cut.to, cut.relation, cut.depth, cut.reason);
            if let (true, Some(ledger)) = (trace.cuts.insert(cut), ledger) {
                let site = cpg.ledger_site(from, to, relation, ledger.site_view);
                cpg.log_trace_attempt(
                    ledger,
                    root,
                    from,
                    to,
                    relation,
                    site.as_ref(),
                    label,
                    depth,
                    Some(reason),
                );
            }
        }
        let Some(visited) = &self.fallback else {
            return;
        };
        if CodePropertyGraph::walk_proof_frame_diagnostics() {
            // A diagnostic only: it has no bearing on the walk, including when stderr is closed.
            let unreached = visited.iter().filter(|&&n| !reached(trace, n)).count();
            let _ = writeln!(
                std::io::stderr().lock(),
                "taint-walk-frames-replay vetoed={} mixed={} unreached_visited={}",
                self.certified().len(),
                self.mixed(),
                unreached
            );
        }
    }
}

/// The crossing depth of each node's last expansion in a [`ReplayState`] walk.
#[derive(Default)]
pub(super) struct ReplayRun {
    depth: BTreeMap<NodeIndex, usize>,
}

impl WalkRun for ReplayRun {
    type Key = NodeIndex;
}

impl ReplayRun {
    /// Whether a record made while expanding `from` at `depth` belongs to its last expansion.
    fn current(&self, from: NodeIndex, depth: usize) -> bool {
        self.depth.get(&from) == Some(&depth)
    }
}

/// The replay of a fallback root with a vetoed hop: the node-keyed state, except that a later
/// arrival with fewer (but at least one) crossings replaces the node's state and expands it again,
/// so a node expands at most twice. A vetoed hop can let an arrival with more crossings take a
/// shared node first; keeping only it would refuse at the cap a return the walk never needed to
/// cut. Above depth zero the only gate that reads the depth is the cap, so the later expansion
/// admits every hop the earlier one did, and each improved node's parent is the cheaper arrival.
#[derive(Clone, Copy)]
pub(super) struct ReplayState(NodeState);

impl WalkState for ReplayState {
    type Key = NodeIndex;
    type Run = ReplayRun;
    fn root(node: NodeIndex) -> Self {
        Self(NodeState::root(node))
    }
    fn key(&self) -> NodeIndex {
        self.0.key()
    }
    fn node(&self) -> NodeIndex {
        self.0.node()
    }
    fn depth(&self) -> usize {
        self.0.depth()
    }
    fn advance(&self, _run: &mut ReplayRun, hop: &Hop<'_>) -> Self {
        Self(self.0.advance(&mut (), hop))
    }
    /// Fewer crossings, never none: an arrival at depth zero would add the depth-zero CFG gate to
    /// a node whose earlier expansion reached past it (main keeps the first arrival there too).
    fn better(&self, old: &Self) -> bool {
        0 < self.depth() && self.depth() < old.depth()
    }
    fn open(&self, run: &mut ReplayRun, _cpg: &CodePropertyGraph) {
        run.depth.insert(self.node(), self.depth());
    }
    fn record(&self, run: &mut ReplayRun, next: &Self, _hop: &Hop<'_>) {
        run.depth.insert(next.node(), next.depth());
    }
    /// Drops the cuts and boundaries of superseded expansions, then publishes the vetoed returns.
    fn finish(
        run: ReplayRun,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool {
        trace
            .cuts
            .retain(|cut| cut.root != root || run.current(cut.from, cut.depth));
        trace
            .boundary
            .retain(|edge| edge.root != root || run.current(edge.from, edge.depth));
        vetoes
            .deferred
            .retain(|(cut, _)| run.current(cut.from, cut.depth));
        vetoes.publish(cpg, trace, root, ledger);
        false
    }
}
