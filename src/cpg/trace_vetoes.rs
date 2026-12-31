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
//! [`ReplayState`]: the node-keyed walk in two lanes per node. In the positive lane a later arrival
//! with fewer (but at least one) crossings replaces the node's state and expands it again; a
//! depth-zero arrival that comes after a positive one opens the node's depth-zero lane and expands
//! it again under the depth-zero CFG gate, beside the positive lane. Each node publishes one
//! witness lane (the late depth-zero one only when a published entry hangs off it), with the cuts
//! and boundaries of that lane's last expansion; a node whose witness chain would exceed the cap
//! or cross the depth-zero gate is not published. A replay with no vetoed hop is the node-keyed
//! walk exactly. Its crossing-ledger lines are held until then and printed only for the witness
//! expansions of published nodes, in walk order. With explicit
//! `PRISM_TAINT_WALK_PROOFS_REAL=return_flow` a fallback root prints
//! `taint-walk-frames-replay vetoed=<n> mixed=<m> unreached_visited=<k>` after its replay: the
//! vetoed hops, the hops with a mismatch and another answer, and the nodes the framed pass visited
//! that the replay did not reach.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use petgraph::graph::NodeIndex;

use super::trace::MAX_TAINT_DESCENT_DEPTH;
use super::trace_cuts::{CrossingLedger, SiteEvidence, TraceCut};
use super::trace_descent::LossReason;
use super::trace_frames::FramedRun;
use super::trace_walk::{Hop, NodeState, ReturnStep, WalkRun, WalkState};
use super::{CodePropertyGraph, FlowConfidence, Relation, Trace};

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

/// Whether a framed walk remembers the call at a descent into one of several certain targets of a
/// Go interface call (`trace_frames`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Pools {
    #[default]
    Keep,
    /// The projection of a walk with such a frame dropped a node: the root is walked again.
    Again,
    /// That second walk and all that follows it for the root: no such frames.
    Without,
}

/// The per-root return vetoes: recorded by the framed pass, consulted by its replay.
#[derive(Debug, Default)]
pub(super) struct ReturnVetoes {
    pub(super) go_variant: Option<std::rc::Rc<super::go_returns::GoVariant>>,
    pub(super) track_go_entries: bool,
    pub(super) pools: Pools,
    pub(super) go_entries: BTreeSet<(NodeIndex, NodeIndex)>,
    asked: BTreeMap<(NodeIndex, NodeIndex), Asked>,
    /// The nodes the framed pass visited; `Some` only once that pass fell back.
    fallback: Option<BTreeSet<NodeIndex>>,
    /// The replay's vetoed hops, published when the replay is over.
    deferred: Vec<(TraceCut, Option<FlowConfidence>)>,
    /// The completed framed pass retained for wrapped assignments or constructor continuation
    /// (`trace_feeds`).
    pub(super) framed: Option<Box<FramedRun>>,
}

