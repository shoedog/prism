//! TEST ONLY, deleted in PR 5c: a verbatim copy of the pre-refactor `taint_trace_from_root` (main at
//! 842b9a218), kept as the oracle of the differential test in `trace_walk_tests`. A thread-local
//! switch routes the generic walk to it.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::graph::NodeIndex;

use super::trace::{ReturnFlowMode, SameLineOrderView, Trace};
use super::trace_cuts::{BoundaryEdge, CrossingLedger, TraceCut};
use super::trace_descent::{DescentGateKey, LossReason};
use super::walk_proofs::{ProofCache, ProofCtx};
use super::{CodePropertyGraph, CpgNode, Relation, TaintCrossingPolicy};

thread_local! {
    static LEGACY: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn legacy_walk_on() -> bool {
    LEGACY.with(Cell::get)
}

/// Run `f` with the generic walk routed to the legacy copy.
pub(super) fn with_legacy_walk<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            LEGACY.with(|l| l.set(self.0));
        }
    }
    let _restore = Restore(LEGACY.with(|l| l.replace(true)));
    f()
}

impl CodePropertyGraph {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn taint_trace_from_root_legacy(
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
        depths: &mut BTreeMap<(NodeIndex, NodeIndex), usize>,
        excluded_hops: &BTreeSet<(NodeIndex, NodeIndex)>,
        return_flow_mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
    ) {
        if !matches!(self.graph[root], CpgNode::Variable { .. }) {
            return;
        }
        let mut enqueued: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue = VecDeque::new();
        if enqueued.insert(root) {
            trace.frontier_by_root.entry(root).or_default().insert(root);
            depths.insert((root, root), 0);
            queue.push_back(root);
        }

        let mut logged_crossings = BTreeSet::new();
        let site_for = |from, to, relation| self.ledger_site(from, to, relation, ledger?.site_view);
        while let Some(node) = queue.pop_front() {
            let depth = depths[&(root, node)];
            for (next, rel, label, shortcut) in self.taint_neighbors(node, return_flow_mode) {
                if excluded_hops.contains(&(node, next)) {
                    continue;
                }
                let record_cut = |trace: &mut Trace, reason| {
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
                        self.log_trace_attempt(
                            ledger,
                            root,
                            node,
                            next,
                            rel,
                            site.as_ref(),
                            label,
                            depth,
                            Some(reason),
                        );
                    }
                };
                if shortcut {
                    record_cut(trace, LossReason::ShortcutSuppressed);
                    continue;
                }
                if !self.ordering_admits(node, next, rel, order, trace)
                    || !matches!(
                        self.node(next),
                        CpgNode::Variable { .. } | CpgNode::ReturnValue { .. }
                    )
                {
                    continue;
                }
                let mut relation = rel;
                let mut next_depth = depth;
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
                if let Some(kind) = kind {
                    if rel != Relation::ReturnFlow {
                        relation = Relation::CallDescent;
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
                    );
                    // Walk proofs, OFF by default; never enter the gate cache.
                    let mut proofs = ProofCtx {
                        view: proof_view,
                        label,
                        parent: trace.parents_by_root.get(&(root, node)).copied(),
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
                        let first = trace.boundary.insert(BoundaryEdge {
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
                            self.log_trace_attempt(
                                ledger,
                                root,
                                node,
                                next,
                                relation,
                                site.as_ref(),
                                label,
                                depth,
                                Some(reason),
                            );
                        }
                        continue;
                    }
                    if let Some(ledger) =
                        ledger.filter(|_| logged_crossings.insert((node, next, relation, location)))
                    {
                        self.log_trace_attempt(
                            ledger,
                            root,
                            node,
                            next,
                            relation,
                            site.as_ref(),
                            label,
                            depth,
                            None,
                        );
                    }
                    next_depth += 1;
                } else if depth == 0
                    && !self.cfg_valid(src_file, src_line, cfg_scope, has_cfg, next, proof_view)
                {
                    record_cut(trace, LossReason::CfgPruned);
                    continue;
                } else if let Some(reason) = (rel == Relation::ReturnInput)
                    .then(|| {
                        let mut proofs = ProofCtx {
                            view: proof_view,
                            label,
                            parent: trace.parents_by_root.get(&(root, node)).copied(),
                            cache: &mut *proof_cache,
                        };
                        self.walk_proof_verdicts(&mut proofs, rel, node, next, root)
                    })
                    .flatten()
                {
                    // Only a ReturnInput edge that survived the CFG cut above can be refused.
                    record_cut(trace, reason);
                    continue;
                } else if let Some(reason) = self.walk_proof_element_fence(
                    proof_view,
                    trace.parents_by_root.get(&(root, node)).copied(),
                    (node, next),
                ) {
                    // Rule (iv)'s element fence: a local cut, only with `iv,fence`.
                    record_cut(trace, reason);
                    continue;
                }

                if enqueued.insert(next) {
                    trace.frontier_by_root.entry(root).or_default().insert(next);
                    trace.parents_by_root.insert((root, next), (node, relation));
                    depths.insert((root, next), next_depth);
                    queue.push_back(next);
                    if let (Relation::ReturnInput, Some(ledger)) = (rel, ledger) {
                        self.log_trace_attempt(
                            ledger,
                            root,
                            node,
                            next,
                            rel,
                            site_for(node, next, rel).as_ref(),
                            label,
                            depth,
                            None,
                        );
                    }
                }
            }
        }
    }
}
