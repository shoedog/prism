//! The second stage of the forward walk: what a wrapped assignment feeds across lines
//! (`value_feed.rs`).
//!
//! The walk of a root runs to its end first (projection, vetoes, replay and publication included)
//! and does not know the `ValueFeed` edges. This stage starts from the nodes that walk published
//! for the root and only adds nodes it did not publish:
//!
//! - It resumes the framed pass from the states that pass visited, so a return still leaves by the
//!   call the walk entered. A published node the framed pass did not visit starts nothing. Without
//!   frames it resumes the node-keyed walk from the published nodes.
//! - It publishes node-keyed, among the new nodes only, and never projects or replays: a new node
//!   gets the best chain (fewest crossings, then shortest) of hops this stage admitted from a node
//!   the root already holds, if that chain keeps the crossing cap and the depth-zero CFG gate. A
//!   new node without such a chain is not published.
//! - The new nodes and refusals are named in [`Trace::added`]; no entry of the first walk moves.
//!
//! A root that is itself a read of a wrapped value stands on a line with no statement of its own,
//! so this stage takes the statement scope of the assignment it feeds, whose target line is one
//! certified line with a CFG statement. Without that scope the root gets no cross-line hop.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

use petgraph::graph::NodeIndex;

use super::flow_confidence::FlowConfidence;
use super::trace::{OrderingWarning, ReturnFlowMode, SameLineOrderView, MAX_TAINT_DESCENT_DEPTH};
use super::trace_cuts::{byte_span, BoundaryEdge, CrossingLedger};
use super::trace_descent::{DescentGateKey, LossReason};
use super::trace_frames::FramedState;
use super::trace_vetoes::ReturnVetoes;
use super::trace_walk::{ExcludedHops, Hop, NodeState, Walk, WalkState};
use super::walk_proofs::ProofCache;
use super::{CodePropertyGraph, Relation, TaintCrossingPolicy, Trace};

/// What the second stage of the walks published. Every other field of the [`Trace`] keeps the
/// entries of the first walk as they are; its maps also hold the entries of `nodes`.
#[derive(Debug, Clone, Default)]
pub struct AddedReach {
    /// `(root, node)`: reached by a chain with a cross-line hop of a wrapped assignment only.
    pub nodes: BTreeSet<(NodeIndex, NodeIndex)>,
    /// Refused hops of the second stage whose target the root does not reach and the first walk
    /// has no refusal for.
    pub boundary: BTreeSet<BoundaryEdge>,
    /// Ordering warnings of the second stage that the first walks did not give.
    pub ordering_warnings: Vec<OrderingWarning>,
}

/// An admitted hop of the second stage.
struct Admitted {
    from: NodeIndex,
    to: NodeIndex,
    relation: Relation,
    crossed: bool,
}

/// The second stage's part of the walk loop.
#[derive(Default)]
pub(super) struct FeedStage {
    /// How many states at the head of the queue the first walk expanded already.
    resumed: usize,
    hops: Vec<Admitted>,
}

impl FeedStage {
    /// Whether the state just popped is one of the first walk's: only its cross-line hops are new.
    pub(super) fn resumes(&mut self) -> bool {
        let resumed = self.resumed > 0;
        self.resumed -= usize::from(resumed);
        resumed
    }

    pub(super) fn admitted(&mut self, hop: &Hop<'_>) {
        self.hops.push(Admitted {
            from: hop.from,
            to: hop.to,
            relation: hop.relation,
            crossed: hop.crossed,
        });
    }
}

/// A chain's rank: crossings, hops, then the place of its last node.
type Rank = (usize, usize, (String, usize, usize));

type NeighborHop = (NodeIndex, Relation, Option<FlowConfidence>, bool);

