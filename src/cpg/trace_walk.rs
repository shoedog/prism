//! The loop of `taint_trace_from_root` supports [`NodeState`], where the first insertion of a
//! node wins, and the framed state of `trace_frames`. When return flow is enabled, the framed
//! state runs by default or with explicit `PRISM_TAINT_WALK_PROOFS_REAL=return_flow`. Explicit
//! REAL `off` or an empty value selects [`NodeState`]. The unset default yields to compare
//! mode or an active filed `return_flow` rule. Each hook defaults to the node-keyed operation
//! or to a no-op. The loop returns whether the root must be walked again node-keyed (`finish`,
//! constant false for [`NodeState`]). That replay gets the framed pass's [`ReturnVetoes`]: a
//! return every arrival of the framed pass refused is a `return_not_entered_site` cut there too.
//!
//! The walk of a root is over at `finish`. What a wrapped assignment feeds across lines is a second
//! stage (`trace_feeds`): the same loop, resumed from the states of the first ([`Walk`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::trace::{ReturnFlowMode, SameLineOrderView, Trace};
use super::trace_cuts::{BoundaryEdge, CrossingLedger, SiteEvidence, TraceCut};
use super::trace_descent::{DescentGateKey, LossReason};
use super::trace_feeds::FeedStage;
use super::trace_frames::StackId;
use super::trace_vetoes::ReturnVetoes;
use super::walk_proofs::{ProofCache, ProofCtx};
use super::{
    BoundaryKind, CodePropertyGraph, CpgNode, FlowConfidence, Relation, TaintCrossingPolicy,
};

/// What the frame rule decides for a return crossing (framed state only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReturnStep {
    /// A certified return into a call other than the one the stack's top frame entered: no
    /// successor, a `return_not_entered_site` cut.
    Mismatch,
    /// The stack after an admitted return.
    Next(StackId),
}

/// The per-root storage of a walk; it also answers the frame rule, which the node-keyed walk has
/// none of.
pub(super) trait WalkRun: Default {
    /// The state key the rule reads its stack from.
    type Key;
    /// The rule's answer for the return crossing `from -> to` out of the state `key`; `None`
    /// (no rule) for the node-keyed walk.
    fn return_step(
        &mut self,
        _key: &Self::Key,
        _cpg: &CodePropertyGraph,
        _view: Option<&dyn SameLineOrderView>,
        _hop: (NodeIndex, NodeIndex),
    ) -> Option<(ReturnStep, Option<String>)> {
        None
    }
}

impl WalkRun for () {
    type Key = NodeIndex;
}

/// An accepted hop, as `advance` and `record` see it; `relation` is the admitted one.
pub(super) struct Hop<'a> {
    pub cpg: &'a CodePropertyGraph,
    pub view: Option<&'a dyn SameLineOrderView>,
    pub from: NodeIndex,
    pub to: NodeIndex,
    pub relation: Relation,
    pub label: Option<FlowConfidence>,
    pub crossed: bool,
    /// The stack after an admitted return crossing, as the frame rule answers (`None` elsewhere,
    /// and for the node-keyed walk, which has no rule).
    pub ret: Option<StackId>,
    /// The depth-zero CFG gate of the root's seed line, for a target node.
    pub zero_gate: &'a dyn Fn(NodeIndex) -> bool,
}

