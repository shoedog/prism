//! Publish complete Go return witnesses from an isolated projection.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::{GoCall, GoVariant, Owner};
use crate::call_graph::FunctionId;
use crate::cpg::trace::{walk_root, ReturnFlowMode, SameLineOrderView, Trace};
use crate::cpg::trace_frames::FramedState;
use crate::cpg::trace_vetoes::{ReplayState, ReturnVetoes};
use crate::cpg::trace_walk::{ExcludedHops, NodeState};
use crate::cpg::walk_proofs::ProofCache;
use crate::cpg::{CodePropertyGraph, CpgEdge, Relation, TaintCrossingPolicy};

type ReturnHop = (NodeIndex, NodeIndex);
type Calls = BTreeMap<GoCall, Vec<ReturnHop>>;
type Entries<'a> = BTreeMap<&'a GoCall, BTreeSet<NodeIndex>>;

// The entry and suffix bounds rely on a descent plus return spending the whole budget.
const _: () = assert!(crate::cpg::trace::MAX_TAINT_DESCENT_DEPTH == 2);

/// Derived from the cached site bindings and graph, once for each assembled CPG.
#[derive(Debug, Default)]
pub(in crate::cpg) struct ReturnIndex {
    by_target: BTreeMap<Owner, Calls>,
    by_caller: BTreeMap<Owner, BTreeSet<(Owner, GoCall)>>,
    pools: BTreeMap<Owner, BTreeSet<Vec<FunctionId>>>,
    wrapped_owners: BTreeSet<Owner>,
}

impl ReturnIndex {
    fn new(cpg: &CodePropertyGraph) -> Self {
        let mut index = Self::default();
        for (&node, call) in &cpg.go_return_sites.results {
            let to = NodeIndex::new(node);
            for edge in cpg.graph.edges_directed(to, petgraph::Direction::Incoming) {
                let from = edge.source();
                if matches!(edge.weight(), CpgEdge::ReturnFlow { .. }) {
                    if let (Some(target), Some(caller)) =
                        (cpg.node_file_fn(from), cpg.node_file_fn(to))
                    {
                        index
                            .by_caller
                            .entry(caller)
                            .or_default()
                            .insert((target.clone(), call.clone()));
                        index
                            .by_target
                            .entry(target)
                            .or_default()
                            .entry(call.clone())
                            .or_default()
                            .push((from, to));
                    }
                }
            }
        }
        if cpg.value_feeds {
            // ValueFeed edges are appended after ordinary graph assembly.
            for edge in cpg.graph.raw_edges().iter().rev() {
                if matches!(edge.weight, CpgEdge::ValueFeed(_)) {
                    index.wrapped_owners.extend(cpg.node_file_fn(edge.source()));
                } else {
                    break;
                }
            }
        }
        for target in index.by_target.keys() {
            let pools = cpg
                .go_return_sites
                .pools(target)
                .map(<[_]>::to_vec)
                .collect();
            index.pools.insert(target.clone(), pools);
        }
        index
    }
}

#[cfg(test)]
thread_local! {
    static PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::cpg) fn go_return_projections() -> usize {
    PROJECTIONS.with(|count| count.replace(0))
}

impl CodePropertyGraph {
    pub(crate) fn prepare_go_return_index(&self) {
        if !self.go_return_sites.is_empty() {
            self.go_return_index.get_or_init(|| ReturnIndex::new(self));
        }
    }

