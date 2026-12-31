//! Additive stages of the forward walk: wrapped assignments and final continuation.
//!
//! The walk of a root runs to its end first (projection, vetoes, replay and publication included)
//! and does not know the additive edges. Each stage starts from published nodes
//! and only adds nodes without a published witness. Final continuation follows Python constructor
//! arguments and Go element stores after the earlier walks. A new arrival can take ordinary hops,
//! wrapped assignments and further final-stage edges under the same crossing budget.
//!
//! - Framed continuation resumes published nodes with their frames. Constructor continuation can
//!   also resume a replay-only witness with its crossing depth and an unknown stack prefix.
//!   Without frames the walk resumes the published nodes directly.
//! - A new node gets a witness of its own: the whole route, from the root on, that one state of the
//!   walk took to it (of several, the one with the fewest crossings, then the shortest). It is kept
//!   beside the parents of the first walk ([`Trace::witness_hops`]), because it can enter a callee
//!   the root holds already by another call. The stage never projects or replays.
//! - The new nodes and refusals are named in [`Trace::added`]; no entry of the first walk moves.
//!
//! A root that is itself a read of a wrapped value stands on a line with no statement of its own,
//! so this stage takes the statement scope of the assignment it feeds, whose target line is one
//! certified line with a CFG statement. Without that scope the root gets no cross-line hop.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::graph::NodeIndex;

use super::flow_confidence::FlowConfidence;
use super::trace::{OrderingWarning, ReturnFlowMode, SameLineOrderView};
use super::trace_cuts::{BoundaryEdge, CrossingLedger};
use super::trace_descent::DescentGates;
use super::trace_frames::FramedState;
use super::trace_vetoes::ReturnVetoes;
use super::trace_walk::{ExcludedHops, NodeState, Walk, WalkState};
use super::walk_proofs::ProofCache;
use super::{CodePropertyGraph, Relation, TaintCrossingPolicy, Trace};

/// The routes added by wrapped assignments, Go interface returns, Python constructors and React
/// state. The first walk's parents stay in the trace. Added nodes have their own full witness routes.
#[derive(Debug, Clone, Default)]
pub struct AddedReach {
    /// `(root, node)`: reached only by an additive stage. The
    /// value is the place of the route's last hop in `hops`.
    nodes: BTreeMap<(NodeIndex, NodeIndex), usize>,
    hops: Vec<AddedHop>,
    go_returns: BTreeMap<(NodeIndex, NodeIndex), (NodeIndex, NodeIndex)>,
    /// First reached in the final stage, by a Python class call or a Go element store.
    constructors: BTreeSet<(NodeIndex, NodeIndex)>,
    /// Refused hops of the second stage whose target the root does not reach and the first walk
    /// has no refusal for.
    pub boundary: BTreeSet<BoundaryEdge>,
    /// Refused hops of the React state walk, considered after ordinary refusals.
    pub(crate) state_boundary: BTreeSet<BoundaryEdge>,
    /// Ordering warnings of the second stage that the first walks did not give.
    pub ordering_warnings: Vec<OrderingWarning>,
}

/// `(parent, node, relation)`.
pub(crate) type WitnessHop = (NodeIndex, NodeIndex, Relation);

/// A hop of a route, and the place of the hop before it (`None` at the root).
#[derive(Debug, Clone, Copy)]
struct AddedHop {
    hop: WitnessHop,
    before: Option<usize>,
}

impl AddedReach {
    pub(crate) fn constructor(&self, root: NodeIndex, node: NodeIndex) -> bool {
        self.constructors.contains(&(root, node))
    }
    pub(super) fn has_final(&self, root: NodeIndex) -> bool {
        self.constructors
            .range((root, NodeIndex::new(0))..=(root, NodeIndex::end()))
            .next()
            .is_some()
    }

    pub(super) fn mark_final(&mut self, root: NodeIndex, node: NodeIndex) {
        self.constructors.insert((root, node));
    }