impl CodePropertyGraph {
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
    pub(super) fn add_wrapped_reach(
        &self,
        framed: bool,
        trace: &mut Trace,
        root: NodeIndex,
        src_file: &str,
        src_line: usize,
        cfg_scope: Option<&BTreeSet<(String, usize)>>,
        has_cfg: bool,
        order: Option<&dyn SameLineOrderView>,
        (proof_view, proof_cache): (Option<&dyn SameLineOrderView>, &mut ProofCache),
        descent_gate_cache: &mut BTreeMap<DescentGateKey, Result<(), LossReason>>,
        excluded_hops: ExcludedHops<'_>,
        return_flow_mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) {
        let first = vetoes.framed.take();
        let Some(published) = trace.frontier_by_root.get(&root) else {
            return;
        };
        if !self.value_feeds || !published.iter().any(|&node| self.feeds_across_lines(node)) {
            return;
        }
        let published = published.clone();
        let own_scope;
        let (src_line, cfg_scope) = if has_cfg && self.feeds_across_lines(root) {
            let Some(line) = self.fed_statement_line(root, src_file, return_flow_mode) else {
                return;
            };
            own_scope = self.cfg_reachable_lines_unioned(src_file, line);
            (line, Some(&own_scope))
        } else {
            (src_line, cfg_scope)
        };
        // The new entries go to a trace of their own. The node-keyed state reads its parents there.
        let of_root = (root, NodeIndex::new(0))..=(root, NodeIndex::end());
        let mut stage = Trace::default();
        let known = trace.parents_by_root.range(of_root);
        let known: BTreeMap<_, _> = known.map(|(&key, &entry)| (key, entry)).collect();
        let route = |node| route(&known, root, node);
        let starts = |node: &NodeIndex| published.contains(node) && self.feeds_across_lines(*node);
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
                    &mut ReturnVetoes::default(),
                    $walk,
                )
            };
        }
        let (hops, first) = if framed {
            let Some(mut run) = first else { return };
            run.buffers.clear();
            let states = run.states();
            let mut queue: Vec<_> = states.iter().filter(|(s, _)| starts(&s.node)).collect();
            queue.sort_by(|a, b| a.1.cmp(&b.1));
            let queue: VecDeque<FramedState> = queue.into_iter().map(|(state, _)| *state).collect();
            let (run, feeds) =
                walk_on!(resume(*run, states.iter().map(|(state, _)| *state), queue));
            (feeds, Some(run))
        } else {
            stage.parents_by_root = known.clone();
            let mut queue: Vec<_> = (published.iter().filter(|node| starts(node)))
                .filter_map(|&node| route(node).map(|(depth, hops)| (depth, hops, node)))
                .collect();
            queue.sort();
            let queue = queue
                .into_iter()
                .map(|(depth, _, node)| NodeState::at(node, depth));
            // Only the key of a seen node is read.
            let seen = published.iter().map(|&node| NodeState::at(node, 0));
            let (_, feeds) = walk_on!(resume((), seen, queue.collect()));
            (feeds, None)
        };
        let hops = hops.unwrap_or_default().hops;

        // The best chain of each new node.
        let zero_gate =
            |node| self.cfg_valid(src_file, src_line, cfg_scope, has_cfg, node, proof_view);
        let mut out_of: BTreeMap<NodeIndex, Vec<usize>> = BTreeMap::new();
        for (i, hop) in hops.iter().enumerate() {
            if !published.contains(&hop.to) {
                out_of.entry(hop.from).or_default().push(i);
            }
        }
        let mut heap: BinaryHeap<Reverse<(Rank, usize)>> = BinaryHeap::new();
        let offer = |heap: &mut BinaryHeap<_>, from: NodeIndex, (crossings, length)| {
            for &i in out_of.get(&from).into_iter().flatten() {
                let hop = &hops[i];
                let admitted = match hop.crossed {
                    true => crossings < MAX_TAINT_DESCENT_DEPTH,
                    false => crossings > 0 || zero_gate(hop.to),
                };
                if admitted {
                    let node = self.node(hop.to);
                    let (start, end) = byte_span(node);
                    let place = (node.file().to_owned(), start, end);
                    let crossings = crossings + usize::from(hop.crossed);
                    heap.push(Reverse(((crossings, length + 1, place), i)));
                }
            }
        };
        for &from in out_of.keys().filter(|node| published.contains(node)) {
            if let Some(at) = route(from) {
                offer(&mut heap, from, at);
            }
        }
        let frontier = trace.frontier_by_root.entry(root).or_default();
        while let Some(Reverse(((crossings, length, _), i))) = heap.pop() {
            let hop = &hops[i];
            if !frontier.insert(hop.to) {
                continue;
            }
            let entry = (hop.from, hop.relation);
            let old = trace.parents_by_root.insert((root, hop.to), entry);
            debug_assert!(old.is_none() && !published.contains(&hop.to));
            trace.added.nodes.insert((root, hop.to));
            offer(&mut heap, hop.to, (crossings, length));
        }

        // The refusals and warnings of the stage.
        if let Some(mut run) = first {
            run.publish_buffers(self, &mut stage, root, ledger, frontier);
        }
        let refused: BTreeSet<_> = (trace.boundary.iter())
            .filter(|edge| edge.root == root)
            .map(|edge| (edge.from, edge.to))
            .collect();
        let new = |edge: &BoundaryEdge| {
            let known = refused.contains(&(edge.from, edge.to));
            frontier.contains(&edge.from) && !frontier.contains(&edge.to) && !known
        };
        let boundary = std::mem::take(&mut stage.boundary).into_iter();
        trace.added.boundary.extend(boundary.filter(new));
        trace
            .added
            .ordering_warnings
            .extend(stage.ordering_warnings);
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
fn resume<S: WalkState>(run: S::Run, seen: impl Iterator<Item = S>, queue: VecDeque<S>) -> Walk<S> {
    let feeds = FeedStage {
        resumed: queue.len(),
        hops: Vec::new(),
    };
    Walk {
        run,
        seen: seen.map(|state| (state.key(), state)).collect(),
        queue,
        feeds: Some(feeds),
    }
}

/// The crossings and hops of the published chain `root .. node`; `None` when it does not end at
/// the root.
fn route(
    parents: &BTreeMap<(NodeIndex, NodeIndex), (NodeIndex, Relation)>,
    root: NodeIndex,
    node: NodeIndex,
) -> Option<(usize, usize)> {
    let (mut crossings, mut hops, mut at) = (0, 0, node);
    while at != root {
        let &(parent, relation) = parents.get(&(root, at)).filter(|_| hops <= parents.len())?;
        let crossed = matches!(relation, Relation::CallDescent | Relation::ReturnFlow);
        crossings += usize::from(crossed);
        hops += 1;
        at = parent;
    }
    Some((crossings, hops))
}