    /// Run an isolated projection only for pools that could add a certified return witness.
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
        base: &ReturnVetoes,
    ) {
        let (Some(view), Some(reached), Some(root_owner)) = (
            view,
            trace.frontier_by_root.get(&root),
            self.node_file_fn(root),
        ) else {
            return;
        };
        let index = self.go_return_index.get_or_init(|| ReturnIndex::new(self));
        let root_key = (root_owner.0.as_str(), root_owner.1.as_str(), root_owner.2);
        let mut entered: BTreeMap<&Owner, Entries<'_>> = BTreeMap::new();
        if let Some((owner, calls)) = index.by_target.get_key_value(&root_owner) {
            let starts = calls.keys().map(|call| (call, BTreeSet::from([root])));
            entered.insert(owner, starts.collect());
        }
        let mut targets = BTreeMap::new();
        for &(actual, formal) in &base.go_entries {
            let Some(owner) = self.node_owner(formal) else {
                continue;
            };
            let target = targets.entry(owner).or_insert_with(|| {
                index
                    .by_target
                    .get_key_value(&(owner.0.to_owned(), owner.1.to_owned(), owner.2))
            });
            if let Some((owner, calls)) = *target {
                let Ok(site) = self.binding_site(actual, formal) else {
                    continue;
                };
                if let Some((call, _)) = calls.get_key_value(&GoCall::from(site)) {
                    entered
                        .entry(owner)
                        .or_default()
                        .entry(call)
                        .or_default()
                        .insert(formal);
                }
            }
        }
        // A fallback can hide a depth-zero feed start in the base frontier. The singleton
        // can also change the predecessor seen by a parent-sensitive experimental proof.
        // In those cases accept potential entries from the root's owner for replay.
        let conservative = (base.fell_back_to_replay()
            && index.wrapped_owners.contains(&root_owner))
            || self.go_entry_needs_conservative_search();
        if conservative {
            for (target, call) in index.by_caller.get(&root_owner).into_iter().flatten() {
                // Empty starts mean the base did not certify an exhaustive set of entries.
                entered
                    .entry(target)
                    .or_default()
                    .entry(call)
                    .or_default()
                    .clear();
            }
        }
        if entered.is_empty() {
            return;
        }
        let owners: BTreeSet<_> = reached
            .iter()
            .filter_map(|&node| self.node_owner(node))
            .collect();
        let mut covered = BTreeSet::new();
        let mut candidate_pools = BTreeMap::new();
        for (&owner, calls) in &entered {
            if !owners.contains(&(owner.0.as_str(), owner.1.as_str(), owner.2)) {
                continue;
            }
            let candidates: BTreeSet<_> = calls
                .iter()
                .filter_map(|(&call, starts)| {
                    let mut prefix = None;
                    index.by_target[owner][call]
                        .iter()
                        .any(|&(from, to)| {
                            !excluded(from, to, Relation::ReturnFlow)
                                && self.node_owner(from) != self.node_owner(to)
                                && (owner == &root_owner
                                    || !self.go_suffix_covered(
                                        to,
                                        reached,
                                        &mut covered,
                                        mode,
                                        excluded,
                                    ))
                                && super::super::walk_proofs::return_flow_certificate(
                                    self, view, from, to,
                                )
                                .is_ok()
                                && (starts.is_empty()
                                    || prefix
                                        .get_or_insert_with(|| {
                                            self.go_local_prefix(starts, mode, excluded)
                                        })
                                        .contains(&from))
                        })
                        .then_some(self.go_return_sites.bindings[call].as_slice())
                })
                .collect();
            if !candidates.is_empty() {
                candidate_pools.insert(owner, candidates);
            }
        }
        let projections = candidate_pools
            .keys()
            .copied()
            .flat_map(|owner| index.pools[owner].iter().map(move |pool| (owner, pool)));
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
                if variant.removes_owner(root_key)
                    || !candidate_pools[owner]
                        .iter()
                        .any(|targets| variant.only_target(targets))
                {
                    continue;
                }
                #[cfg(test)]
                PROJECTIONS.with(|count| count.set(count.get() + 1));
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

    /// After a descent and a return, every publishable suffix is local. Both ordinary
    /// and wrapped neighbors give an upper bound on that suffix, including local hops the
    /// primary walk might cut at depth zero. Only the kept target gains extra return inputs,
    /// so none is available in the caller after a cross-function return.
    /// Successful checks share their closed sets among result slots and targets of this root.
    fn go_suffix_covered(
        &self,
        result: NodeIndex,
        reached: &BTreeSet<NodeIndex>,
        covered: &mut BTreeSet<NodeIndex>,
        mode: ReturnFlowMode,
        excluded: ExcludedHops<'_>,
    ) -> bool {
        let mut pending = vec![result];
        let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if covered.contains(&node) || !seen.insert(node) {
                continue;
            }
            if !reached.contains(&node) {
                return false;
            }
            pending.extend(self.go_local_neighbors(node, mode, excluded, false));
        }
        covered.append(&mut seen);
        true
    }

    /// Between entry and the certified return there is no other crossing. Prove whether
    /// the operand belongs to this local upper bound before replaying the full root.
    fn go_local_prefix(
        &self,
        starts: &BTreeSet<NodeIndex>,
        mode: ReturnFlowMode,
        excluded: ExcludedHops<'_>,
    ) -> BTreeSet<NodeIndex> {
        let mut pending: Vec<_> = starts.iter().copied().collect();
        let mut reached = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if reached.insert(node) {
                pending.extend(self.go_local_neighbors(node, mode, excluded, true));
            }
        }
        reached
    }

    fn go_local_neighbors<'a>(
        &'a self,
        node: NodeIndex,
        mode: ReturnFlowMode,
        excluded: ExcludedHops<'a>,
        extra_inputs: bool,
    ) -> impl Iterator<Item = NodeIndex> + 'a {
        let owner = self.node_owner(node);
        self.wrapped_neighbors(node, mode, false)
            .into_iter()
            .filter_map(move |(to, relation, label, shortcut)| {
                (!shortcut
                    && relation != Relation::ReturnFlow
                    && self.node_owner(to) == owner
                    && (extra_inputs
                        || relation != Relation::ReturnInput
                        || !self.go_return_sites.extra_inputs.contains(&to.index()))
                    && !excluded(node, to, relation)
                    && self.crossing_kind(node, to, relation, label).is_none())
                .then_some(to)
            })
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