    /// Whether `root` reaches `node` only in an additive stage.
    pub fn contains(&self, root: NodeIndex, node: NodeIndex) -> bool {
        self.nodes.contains_key(&(root, node))
    }

    /// The `(root, node)` pairs the additive stages reach.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeIndex, NodeIndex)> + '_ {
        self.nodes.keys().copied()
    }

    pub(crate) fn go_return(
        &self,
        root: NodeIndex,
        node: NodeIndex,
    ) -> Option<(NodeIndex, NodeIndex)> {
        self.go_returns.get(&(root, node)).copied()
    }

    /// Every hop of the kept routes.
    pub(super) fn hops(&self) -> impl Iterator<Item = WitnessHop> + '_ {
        self.hops.iter().map(|hop| hop.hop)
    }

    /// Share identical witness prefixes without merging different arrivals at a node.
    pub(super) fn keep_path(
        &mut self,
        reached: (NodeIndex, NodeIndex),
        path: &[WitnessHop],
        go_return: (NodeIndex, NodeIndex),
        prefixes: &mut BTreeMap<(Option<usize>, WitnessHop), usize>,
    ) {
        if self.keep_route(reached, path, prefixes) {
            self.go_returns.insert(reached, go_return);
        }
    }

    /// Keeps `path`, root first, as the route of `reached`, sharing identical prefixes. False
    /// for an empty path.
    pub(super) fn keep_route(
        &mut self,
        reached: (NodeIndex, NodeIndex),
        path: &[WitnessHop],
        prefixes: &mut BTreeMap<(Option<usize>, WitnessHop), usize>,
    ) -> bool {
        let mut before = None;
        for &hop in path {
            let index = *prefixes.entry((before, hop)).or_insert_with(|| {
                self.hops.push(AddedHop { hop, before });
                self.hops.len() - 1
            });
            before = Some(index);
        }
        if let Some(last) = before {
            self.nodes.insert(reached, last);
        }
        before.is_some()
    }

    /// Keeps the route that ends at `last` in the walk's own record, in which `up` gives the hop
    /// into a place and the place before it; `kept` holds the places of this record kept so far.
    fn keep<P: Copy + Ord>(
        &mut self,
        reached: (NodeIndex, NodeIndex),
        last: P,
        kept: &mut BTreeMap<P, usize>,
        up: impl Fn(P) -> Option<(WitnessHop, P)>,
    ) {
        let (mut route, mut at) = (Vec::new(), last);
        let mut before = loop {
            if let Some(&hop) = kept.get(&at) {
                break Some(hop);
            }
            let Some((hop, previous)) = up(at) else {
                break None;
            };
            route.push((at, hop));
            at = previous;
        };
        for (at, hop) in route.into_iter().rev() {
            self.hops.push(AddedHop { hop, before });
            before = Some(self.hops.len() - 1);
            kept.insert(at, self.hops.len() - 1);
        }
        self.nodes.extend(before.map(|last| (reached, last)));
    }
}

impl Trace {
    /// The witness of `node` under `root`, last hop first: the parents of the first walk or, for a
    /// node only an additive stage reaches, the route that stage took. It ends at the root, or at
    /// the first missing or repeated parent.
    pub(crate) fn witness_hops(&self, root: NodeIndex, node: NodeIndex) -> Vec<WitnessHop> {
        let mut out = Vec::new();
        if let Some(&last) = self.added.nodes.get(&(root, node)) {
            let mut at = Some(last);
            while let Some(AddedHop { hop, before }) = at.map(|at| self.added.hops[at]) {
                out.push(hop);
                at = before;
            }
            return out;
        }
        let (mut at, mut seen) = (node, BTreeSet::from([root]));
        while seen.insert(at) {
            let Some(&(parent, relation)) = self.parents_by_root.get(&(root, at)) else {
                break;
            };
            out.push((parent, at, relation));
            at = parent;
        }
        out
    }
}

