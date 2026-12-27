//! Keep both kinds of witness when re-expansion changes the fallback's walk.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use crate::cpg::trace::{ReturnFlowMode, SameLineOrderView, Trace};
use crate::cpg::trace_cuts::CrossingLedger;
use crate::cpg::trace_descent::{DescentGateKey, LossReason};
use crate::cpg::trace_vetoes::{ReplayState, ReturnVetoes};
use crate::cpg::trace_walk::{ExcludedHops, NodeState};
use crate::cpg::walk_proofs::ProofCache;
use crate::cpg::{CodePropertyGraph, TaintCrossingPolicy};

impl CodePropertyGraph {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::cpg) fn replay_fallback(
        &self,
        trace: &mut Trace,
        root: NodeIndex,
        file: &str,
        line: usize,
        cfg_scope: Option<&BTreeSet<(String, usize)>>,
        has_cfg: bool,
        order: Option<&dyn SameLineOrderView>,
        (view, proofs): (Option<&dyn SameLineOrderView>, &mut ProofCache),
        descent: &mut BTreeMap<DescentGateKey, Result<(), LossReason>>,
        excluded: ExcludedHops<'_>,
        mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) {
        self.taint_trace_from_root::<ReplayState>(
            trace,
            root,
            file,
            line,
            cfg_scope,
            has_cfg,
            order,
            (view, &mut *proofs),
            descent,
            excluded,
            mode,
            policy,
            ledger,
            vetoes,
        );
        // Without a revised arrival the two walks expand the same queue and have one
        // witness per node. With a revision, a committed zero-crossing lane can hide
        // a child of the positive lane, so also keep the first-arrival witnesses.
        if vetoes.replay_reexpanded {
            let mut first = Trace::default();
            let mut first_vetoes = vetoes.for_first_arrivals();
            self.taint_trace_from_root::<NodeState>(
                &mut first,
                root,
                file,
                line,
                cfg_scope,
                has_cfg,
                order,
                (view, proofs),
                descent,
                excluded,
                mode,
                policy,
                None,
                &mut first_vetoes,
            );
            vetoes.go_entries.append(&mut first_vetoes.go_entries);
            let frontier = trace.frontier_by_root.entry(root).or_default();
            let mut kept = BTreeMap::new();
            for node in first.frontier_by_root.remove(&root).into_iter().flatten() {
                if frontier.insert(node) {
                    trace.added.keep((root, node), node, &mut kept, |child| {
                        let &(parent, relation) = first.parents_by_root.get(&(root, child))?;
                        Some(((parent, child, relation), parent))
                    });
                }
            }
        }
        vetoes.publish(self, trace, root, ledger);
    }
}
