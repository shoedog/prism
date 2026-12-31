//! Publish complete Go return witnesses from an isolated projection.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::{GoCall, GoVariant, Owner};
use crate::call_graph::FunctionId;
use crate::cpg::trace::{walk_root, ReturnFlowMode, SameLineOrderView, Trace};
use crate::cpg::trace_descent::DescentGates;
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
    callers: BTreeSet<Owner>,
    pools: BTreeMap<Owner, BTreeSet<Vec<FunctionId>>>,
    dispatch: BTreeMap<Owner, Vec<GoCall>>,
    wrapped_owners: BTreeSet<Owner>,
}

impl ReturnIndex {
    fn new(cpg: &CodePropertyGraph) -> Self {
        let mut index = Self::default();
        for (&node, call) in &cpg.go_return_sites.results {
            let to = NodeIndex::new(node);
            for edge in cpg.graph.edges_directed(to, petgraph::Direction::Incoming) {
                let from = edge.source();
                if matches!(edge.weight(), CpgEdge::ReturnFlow { .. })
                    && cpg.is_additive_go_return(from, to)
                {
                    if let (Some(target), Some(caller)) =
                        (cpg.node_file_fn(from), cpg.node_file_fn(to))
                    {
                        index.callers.insert(caller);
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
        if cpg.value_feeds && !index.by_target.is_empty() {
            for edge in cpg.graph.raw_edges() {
                if matches!(edge.weight, CpgEdge::ValueFeed(_)) {
                    index.wrapped_owners.extend(cpg.node_file_fn(edge.source()));
                }
            }
        }
        for (call, targets) in &cpg.go_return_sites.bindings {
            for target in targets {
                let owner = (target.file.clone(), target.name.clone(), target.start_line);
                if index.by_target.contains_key(&owner) {
                    index.dispatch.entry(owner).or_default().push(call.clone());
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
        descent_cache: &mut DescentGates,
        proofs: &mut ProofCache,
        final_stage: bool,
    ) {
        let (Some(view), Some(reached), Some(root_owner)) = (
            view,
            trace.frontier_by_root.get(&root),
            self.node_file_fn(root),
        ) else {
            return;
        };
        let index = self.go_return_index.get_or_init(|| ReturnIndex::new(self));
        let root_start = BTreeSet::from([root]);
        let mut entered: BTreeMap<&Owner, Entries<'_>> = BTreeMap::new();
        let mut prefixes = BTreeMap::new();
        if let Some((owner, calls)) = index.by_target.get_key_value(&root_owner) {
            let starts = calls.keys().map(|call| (call, root_start.clone()));
            entered.insert(owner, starts.collect());
        }
        // A fallback can hide a depth-zero feed start in the base frontier. Experimental
        // parent-sensitive proofs can also choose a different arrival in the projection.
        // In either case enumerate potential entries from the root's local upper bound.
        let conservative = index.callers.contains(&root_owner)
            && ((base.fell_back_to_replay() && index.wrapped_owners.contains(&root_owner))
                || self.go_entry_needs_conservative_search());
        let mut possible = BTreeSet::new();
        if conservative {
            let local = prefixes
                .entry(&root_start)
                .or_insert_with(|| self.go_local_prefix(&root_start, mode, excluded, final_stage));
            for &actual in local.iter() {
                for (formal, relation, label, shortcut) in
                    self.wrapped_neighbors(actual, mode, false)
                {
                    if !shortcut
                        && relation != Relation::ReturnFlow
                        && !excluded(actual, formal, relation)
                        && self.crossing_kind(actual, formal, relation, label)
                            == Some(crate::cpg::BoundaryKind::CrossFunction)
                    {
                        possible.insert((actual, formal));
                    }
                }
            }
        }
        let cache = proofs
            .go_projection
            .get_or_insert_with(Default::default)
            .clone();
        let mut targets = BTreeMap::new();
        for &(actual, formal) in base.go_entries.iter().chain(&possible) {
            let Some(owner) = self.node_owner(formal) else {
                continue;
            };
            let target = targets.entry(owner).or_insert_with(|| {
                index
                    .by_target
                    .get_key_value(&(owner.0.to_owned(), owner.1.to_owned(), owner.2))
            });
            if let Some((owner, calls)) = *target {
                cache.with_binding(self, actual, formal, |call| {
                    if let Some((call, _)) = call.and_then(|call| calls.get_key_value(call)) {
                        entered
                            .entry(owner)
                            .or_default()
                            .entry(call)
                            .or_default()
                            .insert(formal);
                    }
                });
            }
        }
        if entered.is_empty() {
            return;
        }
        let mut covered = [BTreeSet::new(), BTreeSet::new()];
        let mut candidate_pools = BTreeMap::new();
        let cfg = std::rc::Rc::new(std::cell::RefCell::new(BTreeMap::new()));
        for (&owner, calls) in &entered {
            let candidates: BTreeSet<_> = calls
                .iter()
                .filter_map(|(&call, starts)| {
                    index.by_target[owner][call]
                        .iter()
                        .any(|&(from, to)| {
                            !excluded(from, to, Relation::ReturnFlow)
                                && self.node_owner(from) != self.node_owner(to)
                                && prefixes
                                    .entry(starts)
                                    .or_insert_with(|| {
                                        self.go_local_prefix(starts, mode, excluded, final_stage)
                                    })
                                    .contains(&from)
                                && !self.go_suffix_covered(
                                    to,
                                    reached,
                                    &mut covered[usize::from(owner == &root_owner)],
                                    mode,
                                    excluded,
                                    owner == &root_owner,
                                    final_stage,
                                )
                                && proofs.go_return_certificate(self, view, from, to).is_ok()
                        })
                        .then_some(call)
                })
                .collect();
            if !candidates.is_empty() {
                candidate_pools.insert(owner, candidates);
            }
        }
        for (owner, candidates) in candidate_pools {
            let mut pools: Vec<_> = index.pools[owner].iter().collect();
            pools.sort_by_key(|pool| std::cmp::Reverse(pool.len()));
            let mut walked = BTreeSet::new();
            let multi = pools
                .into_iter()
                .filter(|pool| pool.len() > 1)
                .flat_map(|pool| {
                    pool.iter()
                        .filter(move |kept| super::matches_owner(kept, owner))
                        .map(move |kept| (pool.as_slice(), kept, None))
                });
            // A sole forwarded body has no competitor to remove. Its existing
            // return certificate opens the projection for this physical call.
            let single = candidates.iter().filter_map(|&call| {
                let pool = self.go_return_sites.bindings[call].as_slice();
                let [kept] = pool else { return None };
                super::matches_owner(kept, owner).then_some((pool, kept, Some(call)))
            });
            for (pool, kept, singleton_site) in multi.chain(single) {
                let variant = GoVariant {
                    kept: kept.clone(),
                    removed: pool
                        .iter()
                        .filter(|target| *target != kept)
                        .cloned()
                        .collect(),
                    singleton_site: singleton_site.cloned(),
                    cache: cache.clone(),
                    cfg: cfg.clone(),
                };
                if !candidates
                    .iter()
                    .any(|&call| variant.restricts(call, &self.go_return_sites.bindings[call]))
                {
                    continue;
                }
                // A larger removed set can suppress a shortcut at another call. Two
                // projections are interchangeable only when they restrict the same sites.
                let restricted: Vec<_> = index.dispatch[owner]
                    .iter()
                    .filter(|call| variant.restricts(call, &self.go_return_sites.bindings[*call]))
                    .collect();
                if !walked.insert((kept, restricted)) {
                    continue;
                }
                #[cfg(test)]
                PROJECTIONS.with(|count| count.set(count.get() + 1));
                let mut stage = Trace::default();
                let mut vetoes = ReturnVetoes::default();
                vetoes.go_variant = Some(std::rc::Rc::new(variant));
                vetoes.pools = base.pools;
                walk_root!(
                    self, true, &mut vetoes;
                    &mut stage, root, file, line, cfg_scope, has_cfg, order,
                    (Some(view), proofs), descent_cache,
                    excluded, mode, policy, None,
                );
                if final_stage {
                    self.add_feed_reach(
                        crate::cpg::trace_feeds::FeedKind::Final,
                        &mut stage,
                        root,
                        file,
                        line,
                        cfg_scope,
                        has_cfg,
                        order,
                        (Some(view), proofs),
                        descent_cache,
                        excluded,
                        mode,
                        policy,
                        None,
                        &mut vetoes,
                    );
                }
                let mut prefixes = BTreeMap::new();
                for &node in stage.frontier_by_root.get(&root).into_iter().flatten() {
                    if trace.frontier_by_root[&root].contains(&node)
                        || (final_stage && !stage.added.constructor(root, node))
                    {
                        continue;
                    }
                    let mut path = stage.witness_hops(root, node);
                    if !path.last().is_some_and(|hop| hop.0 == root) {
                        continue;
                    }
                    path.reverse();
                    let note = self.go_return_note(root, &path, view, proofs);
                    if let Some((hop, note)) = note {
                        trace.go_return_hops.insert(hop, note);
                        trace
                            .added
                            .keep_path((root, node), &path, hop, &mut prefixes);
                        if final_stage {
                            trace.added.mark_final(root, node);
                        }
                        trace.frontier_by_root.get_mut(&root).unwrap().insert(node);
                    }
                }
            }
        }
    }

    /// Bound the suffix after the added return. A return from the root's own method
    /// leaves room for one further descent, and the note requires that call to be concrete.
    /// After an entered method returns, the remaining suffix is entirely local.
    #[allow(clippy::too_many_arguments)]
    fn go_suffix_covered(
        &self,
        result: NodeIndex,
        reached: &BTreeSet<NodeIndex>,
        covered: &mut BTreeSet<(NodeIndex, bool)>,
        mode: ReturnFlowMode,
        excluded: ExcludedHops<'_>,
        can_descend: bool,
        final_stage: bool,
    ) -> bool {
        let allow_extra_inputs = can_descend;
        let mut pending = vec![(result, can_descend)];
        let mut seen = BTreeSet::new();
        while let Some((node, can_descend)) = pending.pop() {
            if covered.contains(&(node, can_descend)) || !seen.insert((node, can_descend)) {
                continue;
            }
            if !reached.contains(&node) {
                return false;
            }
            pending.extend(
                self.go_local_neighbors(node, mode, excluded, allow_extra_inputs, final_stage)
                    .map(|to| (to, can_descend)),
            );
            if can_descend {
                pending.extend(
                    self.wrapped_neighbors(node, mode, false)
                        .into_iter()
                        .filter_map(|(to, relation, label, shortcut)| {
                            (!shortcut
                                && relation != Relation::ReturnFlow
                                && !excluded(node, to, relation)
                                && self.crossing_kind(node, to, relation, label)
                                    == Some(crate::cpg::BoundaryKind::CrossFunction)
                                && self.go_allows_descent_after_return(node, to))
                            .then_some((to, false))
                        }),
                );
            }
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
        final_stage: bool,
    ) -> BTreeSet<NodeIndex> {
        let mut pending: Vec<_> = starts.iter().copied().collect();
        let mut reached = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if reached.insert(node) {
                pending.extend(self.go_local_neighbors(node, mode, excluded, true, final_stage));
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
        final_stage: bool,
    ) -> impl Iterator<Item = NodeIndex> + 'a {
        let owner = self.node_owner(node);
        let hops = if final_stage {
            self.feed_neighbors(crate::cpg::trace_feeds::FeedKind::Final, node, mode, false)
        } else {
            self.wrapped_neighbors(node, mode, false)
        };
        hops.into_iter()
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
        proofs: &mut ProofCache,
    ) -> Option<((NodeIndex, NodeIndex), String)> {
        let mut crossing = None;
        let mut note = None;
        for &(from, to, relation) in path {
            match relation {
                // After the added return there is only one crossing left. The value
                // cannot have entered another call and still have budget to return.
                Relation::ReturnFlow if note.is_some() => return None,
                Relation::ReturnFlow if self.is_additive_go_return(from, to) => {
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
                    let (_, text) = proofs.go_return_certificate(self, view, from, to).ok()?;
                    note = Some(((from, to), text.as_ref()?.clone()));
                }
                Relation::CallDescent
                    if note.is_some() && !self.go_allows_descent_after_return(from, to) =>
                {
                    return None
                }
                _ => {}
            }
            if matches!(relation, Relation::CallDescent | Relation::ReturnFlow) {
                crossing = Some((from, to, relation));
            }
        }
        note
    }

    fn go_allows_descent_after_return(&self, from: NodeIndex, to: NodeIndex) -> bool {
        if !self.node(from).file().ends_with(".go") {
            return true;
        }
        self.binding_site(from, to).is_ok_and(|site| {
            let outcome = self.call_graph.resolve_call_site_binding(site);
            crate::cpg::build::singleton_exact(&outcome).is_some_and(|target| {
                target.kind != crate::resolution::ResolutionKind::InterfaceDispatch
            })
        })
    }
}