/// The second stage's part of the walk loop: how many states at the head of the queue the first
/// walk expanded already.
pub(super) struct FeedStage {
    resumed: usize,
    pub kind: FeedKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum FeedKind {
    Wrapped,
    Final,
    DirectResult,
}

impl FeedStage {
    /// Whether the state just popped is one of the first walk's: only its cross-line hops are new.
    pub(super) fn resumes(&mut self) -> bool {
        let resumed = self.resumed > 0;
        self.resumed -= usize::from(resumed);
        resumed
    }
}

pub(super) type NeighborHop = (NodeIndex, Relation, Option<FlowConfidence>, bool);

impl CodePropertyGraph {
    pub(super) fn has_additive_feeds(&self) -> bool {
        self.value_feeds || self.has_final_feeds() || !self.direct_results.results.is_empty()
    }

    fn has_final_feeds(&self) -> bool {
        !self.constructor_arguments.is_empty() || !self.element_store_edges.is_empty()
    }

    pub(super) fn feed_neighbors(
        &self,
        kind: FeedKind,
        node: NodeIndex,
        mode: ReturnFlowMode,
        resumed: bool,
    ) -> Vec<NeighborHop> {
        if kind == FeedKind::Wrapped {
            return self.wrapped_neighbors(node, mode, resumed);
        }
        let mut hops = if resumed {
            Vec::new()
        } else {
            self.wrapped_neighbors(node, mode, false)
        };
        if kind == FeedKind::DirectResult {
            hops.extend(
                self.direct_results
                    .targets(node)
                    .map(|(to, relation)| (to, relation, Some(FlowConfidence::Exact), false)),
            );
            return hops;
        }
        hops.extend(
            self.constructor_arguments
                .targets(node)
                .map(|to| (to, Relation::DataFlow, Some(FlowConfidence::Exact), false)),
        );
        if !resumed
            && mode == ReturnFlowMode::On
            && self.node(node).file().ends_with(".go")
            && Self::walk_proof_frames(mode)
        {
            hops.extend(
                self.direct_results
                    .targets(node)
                    .map(|(to, relation)| (to, relation, Some(FlowConfidence::Exact), false)),
            );
        }
        hops.extend(
            self.element_store_edges
                .targets(node)
                .map(|(to, label)| (to, Relation::DataFlow, Some(label), false)),
        );
        hops
    }

    /// The hops of the second stage out of `node`: the cross-line ones, and the ordinary ones
    /// unless the first walk took them (`resumed`).
    pub(super) fn wrapped_neighbors(
        &self,
        node: NodeIndex,
        mode: ReturnFlowMode,
        resumed: bool,
    ) -> Vec<NeighborHop> {
        let mut hops = match resumed {
            true => Vec::new(),
            false => self.taint_neighbors(node, mode),
        };
        let feeds = self.value_feed_targets(node, mode).into_iter();
        hops.extend(feeds.map(|(to, cut)| (to, Relation::AssignmentPropagation, None, cut)));
        hops
    }