#[cfg(test)]
thread_local! {
    /// The second walks of roots (projections not counted).
    pub(super) static SECOND_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Every walk as before #1382: no frames of pools.
    pub(super) static NO_POOLS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl ReturnVetoes {
    /// Asks for a second framed walk. Nothing of the first one is kept, its votes and Go entries
    /// included.
    pub(super) fn discard_for_pools(&mut self) {
        *self = Self {
            go_variant: self.go_variant.take(),
            track_go_entries: self.track_go_entries,
            pools: Pools::Again,
            ..Self::default()
        };
    }

    /// Whether the framed walk must run once more, now without the frames of pools.
    pub(super) fn again_without_pools(&mut self) -> bool {
        let again = self.pools == Pools::Again;
        if again {
            self.pools = Pools::Without;
            #[cfg(test)]
            SECOND_WALKS.with(|n| n.set(n.get() + usize::from(self.go_variant.is_none())));
        }
        again
    }

    pub(super) fn keeps_pools(&self) -> bool {
        #[cfg(test)]
        if NO_POOLS.with(std::cell::Cell::get) {
            return false;
        }
        self.pools == Pools::Keep
    }

    pub(super) fn fell_back_to_replay(&self) -> bool {
        self.fallback.is_some()
    }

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
        if self.go_variant.is_none() && CodePropertyGraph::walk_proof_frame_diagnostics() {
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

/// One entry of a node into a lane of a [`ReplayState`] walk.
#[derive(Clone, Copy)]
struct Link {
    parent: NodeIndex,
    relation: Relation,
    crossed: bool,
    /// The hop passes the depth-zero CFG gate (or is a crossing, or was taken at depth zero).
    gated: bool,
    /// The parent was the late depth-zero lane of its node.
    via_late: bool,
}

/// Per lane (`(node, depth zero)`): the crossing depth and the entry of its last expansion.
#[derive(Default)]
pub(super) struct ReplayRun {
    depth: BTreeMap<(NodeIndex, bool), usize>,
    links: BTreeMap<(NodeIndex, bool), Link>,
    /// Nodes first reached with no crossing: a later arrival with crossings joins that lane and
    /// is refused there, as in main.
    zero_first: BTreeSet<NodeIndex>,
    /// Nodes whose depth-zero lane opened after their positive one.
    late: BTreeSet<NodeIndex>,
    /// Crossing-ledger lines in walk order, printed at the end for the published expansions.
    logged: Vec<Logged>,
}

/// A crossing-ledger line of a [`ReplayState`] walk, held until the witness lanes are chosen.
struct Logged {
    hop: (NodeIndex, NodeIndex, Relation),
    label: Option<FlowConfidence>,
    depth: usize,
    reason: Option<LossReason>,
}

impl WalkRun for ReplayRun {
    type Key = (NodeIndex, bool);
}

impl ReplayRun {
    /// The lane that witnesses `node`: the depth-zero one unless it opened late and nothing
    /// published hangs off it.
    fn witness(&self, committed: &BTreeSet<NodeIndex>, node: NodeIndex) -> Option<(bool, Link)> {
        let zero = !self.late.contains(&node) || committed.contains(&node);
        let lane = |z| self.links.get(&(node, z)).map(|&link| (z, link));
        if zero {
            lane(true).or_else(|| lane(false))
        } else {
            lane(false)
        }
    }
}

/// The replay of a fallback root with a vetoed hop. A vetoed hop can let an arrival with more
/// crossings take a shared node first; keeping only it would refuse at the cap a return the walk
/// never needed to cut. So each node has two lanes, keyed apart. The positive lane is the
/// node-keyed state, except that a later arrival with fewer crossings replaces it and expands the
/// node again: above depth zero the only gate that reads the depth is the cap, so the later
/// expansion admits every hop the earlier one did. The depth-zero lane opens on the first arrival
/// with no crossing; one that comes after a positive arrival (late) expands the node again under
/// the depth-zero CFG gate, without replacing the positive lane. At the end each node publishes
/// one witness lane (its entry and the cuts and boundaries of that lane's last expansion): a late
/// lane only when a published entry hangs off its expansion. A node whose witness chain then
/// fails the cap or crosses the depth-zero gate (a read the positive lane reached past the gate
/// of a node that a late lane witnesses) is not published.
#[derive(Clone, Copy)]
pub(super) struct ReplayState(NodeState, bool);

impl WalkState for ReplayState {
    type Key = (NodeIndex, bool);
    type Run = ReplayRun;
    const LOG_PER_EXPANSION: bool = true;
    fn root(node: NodeIndex) -> Self {
        Self(NodeState::root(node), true)
    }
    fn key(&self) -> (NodeIndex, bool) {
        (self.0.node(), self.1)
    }
    fn node(&self) -> NodeIndex {
        self.0.node()
    }
    fn depth(&self) -> usize {
        self.0.depth()
    }
    fn advance(&self, run: &mut ReplayRun, hop: &Hop<'_>) -> Self {
        let next = self.0.advance(&mut (), hop);
        let zero = next.depth() == 0 || run.zero_first.contains(&next.node());
        Self(next, zero)
    }
    /// Fewer crossings in the same lane (the depth-zero lane holds depth zero only).
    fn better(&self, old: &Self) -> bool {
        self.depth() < old.depth()
    }
    fn open(&self, run: &mut ReplayRun, _cpg: &CodePropertyGraph) {
        run.depth.insert(self.key(), 0);
        run.zero_first.insert(self.node());
    }
    fn parent(&self, run: &ReplayRun, _: &Trace, _: NodeIndex) -> Option<(NodeIndex, Relation)> {
        run.links.get(&self.key()).map(|l| (l.parent, l.relation))
    }
    fn record(&self, run: &mut ReplayRun, next: &Self, hop: &Hop<'_>) {
        let node = next.node();
        if next.1 {
            if run.depth.contains_key(&(node, false)) {
                run.late.insert(node);
            } else {
                run.zero_first.insert(node);
            }
        }
        let link = Link {
            parent: hop.from,
            relation: hop.relation,
            crossed: hop.crossed,
            gated: hop.crossed || next.1 || (hop.zero_gate)(node),
            via_late: self.1 && run.late.contains(&self.node()),
        };
        run.depth.insert(next.key(), next.depth());
        run.links.insert(next.key(), link);
    }
    fn log(
        run: &mut ReplayRun,
        _: &CodePropertyGraph,
        _: CrossingLedger<'_>,
        _: NodeIndex,
        hop: (NodeIndex, NodeIndex, Relation),
        _: Option<&SiteEvidence>,
        label: Option<FlowConfidence>,
        (depth, reason): (usize, Option<LossReason>),
    ) {
        run.logged.push(Logged {
            hop,
            label,
            depth,
            reason,
        });
    }
    /// Chooses each node's witness lane, publishes the nodes whose witness chain the walk could
    /// take, with the records of their witness expansions, then the vetoed returns.
    fn finish(
        mut run: ReplayRun,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool {
        let logged = std::mem::take(&mut run.logged);
        let nodes: BTreeSet<NodeIndex> = run.links.keys().map(|&(node, _)| node).collect();
        let mut committed = BTreeSet::new();
        loop {
            let need: BTreeSet<_> = (nodes.iter())
                .filter_map(|&n| run.witness(&committed, n))
                .filter(|(_, l)| l.via_late && !committed.contains(&l.parent))
                .map(|(_, l)| l.parent)
                .collect();
            if need.is_empty() {
                break;
            }
            committed.extend(need);
        }
        let mut children: BTreeMap<NodeIndex, Vec<(NodeIndex, Link)>> = BTreeMap::new();
        for &n in &nodes {
            if let Some((_, link)) = run.witness(&committed, n) {
                children.entry(link.parent).or_default().push((n, link));
            }
        }
        // Depth-first from the root: (node, chain still at depth zero, crossings).
        let (mut valid, mut stack) = (BTreeSet::from([root]), vec![(root, true, 0)]);
        while let Some((n, zero, crossings)) = stack.pop() {
            for &(c, l) in children.get(&n).into_iter().flatten() {
                let depth = crossings + usize::from(l.crossed);
                let ok = depth <= MAX_TAINT_DESCENT_DEPTH && (!zero || l.crossed || l.gated);
                if ok && valid.insert(c) {
                    stack.push((c, zero && !l.crossed, depth));
                    trace
                        .parents_by_root
                        .insert((root, c), (l.parent, l.relation));
                }
            }
        }
        if let Some(frontier) = trace.frontier_by_root.get_mut(&root) {
            frontier.retain(|n| valid.contains(n));
        }
        trace
            .parents_by_root
            .retain(|&(r, n), _| r != root || valid.contains(&n));
        let lane = |n: NodeIndex| match run.witness(&committed, n) {
            Some((zero, _)) => zero,
            None => true,
        };
        let current = |from: NodeIndex, depth: usize| {
            valid.contains(&from) && run.depth.get(&(from, lane(from))) == Some(&depth)
        };
        trace
            .cuts
            .retain(|cut| cut.root != root || current(cut.from, cut.depth));
        trace
            .boundary
            .retain(|edge| edge.root != root || current(edge.from, edge.depth));
        vetoes
            .deferred
            .retain(|(cut, _)| current(cut.from, cut.depth));
        // The ledger lines of the published expansions, in walk order.
        if let Some(ledger) = ledger {
            for line in logged.iter().filter(|line| current(line.hop.0, line.depth)) {
                let (from, to, relation) = line.hop;
                let site = cpg.ledger_site(from, to, relation, ledger.site_view);
                cpg.log_trace_attempt(
                    ledger,
                    root,
                    from,
                    to,
                    relation,
                    site.as_ref(),
                    line.label,
                    line.depth,
                    line.reason,
                );
            }
        }
        vetoes.publish(cpg, trace, root, ledger);
        false
    }
}