/// What the walk loop needs of a state.
pub(super) trait WalkState: Copy {
    type Key: Ord + Copy;
    /// Per-root storage (`()` for the node-keyed state).
    type Run: WalkRun<Key = Self::Key>;
    /// Diagnostics are buffered per expanded revision and published at the end (framed only).
    const FRAMED: bool = false;
    /// Crossing lines are deduplicated per expansion, not per root (a state that buffers them).
    const LOG_PER_EXPANSION: bool = Self::FRAMED;
    fn root(node: NodeIndex) -> Self;
    fn key(&self) -> Self::Key;
    fn node(&self) -> NodeIndex;
    fn depth(&self) -> usize;
    /// The state after the accepted `hop`.
    fn advance(&self, run: &mut Self::Run, hop: &Hop<'_>) -> Self;
    /// Whether `self` replaces the `old` state seen under the same key.
    fn better(&self, old: &Self) -> bool;
    /// The root state was inserted.
    fn open(&self, _run: &mut Self::Run, _cpg: &CodePropertyGraph) {}
    /// A queued revision a better one has replaced since.
    fn stale(&self, _run: &Self::Run) -> bool {
        false
    }
    /// The walk's entry into this state's node (the parent a proof reads).
    fn parent(
        &self,
        _run: &Self::Run,
        trace: &Trace,
        root: NodeIndex,
    ) -> Option<(NodeIndex, Relation)> {
        trace.parents_by_root.get(&(root, self.node())).copied()
    }
    /// `self` reached `next` by `hop` and `next` was inserted.
    fn record(&self, _run: &mut Self::Run, _next: &Self, _hop: &Hop<'_>) {}
    /// One crossing-ledger line (buffered by the framed state).
    #[allow(clippy::too_many_arguments)]
    fn log(
        _run: &mut Self::Run,
        cpg: &CodePropertyGraph,
        ledger: CrossingLedger<'_>,
        root: NodeIndex,
        (from, to, relation): (NodeIndex, NodeIndex, Relation),
        site: Option<&SiteEvidence>,
        label: Option<FlowConfidence>,
        (depth, reason): (usize, Option<LossReason>),
    ) {
        cpg.log_trace_attempt(ledger, root, from, to, relation, site, label, depth, reason);
    }
    /// The expansion of `self` is over; `scratch` holds what it recorded (framed only).
    fn expanded(&self, _run: &mut Self::Run, _scratch: Trace) {}
    /// The walk of `root` is over. `true`: it published nothing and the node-keyed walk must run
    /// for this root instead, with the return vetoes the walk left in `vetoes` (framed only).
    fn finish(
        run: Self::Run,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool;
}

/// Today's state: the node and the crossing depth; the first insertion of a node stays.
#[derive(Clone, Copy)]
pub(super) struct NodeState {
    node: NodeIndex,
    depth: usize,
}

impl NodeState {
    pub(super) fn at(node: NodeIndex, depth: usize) -> Self {
        Self { node, depth }
    }
}

impl WalkState for NodeState {
    type Key = NodeIndex;
    type Run = ();
    fn root(node: NodeIndex) -> Self {
        Self { node, depth: 0 }
    }
    fn key(&self) -> NodeIndex {
        self.node
    }
    fn node(&self) -> NodeIndex {
        self.node
    }
    fn depth(&self) -> usize {
        self.depth
    }
    fn advance(&self, _run: &mut (), hop: &Hop<'_>) -> Self {
        Self {
            node: hop.to,
            depth: self.depth + usize::from(hop.crossed),
        }
    }
    fn better(&self, _old: &Self) -> bool {
        false
    }
    /// Publishes the vetoed returns whose receivers the walk did not reach (a replay only).
    fn finish(
        _run: (),
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool {
        vetoes.publish(cpg, trace, root, ledger);
        false
    }
}

/// The hops a walk treats as absent: `(from, to, relation)`.
pub(super) type ExcludedHops<'a> = &'a dyn Fn(NodeIndex, NodeIndex, Relation) -> bool;

/// Where a walk stands: its storage, the state seen under each key and the states to expand.
pub(super) struct Walk<S: WalkState> {
    pub run: S::Run,
    pub seen: BTreeMap<S::Key, S>,
    pub queue: VecDeque<S>,
    /// The second stage (`trace_feeds`); `None` in the walk of a root, which has no knowledge of
    /// the cross-line hops.
    pub feeds: Option<FeedStage>,
}

impl CodePropertyGraph {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn taint_trace_from_root<S: WalkState>(
        &self,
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
    ) -> bool {
        if !matches!(self.graph[root], CpgNode::Variable { .. }) {
            return false;
        }
        let mut run = S::Run::default();
        let mut seen: BTreeMap<S::Key, S> = BTreeMap::new();
        let mut queue: VecDeque<S> = VecDeque::new();
        let root_state = S::root(root);
        if seen.insert(root_state.key(), root_state).is_none() {
            root_state.open(&mut run, self);
            if !S::FRAMED {
                trace.frontier_by_root.entry(root).or_default().insert(root);
            }
            queue.push_back(root_state);
        }
        let walk = Walk::<S> {
            run,
            seen,
            queue,
            feeds: None,
        };
        let run = self.walk_on(
            trace,
            root,
            src_file,
            src_line,
            cfg_scope,
            has_cfg,
            order,
            (proof_view, proof_cache),
            descent_gate_cache,
            excluded_hops,
            return_flow_mode,
            policy,
            ledger,
            vetoes,
            walk,
        );
        S::finish(run, self, trace, root, ledger, vetoes)
    }

    /// The walk loop: expands the queued states until none is left.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn walk_on<S: WalkState>(
        &self,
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
        walk: Walk<S>,
    ) -> S::Run {
        let Walk {
            mut run,
            mut seen,
            mut queue,
            mut feeds,
        } = walk;
        let mut logged_crossings = BTreeSet::new();
        let go_returns = S::FRAMED && !vetoes.is_fallback();
        let mut go_gaps = BTreeSet::new();
        let mut go_hops = BTreeMap::new();
        let mut go_owners = BTreeSet::new();
        let site_for = |from, to, relation| self.ledger_site(from, to, relation, ledger?.site_view);
        let zero_gate = |n| self.cfg_valid(src_file, src_line, cfg_scope, has_cfg, n, proof_view);
        while let Some(state) = queue.pop_front() {
            let resumed = feeds.as_mut().is_some_and(FeedStage::resumes);
            if state.stale(&run) {
                continue;
            }
            if S::LOG_PER_EXPANSION {
                logged_crossings.clear();
            }
            let mut scratch = Trace::default();
            let (node, depth) = (state.node(), state.depth());
            if return_flow_mode == ReturnFlowMode::On
                && self.go_return_sites.has_gaps()
                && self.node(node).file().ends_with(".go")
            {
                if let Some(owner) = self.node_file_fn(node) {
                    if go_owners.insert(owner.clone()) {
                        let callee = proof_cache
                            .go_callee_gaps
                            .entry(owner.clone())
                            .or_insert_with(|| self.go_return_sites.gaps_for_callee(self, &owner));
                        go_gaps.extend(callee.iter().cloned());
                    }
                    go_gaps.extend(
                        self.go_return_sites
                            .at_node(&owner, super::trace_cuts::byte_span(self.node(node))),
                    );
                }
            }
            let out = if S::FRAMED { &mut scratch } else { &mut *trace };
            let hops = match feeds {
                None => self.taint_neighbors(node, return_flow_mode),
                Some(_) => self.wrapped_neighbors(node, return_flow_mode, resumed),
            };
            for (next, rel, label, shortcut) in hops {
                if excluded_hops(node, next, rel) {
                    continue;
                }
                let record_cut = |trace: &mut Trace, run: &mut S::Run, reason| {
                    let site = site_for(node, next, rel);
                    let first = trace.cuts.insert(TraceCut {
                        root,
                        from: node,
                        to: next,
                        reason,
                        relation: rel,
                        site: site.as_ref().map(|site| site.location),
                        depth,
                    });
                    if let (true, Some(ledger)) = (first, ledger) {
                        S::log(
                            run,
                            self,
                            ledger,
                            root,
                            (node, next, rel),
                            site.as_ref(),
                            label,
                            (depth, Some(reason)),
                        );
                    }
                };
                if shortcut {
                    record_cut(out, &mut run, LossReason::ShortcutSuppressed);
                    continue;
                }
                if !self.ordering_admits(node, next, rel, order, out)
                    || !matches!(
                        self.node(next),
                        CpgNode::Variable { .. } | CpgNode::ReturnValue { .. }
                    )
                {
                    continue;
                }
                let mut relation = rel;
                let mut crossed = false;
                let go_return = rel == Relation::ReturnFlow && self.go_return_sites.is_result(next);
                let mut return_note = None;
                let kind = self.crossing_kind(node, next, rel, label).or_else(|| {
                    // OFF (no real rule): None, so the walk is main's. At depth zero only a hop
                    // that survives the CFG test is fenced: a CFG-impossible one keeps main's
                    // `CfgPruned` cut, so no sink boundary lands on an earlier read.
                    self.walk_proof_self_binding(node, next, rel).filter(|_| {
                        depth > 0
                            || self
                                .cfg_valid(src_file, src_line, cfg_scope, has_cfg, next, proof_view)
                    })
                });
                let mut ret = None;
                if let Some(kind) = kind {
                    if rel != Relation::ReturnFlow {
                        relation = Relation::CallDescent;
                    } else if kind == BoundaryKind::CrossFunction {
                        // The frame rule (framed state only), before the cap: a certified return
                        // into a call the stack did not enter is a cut, so a capped one is too.
                        // `self_return` (another kind) keeps its priority. The node-keyed replay
                        // of a fallback root has no rule; at the same point it cuts a return every
                        // framed arrival refused, published once the replay is over.
                        match run.return_step(&state.key(), self, proof_view, (node, next)) {
                            Some((ReturnStep::Mismatch, _)) => {
                                record_cut(out, &mut run, LossReason::ReturnNotEnteredSite);
                                continue;
                            }
                            Some((ReturnStep::Next(stack), note)) => {
                                ret = Some(stack);
                                return_note = note;
                            }
                            None if vetoes.vetoes((node, next)) => {
                                let site = site_for(node, next, rel);
                                let cut = TraceCut {
                                    root,
                                    from: node,
                                    to: next,
                                    reason: LossReason::ReturnNotEnteredSite,
                                    relation: rel,
                                    site: site.as_ref().map(|site| site.location),
                                    depth,
                                };
                                vetoes.defer(cut, label);
                                continue;
                            }
                            None => {}
                        }
                    }
                    if go_return
                        && (!go_returns
                            || (kind == BoundaryKind::CrossFunction
                                && (return_note.is_none()
                                    || ret == Some(super::trace_frames::Stacks::UNKNOWN))))
                    {
                        let receiver = self.node(next);
                        let reason = if go_returns {
                            "call frame unavailable"
                        } else {
                            "node-keyed walk or replay"
                        };
                        go_gaps.insert(format!(
                            "Go interface return at {}:{} omitted ({reason})",
                            receiver.file(),
                            receiver.line(),
                        ));
                        continue;
                    }
                    // A synthetic value shared with a singleton keeps that edge's legacy CFG gate.
                    if rel == Relation::ReturnFlow
                        && !go_return
                        && depth == 0
                        && matches!(self.node(node), CpgNode::ReturnValue { .. })
                        && !zero_gate(node)
                    {
                        continue;
                    }
                    let gate = self.crossing_gate(
                        kind,
                        relation,
                        node,
                        next,
                        label,
                        depth,
                        descent_gate_cache,
                        policy,
                        go_return,
                    );
                    // Walk proofs, OFF by default; never enter the gate cache.
                    let mut proofs = ProofCtx {
                        view: proof_view,
                        label,
                        parent: state.parent(&run, out, root),
                        cache: &mut *proof_cache,
                    };
                    let gate = match gate {
                        Ok(()) => self
                            .walk_proof_verdicts(&mut proofs, relation, node, next, root)
                            .map_or(Ok(()), Err),
                        Err(reason) => Err(reason),
                    };
                    let site = site_for(node, next, relation);
                    let location = site.as_ref().map(|site| site.location);
                    if let Err(reason) = gate {
                        if go_return && reason == LossReason::DepthCap {
                            let receiver = self.node(next);
                            go_gaps.insert(format!(
                                "Go interface return at {}:{} omitted (crossing depth cap)",
                                receiver.file(),
                                receiver.line()
                            ));
                        }
                        let first = out.boundary.insert(BoundaryEdge {
                            root,
                            from: node,
                            to: next,
                            kind,
                            reason,
                            relation,
                            site: location,
                            depth,
                        });
                        if let (true, Some(ledger)) = (first, ledger) {
                            S::log(
                                &mut run,
                                self,
                                ledger,
                                root,
                                (node, next, relation),
                                site.as_ref(),
                                label,
                                (depth, Some(reason)),
                            );
                        }
                        continue;
                    }
                    if let Some(ledger) =
                        ledger.filter(|_| logged_crossings.insert((node, next, relation, location)))
                    {
                        S::log(
                            &mut run,
                            self,
                            ledger,
                            root,
                            (node, next, relation),
                            site.as_ref(),
                            label,
                            (depth, None),
                        );
                    }
                    crossed = true;
                } else if depth == 0
                    && !self.cfg_valid_with_go_return(
                        src_file,
                        src_line,
                        cfg_scope,
                        has_cfg,
                        next,
                        proof_view,
                        go_returns
                            && rel == Relation::ReturnInput
                            && self.graph.edges(next).any(|edge| {
                                matches!(edge.weight(), super::CpgEdge::ReturnFlow { .. })
                                    && self.go_return_sites.is_result(edge.target())
                            }),
                    )
                {
                    record_cut(out, &mut run, LossReason::CfgPruned);
                    continue;
                } else if let Some(reason) = (rel == Relation::ReturnInput)
                    .then(|| {
                        let mut proofs = ProofCtx {
                            view: proof_view,
                            label,
                            parent: state.parent(&run, out, root),
                            cache: &mut *proof_cache,
                        };
                        self.walk_proof_verdicts(&mut proofs, rel, node, next, root)
                    })
                    .flatten()
                {
                    // Only a ReturnInput edge that survived the CFG cut above can be refused.
                    record_cut(out, &mut run, reason);
                    continue;
                } else if let Some(reason) = self.walk_proof_element_fence(
                    proof_view,
                    state.parent(&run, out, root),
                    (node, next),
                ) {
                    // Rule (iv)'s element fence: a local cut, only with `iv,fence`.
                    record_cut(out, &mut run, reason);
                    continue;
                }

                let hop = Hop {
                    cpg: self,
                    view: proof_view,
                    from: node,
                    to: next,
                    relation,
                    label,
                    crossed,
                    ret,
                    zero_gate: &zero_gate,
                };
                let next_state = state.advance(&mut run, &hop);
                let first = match seen.get(&next_state.key()) {
                    None => true,
                    Some(old) => next_state.better(old),
                };
                if first {
                    seen.insert(next_state.key(), next_state);
                    state.record(&mut run, &next_state, &hop);
                    out.frontier_by_root.entry(root).or_default().insert(next);
                    out.parents_by_root.insert((root, next), (node, relation));
                    if let Some(note) = return_note {
                        go_hops.insert((node, next), note);
                    }
                    queue.push_back(next_state);
                    if let (Relation::ReturnInput, Some(ledger)) = (rel, ledger) {
                        S::log(
                            &mut run,
                            self,
                            ledger,
                            root,
                            (node, next, rel),
                            site_for(node, next, rel).as_ref(),
                            label,
                            (depth, None),
                        );
                    }
                }
            }
            state.expanded(&mut run, scratch);
        }
        if !go_gaps.is_empty() {
            trace
                .go_return_gaps
                .entry(root)
                .or_default()
                .extend(go_gaps);
        }
        trace.go_return_hops.extend(go_hops);
        run
    }
}