    /// The second stage for `root`, after its walk. The arguments are that walk's.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_feed_reach(
        &self,
        kind: FeedKind,
        trace: &mut Trace,
        root: NodeIndex,
        src_file: &str,
        src_line: usize,
        cfg_scope: Option<&BTreeSet<(String, usize)>>,
        has_cfg: bool,
        order: Option<&dyn SameLineOrderView>,
        (proof_view, proof_cache): (Option<&dyn SameLineOrderView>, &mut ProofCache),
        descent_gate_cache: &mut DescentGates,
        excluded_hops: ExcludedHops<'_>,
        return_flow_mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) {
        if match kind {
            FeedKind::Wrapped => !self.value_feeds,
            FeedKind::Final => !self.has_final_feeds(),
            FeedKind::DirectResult => {
                self.direct_results.results.is_empty() || vetoes.framed.is_none()
            }
        } {
            return;
        }
        let Some(published) = trace.frontier_by_root.get(&root) else {
            return;
        };
        let starts = |node: NodeIndex| match kind {
            FeedKind::Wrapped => self.feeds_across_lines(node),
            FeedKind::Final => {
                self.element_store_edges.has_targets(node)
                    || self.constructor_arguments.targets(node).next().is_some()
            }
            FeedKind::DirectResult => self.direct_results.outputs.contains_key(&node.index()),
        };
        if !published.iter().copied().any(starts) {
            return;
        }
        let first = vetoes.framed.take();
        let published = published.clone();
        let own_scope;
        let (src_line, cfg_scope) = if kind == FeedKind::Wrapped && self.feeds_across_lines(root) {
            let Some(line) = self.fed_statement_line(root, src_file, return_flow_mode) else {
                vetoes.framed = first;
                return;
            };
            own_scope = self.cfg_reachable_lines_unioned(src_file, line);
            (line, Some(&own_scope))
        } else {
            (src_line, cfg_scope)
        };
        // The new entries go to a trace of their own. The node-keyed state reads its parents there.
        let mut stage = Trace::default();
        let mut stage_vetoes = ReturnVetoes::default();
        stage_vetoes.go_variant = vetoes.go_variant.clone();
        stage_vetoes.track_go_entries = vetoes.track_go_entries;
        stage_vetoes.pools = vetoes.pools;
        macro_rules! walk_on {
            ($walk:expr) => {
                self.walk_on(
                    &mut stage,
                    root,
                    src_file,
                    src_line,
                    cfg_scope,
                    has_cfg,
                    order,
                    (proof_view, &mut *proof_cache),
                    descent_gate_cache,
                    excluded_hops,
                    return_flow_mode,
                    policy,
                    ledger,
                    &mut stage_vetoes,
                    $walk,
                )
            };
        }
        let first = if let Some(mut run) = first {
            run.buffers.clear();
            if kind == FeedKind::Final
                && (vetoes.fell_back_to_replay() || !self.element_store_edges.is_empty())
            {
                let framed: BTreeSet<_> = run.visits().iter().map(|visit| visit.node).collect();
                for &node in published.difference(&framed).filter(|&&node| {
                    starts(node)
                        && (vetoes.fell_back_to_replay()
                            || trace.added.go_return(root, node).is_some())
                }) {
                    run.open_replay_witness(self, root, &trace.witness_hops(root, node));
                }
            }
            let known = run.visits().len();
            let mut states = run.states();
            if kind != FeedKind::Wrapped {
                states.retain(|(state, _)| published.contains(&state.node));
            }
            let mut queue: Vec<_> = states
                .iter()
                .filter(|(s, _)| published.contains(&s.node) && starts(s.node))
                .collect();
            queue.sort_by(|a, b| a.1.cmp(&b.1));
            let queue: VecDeque<FramedState> = queue.into_iter().map(|(state, _)| *state).collect();
            let run = walk_on!(resume(
                kind,
                *run,
                states.iter().map(|(state, _)| *state),
                queue
            ));
            // The best new visit of each new node.
            let visits = run.visits();
            let rank = |i: usize| (visits[i].crossings, visits[i].path_len, i);
            let mut best = BTreeMap::new();
            for i in (known..visits.len()).filter(|&i| !published.contains(&visits[i].node)) {
                let old = best.entry(visits[i].node).or_insert(i);
                if rank(i) < rank(*old) {
                    *old = i;
                }
            }
            let up = |i: usize| {
                let before = visits[i].pred?;
                let hop = (visits[before].node, visits[i].node, visits[i].relation);
                Some((hop, before))
            };
            let mut kept = BTreeMap::new();
            for (node, last) in best {
                trace.added.keep((root, node), last, &mut kept, up);
            }
            Some(run)
        } else {
            None
        };
        if first.is_none() {
            // The state of a node is its first parent, here as in the first walk.
            let of_root = (root, NodeIndex::new(0))..=(root, NodeIndex::end());
            let known = trace.parents_by_root.range(of_root);
            stage.parents_by_root = known.map(|(&key, &entry)| (key, entry)).collect();
            let mut queue = Vec::new();
            let mut kept = BTreeMap::new();
            for &node in published.iter().filter(|&&node| starts(node)) {
                let hops = trace.witness_hops(root, node);
                if let Some(&(parent, _, relation)) = hops.first() {
                    stage
                        .parents_by_root
                        .insert((root, node), (parent, relation));
                }
                if let Some(&last) = trace.added.nodes.get(&(root, node)) {
                    kept.insert(node, last);
                }
                let crossed = |hop: &&WitnessHop| {
                    matches!(hop.2, Relation::CallDescent | Relation::ReturnFlow)
                };
                queue.push((hops.iter().filter(crossed).count(), hops.len(), node));
            }
            queue.sort();
            let queue = queue
                .into_iter()
                .map(|(depth, _, node)| NodeState::at(node, depth));
            // Only the key of a seen node is read.
            let seen = published.iter().map(|&node| NodeState::at(node, 0));
            walk_on!(resume(kind, (), seen, queue.collect()));
            let up = |node: NodeIndex| {
                let &(parent, relation) = stage.parents_by_root.get(&(root, node))?;
                Some(((parent, node, relation), parent))
            };
            for &node in stage.frontier_by_root.get(&root).into_iter().flatten() {
                if !trace.added.contains(root, node) {
                    trace.added.keep((root, node), node, &mut kept, up);
                }
            }
        }
        let of_root = (root, NodeIndex::new(0))..=(root, NodeIndex::end());
        let new = trace.added.nodes.range(of_root).map(|(&(_, node), _)| node);
        let frontier = trace.frontier_by_root.entry(root).or_default();
        frontier.extend(new);

        // The refusals and warnings of the stage.
        if let Some(mut run) = first {
            run.publish_buffers(self, &mut stage, root, ledger, frontier);
            if (kind == FeedKind::Wrapped && self.has_final_feeds())
                || (kind != FeedKind::DirectResult && !self.direct_results.results.is_empty())
                || (kind == FeedKind::DirectResult && !self.element_store_edges.is_empty())
            {
                vetoes.framed = Some(Box::new(run));
            }
        }
        if kind == FeedKind::Final {
            trace
                .added
                .constructors
                .extend(frontier.difference(&published).map(|&node| (root, node)));
            trace.cuts.extend(stage.cuts);
        }
        if !stage.boundary.is_empty() {
            let refused: BTreeSet<_> = trace
                .boundary
                .iter()
                .chain(&trace.added.boundary)
                .chain(&trace.added.state_boundary)
                .filter(|edge| edge.root == root)
                .map(|edge| (edge.from, edge.to))
                .collect();
            let new = |edge: &BoundaryEdge| {
                let known = refused.contains(&(edge.from, edge.to));
                frontier.contains(&edge.from) && !frontier.contains(&edge.to) && !known
            };
            let boundary = std::mem::take(&mut stage.boundary).into_iter();
            trace.added.boundary.extend(boundary.filter(new));
        }
        trace
            .added
            .ordering_warnings
            .extend(stage.ordering_warnings);
        vetoes.go_entries.append(&mut stage_vetoes.go_entries);
    }

    /// The one line of the targets `root` feeds, if a CFG statement stands there.
    fn fed_statement_line(
        &self,
        root: NodeIndex,
        file: &str,
        mode: ReturnFlowMode,
    ) -> Option<usize> {
        let targets = self.value_feed_targets(root, mode);
        let lines: BTreeSet<_> = targets
            .iter()
            .map(|&(to, _)| self.node(to).line())
            .collect();
        let line = *lines.first().filter(|_| lines.len() == 1)?;
        self.statement_at(file, line).map(|_| line)
    }
}

/// The walk that goes on from `run`: every state in `seen` was reached, those of `queue` have
/// cross-line hops to take.
fn resume<S: WalkState>(
    kind: FeedKind,
    run: S::Run,
    seen: impl Iterator<Item = S>,
    queue: VecDeque<S>,
) -> Walk<S> {
    let feeds = FeedStage {
        kind,
        resumed: queue.len(),
    };
    Walk {
        run,
        seen: seen.map(|state| (state.key(), state)).collect(),
        queue,
        feeds: Some(feeds),
    }
}
