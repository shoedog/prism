//! Publish complete Go return witnesses from an isolated projection.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::{GoCall, GoVariant};
use crate::cpg::trace::{walk_root, ReturnFlowMode, SameLineOrderView, Trace};
use crate::cpg::trace_frames::FramedState;
use crate::cpg::trace_vetoes::{ReplayState, ReturnVetoes};
use crate::cpg::trace_walk::{ExcludedHops, NodeState};
use crate::cpg::walk_proofs::ProofCache;
use crate::cpg::{CodePropertyGraph, Relation, TaintCrossingPolicy};

impl CodePropertyGraph {
    /// Run an isolated projection for each eligible target of a pool touched by the base walk.
    /// Publication uses complete witnesses from that projection and keeps the base result intact.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::cpg) fn add_go_returns(
        &self,
        trace: &mut Trace,
        root: NodeIndex,
        file: &str,
        line: usize,
        cfg_scope: Option<&BTreeSet<(String, usize)>>,
        has_cfg: bool,
        order: Option<&dyn SameLineOrderView>,
        view: Option<&dyn SameLineOrderView>,
        excluded: ExcludedHops<'_>,
        mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) {
        let (Some(view), Some(reached)) = (view, trace.frontier_by_root.get(&root)) else {
            return;
        };
        let owners: BTreeSet<_> = reached
            .iter()
            .filter_map(|&node| self.node_file_fn(node))
            .collect();
        let projections: BTreeSet<_> = owners
            .iter()
            .flat_map(|owner| {
                self.go_return_sites
                    .pools(owner)
                    .map(move |pool| (owner, pool))
            })
            .collect();
        for (owner, pool) in projections {
            for kept in pool.iter().filter(|kept| super::matches_owner(kept, owner)) {
                let variant = GoVariant {
                    kept: kept.clone(),
                    removed: pool
                        .iter()
                        .filter(|target| *target != kept)
                        .cloned()
                        .collect(),
                };
                if self
                    .node_file_fn(root)
                    .is_some_and(|owner| variant.removes_owner(&owner))
                {
                    continue;
                }
                let mut stage = Trace::default();
                let mut vetoes = ReturnVetoes::default();
                vetoes.go_variant = Some(std::rc::Rc::new(variant));
                walk_root!(
                    self, true, &mut vetoes;
                    &mut stage, root, file, line, cfg_scope, has_cfg, order,
                    (Some(view), &mut ProofCache::default()), &mut BTreeMap::new(),
                    excluded, mode, policy, None,
                );
                let mut prefixes = BTreeMap::new();
                for &node in stage.frontier_by_root.get(&root).into_iter().flatten() {
                    if trace.frontier_by_root[&root].contains(&node) {
                        continue;
                    }
                    let mut path = stage.witness_hops(root, node);
                    if !path.last().is_some_and(|hop| hop.0 == root) {
                        continue;
                    }
                    path.reverse();
                    let note = self.go_return_note(root, &path, view);
                    if let Some((hop, note)) = note {
                        trace.go_return_hops.insert(hop, note);
                        trace.added.keep_path((root, node), &path, &mut prefixes);
                        trace.frontier_by_root.get_mut(&root).unwrap().insert(node);
                    }
                }
            }
        }
    }

    fn go_return_note(
        &self,
        root: NodeIndex,
        path: &[crate::cpg::trace_feeds::WitnessHop],
        view: &dyn SameLineOrderView,
    ) -> Option<((NodeIndex, NodeIndex), String)> {
        let mut crossing = None;
        let mut note = None;
        for &(from, to, relation) in path {
            match relation {
                // After the added return there is only one crossing left. The value
                // cannot have entered another call and still have budget to return.
                Relation::ReturnFlow if note.is_some() => return None,
                Relation::ReturnFlow if self.go_return_sites.is_result(to) => {
                    let (call, _) = self.go_return_sites.result_binding(to)?;
                    let entered = match crossing {
                        None => self.node_file_fn(root) == self.node_file_fn(from),
                        Some((actual, formal, Relation::CallDescent)) => self
                            .binding_site(actual, formal)
                            .is_ok_and(|site| GoCall::from(site) == *call),
                        _ => false,
                    };
                    if !entered {
                        return None;
                    }
                    let (_, text) =
                        crate::cpg::walk_proofs::return_flow_certificate(self, view, from, to)
                            .ok()?;
                    note = Some(((from, to), text?));
                }
                Relation::CallDescent
                    if note.is_some() && self.node(from).file().ends_with(".go") =>
                {
                    // Removing an implementer's method can also invalidate a different
                    // interface it satisfies. A retained argument edge does not prove that
                    // dispatch in the singleton. Only carry the new value into a proved
                    // non-interface call after the return.
                    let site = self.binding_site(from, to).ok()?;
                    let outcome = self.call_graph.resolve_call_site_binding(site);
                    let target = crate::cpg::build::singleton_exact(&outcome)?;
                    if target.kind == crate::resolution::ResolutionKind::InterfaceDispatch {
                        return None;
                    }
                }
                _ => {}
            }
            if matches!(relation, Relation::CallDescent | Relation::ReturnFlow) {
                crossing = Some((from, to, relation));
            }
        }
        note
    }
}
