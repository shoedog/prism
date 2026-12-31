//! A3: single inline-CFG-filtered predecessor BFS over the production petgraph.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::finding_confidence::{EvidenceHop, EvidencePath};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::flow_evidence::{EvidenceKeeper, TraceSteps};
use super::trace_cuts::{BoundaryEdge, CrossingLedger, TraceCut};
use super::trace_descent::DescentGates;
use super::trace_frames::FramedState;
use super::trace_vetoes::{ReplayState, ReturnVetoes};
use super::trace_walk::{ExcludedHops, NodeState};
use super::walk_proofs::ProofCache;
use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowEvidence, TaintCrossingPolicy, VarAccess};

pub const MAX_TAINT_DESCENT_DEPTH: usize = 2;

/// Runs the walk loop of the framed or the node-keyed state (`$framed`, chosen once per walk). A
/// framed root whose projection dropped a node published nothing and is walked node-keyed, with
/// the return vetoes its framed pass left (one set per root and walk). If that pass had pushed a
/// frame for one of several certain targets, the framed walk first runs again without such frames
/// ([`super::trace_vetoes::Pools`]), and its own result decides. A replay with a vetoed hop
/// lets a later arrival with fewer crossings, or a late depth-zero one, expand a node again
/// ([`ReplayState`]). Then the second stage adds what the wrapped assignments feed across lines
/// (`trace_feeds`).
macro_rules! walk_root {
    ($cpg:expr, $framed:expr, $vetoes:expr; $($arg:expr),+ $(,)?) => {
        let vetoes = $vetoes;
        let mut fallback =
            $framed && $cpg.taint_trace_from_root::<FramedState>($($arg),+, vetoes);
        if vetoes.again_without_pools() {
            fallback = $cpg.taint_trace_from_root::<FramedState>($($arg),+, vetoes);
        }
        if fallback && vetoes.any() {
            $cpg.taint_trace_from_root::<ReplayState>($($arg),+, vetoes);
        } else if !$framed || fallback {
            $cpg.taint_trace_from_root::<NodeState>($($arg),+, vetoes);
        }
        $cpg.add_feed_reach($crate::cpg::trace_feeds::FeedKind::Wrapped, $($arg),+, vetoes);
    };
}

pub(super) use walk_root;

macro_rules! walk_and_add_go_returns {
    ($cpg:expr, $framed:expr, $add:expr, $trace:expr, $root:expr, $file:expr, $line:expr,
     $scope:expr, $cfg:expr, $order:expr, ($view:expr, $proof:expr), $descent:expr,
     $excluded:expr, $mode:expr, $policy:expr, $ledger:expr $(,)?) => {
        let mut vetoes = ReturnVetoes::default();
        vetoes.track_go_entries = $add && $framed && $view.is_some()
            && !$cpg.go_return_sites.is_empty();
        walk_root!(
            $cpg, $framed, &mut vetoes;
            $trace, $root, $file, $line, $scope, $cfg, $order,
            ($view, $proof), $descent, $excluded, $mode, $policy, $ledger,
        );
        if vetoes.track_go_entries {
            $cpg.add_go_returns(
                $trace, $root, $file, $line, $scope, $cfg, $order, $view, $excluded, $mode, $policy,
                &vetoes, $descent, $proof, false,
            );
        }
        // Go direct results are an earlier route for an element store. Preserve the
        // existing ordering of Python constructor continuation and direct results.
        let go = !$cpg.element_store_edges.is_empty()
            && crate::languages::Language::from_path($file) == Some(crate::languages::Language::Go);
        let direct = $framed && $mode == ReturnFlowMode::On;
        use super::trace_feeds::FeedKind;
        for kind in if go {
            [FeedKind::DirectResult, FeedKind::Final]
        } else {
            [FeedKind::Final, FeedKind::DirectResult]
        } {
            if kind != FeedKind::DirectResult || direct {
                $cpg.add_feed_reach(
                    kind, $trace, $root, $file, $line, $scope, $cfg, $order, ($view, $proof),
                    $descent, $excluded, $mode, $policy, $ledger, &mut vetoes,
                );
            }
        }
        if go && vetoes.track_go_entries && $trace.added.has_final($root) {
            $cpg.add_go_returns(
                $trace, $root, $file, $line, $scope, $cfg, $order, $view, $excluded, $mode, $policy,
                &vetoes, $descent, $proof, true,
            );
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnFlowMode {
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Relation {
    DataFlow,
    /// Cross-variable same-line assignment propagation: `x = y` — the use of `y` flows to the def of
    /// `x`. Plan B's strong-update/kill logic kills these on reassignment.
    AssignmentPropagation,
    /// A variable's own recovered def→use chain — re-supplying edges `data_flow.rs` drops: a simple
    /// path's *same-line* reference (`y = u; sink(y)`), and a field path's loop-carried / earlier
    /// reference (`o.data` used on a line ≤ its def). Distinct from `AssignmentPropagation` because
    /// strong-update never kills a variable's own def-use chain — kept a separate serialized `kind`
    /// before any Plan B consumer freezes the wire shape. (Not "same-line"-only since round 9 widened
    /// it to the cross-line field-path recovery.)
    RecoveredDefUse,
    /// Cross-function descent hop that is both an arg->param edge and proven Exact
    /// across one recovery gate. Stage A keeps it as a taint parent edge for witness
    /// and leaves a future stage to expose this depth in evidence.
    CallDescent,
    /// A semantic Use inside a non-simple return expression flows to its
    /// non-seedable ReturnValue endpoint.
    ReturnInput,
    /// A callee return endpoint ascends to the exact caller LHS.
    ReturnFlow,
    /// A React state setter's argument is the state in a later render (`cpg::react_state`).
    /// Only `taint-reaches` adds it, after its walks.
    StateUpdate,
}

/// Kind of crossing refused by the walker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoundaryKind {
    CrossFunction,
    SelfFunctionParam,
    SelfFunctionReturn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderingDecision {
    Admit,
    AdmitWithWarning { warning: OrderingWarning },
}

#[derive(Debug, Clone, Copy, serde::Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrderingUnavailableReason {
    DuplicateOccurrences,
    AstUnavailable,
    OccurrenceMismatch,
    UnsupportedSyntax,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrderingWarning {
    pub file: String,
    pub line: usize,
    pub path: String,
    pub reason: OrderingUnavailableReason,
}

pub trait SameLineOrderView {
    fn ledger_file(&self, _file: &str) -> Option<&crate::ast::ParsedFile> {
        None
    }

    fn admit_same_line_recovered_def_use(
        &self,
        def: NodeIndex,
        use_: NodeIndex,
    ) -> OrderingDecision;
}

#[derive(Clone, Default)]
pub struct Trace {
    /// Reached nodes per seeded root. The frontier is the union of these — see [`Trace::in_frontier`]
    /// / [`Trace::frontier`]. Keeping only the per-root maps avoids a frontier/per-root desync (which
    /// would re-introduce the "Reached with no witness" dead-end bug A3 exists to prevent).
    pub frontier_by_root: BTreeMap<NodeIndex, BTreeSet<NodeIndex>>,
    pub parents_by_root: BTreeMap<(NodeIndex, NodeIndex), (NodeIndex, Relation)>,
    /// Concrete DataFlow hop payloads for parent entries whose relation is
    /// `DataFlow`; other relations remain explicit conservative bridges.
    pub data_flow_hops: BTreeMap<(NodeIndex, NodeIndex), EvidenceHop>,
    /// Target-specific Go interface return notes, keyed by the graph hop.
    pub go_return_hops: BTreeMap<(NodeIndex, NodeIndex), String>,
    /// Distinct refused-hop records per root. Parallel hops may retain different reasons
    /// or diagnostics. Warning emission deduplicates separately.
    pub boundary: BTreeSet<BoundaryEdge>,
    pub cuts: BTreeSet<TraceCut>,
    pub degraded: bool,
    pub warnings: Vec<String>,
    pub ordering_warnings: Vec<OrderingWarning>,
    /// What the additive stages reached, with their routes. They extend the frontier and
    /// hop evidence without replacing earlier parents or refusals.
    pub added: super::trace_feeds::AddedReach,
}

impl std::fmt::Debug for Trace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("Trace");
        debug
            .field("frontier_by_root", &self.frontier_by_root)
            .field("parents_by_root", &self.parents_by_root)
            .field("data_flow_hops", &self.data_flow_hops)
            .field("boundary", &self.boundary)
            .field("cuts", &self.cuts)
            .field("degraded", &self.degraded)
            .field("warnings", &self.warnings)
            .field("ordering_warnings", &self.ordering_warnings)
            .field("added", &self.added);
        // Keep legacy traces byte-identical when the Go return rule contributed no evidence.
        if !self.go_return_hops.is_empty() {
            debug.field("go_return_hops", &self.go_return_hops);
        }
        debug.finish()
    }
}

impl Trace {
    /// Is `node` reached from any seed? (the frontier is the union of `frontier_by_root`).
    pub fn in_frontier(&self, node: NodeIndex) -> bool {
        self.frontier_by_root.values().any(|f| f.contains(&node))
    }

    /// The full frontier (union over roots). Allocates; prefer [`Trace::in_frontier`] for membership.
    pub fn frontier(&self) -> BTreeSet<NodeIndex> {
        self.frontier_by_root.values().flatten().copied().collect()
    }
}

impl CodePropertyGraph {
    pub(super) fn attach_data_flow_hops(&self, trace: &mut Trace) {
        let parents = trace.parents_by_root.iter();
        let pairs: BTreeSet<_> = parents
            .map(|(&(_, child), &(parent, relation))| (parent, child, relation))
            .chain(trace.added.hops())
            .filter(|&(_, _, relation)| relation == Relation::DataFlow)
            .map(|(parent, child, _)| (parent, child))
            .collect();
        for (parent, child) in pairs {
            let confidence = self
                .graph
                .edges(parent)
                .filter(|edge| edge.target() == child)
                .filter_map(|edge| match edge.weight() {
                    CpgEdge::DataFlow(confidence) => Some(*confidence),
                    _ => None,
                })
                .reduce(crate::cpg::FlowConfidence::worst);
            let Some(confidence) = confidence else {
                continue;
            };
            let (Some(from), Some(to)) =
                (self.to_var_location(parent), self.to_var_location(child))
            else {
                continue;
            };
            trace.data_flow_hops.insert(
                (parent, child),
                EvidenceHop::DataFlow {
                    from,
                    to,
                    confidence,
                },
            );
        }
    }

    /// Total, deterministic same-line ordering key (S2 §3): byte range, then access (Def<Use),
    /// then build-order NodeIndex. Non-Variable nodes sort last.
    pub(super) fn node_sort_key(&self, idx: NodeIndex) -> (usize, usize, u8, usize) {
        match &self.graph[idx] {
            CpgNode::Variable {
                start_byte,
                end_byte,
                access,
                ..
            } => (
                *start_byte,
                *end_byte,
                match access {
                    VarAccess::Def => 0,
                    VarAccess::Use => 1,
                },
                idx.index(),
            ),
            _ => (usize::MAX, usize::MAX, 2, idx.index()),
        }
    }

    /// Single inline-CFG-filtered predecessor BFS. Every frontier member is CFG-reachable from
    /// the seed, so the parent walk-back never dead-ends. Determinism: neighbors sorted by
    /// NodeIndex; first enqueue per root wins the parent slot; DataFlow beats same-line.
    pub fn taint_trace(&self, sources: &[(String, usize)]) -> Trace {
        self.taint_trace_with_mode(sources, ReturnFlowMode::Off)
    }

    pub fn taint_trace_with_mode(
        &self,
        sources: &[(String, usize)],
        return_flow_mode: ReturnFlowMode,
    ) -> Trace {
        self.taint_trace_with_mode_policy(sources, return_flow_mode, None)
    }

    /// [`Self::taint_trace_with_mode`] under an optional crossing policy (#602 S3b-C): the same
    /// walker, which refuses a context-entering call descent the policy does not admit.
    pub(crate) fn taint_trace_with_mode_policy(
        &self,
        sources: &[(String, usize)],
        return_flow_mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> Trace {
        self.taint_trace_lines(sources, return_flow_mode, policy, None)
    }

    pub(super) fn taint_trace_lines(
        &self,
        sources: &[(String, usize)],
        return_flow_mode: ReturnFlowMode,
        policy: Option<&TaintCrossingPolicy<'_>>,
        site_view: Option<&dyn SameLineOrderView>,
    ) -> Trace {
        super::trace_proofs::check_walk_proofs();
        let framed = Self::walk_proof_frames(return_flow_mode);
        let has_cfg = self.has_cfg_edges();
        let ledger = CrossingLedger::start("primary", site_view, false);
        let mut trace = Trace::default();
        let mut descent_gate_cache = DescentGates::default();
        let mut proof_cache = ProofCache::default();

        // Dedup `(file,line)` seeds: a repeated seed would re-run an identical BFS and (for a degraded
        // line) push a duplicate warning. `BTreeSet` also keeps iteration deterministic.
        let seeds: BTreeSet<(&str, usize)> =
            sources.iter().map(|(f, l)| (f.as_str(), *l)).collect();
        for (file, line) in seeds {
            let roots: Vec<NodeIndex> = self
                .nodes_at(file, line)
                .into_iter()
                .filter(|&n| matches!(self.graph[n], CpgNode::Variable { .. }))
                .collect();
            if roots.is_empty() {
                // Surface unresolved seeds instead of dropping them silently — otherwise a call-only
                // or blank seed line is indistinguishable from "resolved and reached nothing." (A
                // structured per-seed `SeedUnresolved` is a tracked Plan B follow-up.)
                trace
                    .warnings
                    .push(format!("Seed {file}:{line} resolved to no variable nodes"));
                continue;
            }
            // Compute the CFG scope once per seed `(file,line)` rather than once per variable node on
            // it (so a degraded line warns once, not once per variable).
            //
            // A minified line can host roots from *multiple* functions. The per-line CFG scope is
            // built from the line's Statement nodes, which carry no function field, so it cannot be
            // split per function: a root whose function has no statement on the line would inherit
            // another function's scope and be CFG-pruned into a false `NotReached` (an unsafe
            // within-`Reached`-contract miss). When the roots span more than one function, degrade the
            // whole line to pure taint — the safe over-approximation — instead of mis-attributing a
            // scope. (Node/location-precise seeding, a tracked Plan B follow-up, removes the ambiguity
            // and restores per-function precision.)
            let multi_function = roots
                .iter()
                .filter_map(|&n| match &self.graph[n] {
                    CpgNode::Variable {
                        function,
                        function_start_line,
                        ..
                    } => Some((function.as_str(), *function_start_line)),
                    _ => None,
                })
                .collect::<BTreeSet<(&str, usize)>>()
                .len()
                > 1;
            // A seed line that is a function's signature line is also unsafe to CFG-scope: its only
            // statement (if any) may belong to an *enclosing* function (a named nested function:
            // `function outer(){ return function inner(p){` — `inner`'s param seed would inherit
            // `outer`'s scope and prune `inner`'s body). Statement nodes carry no function field, so
            // degrade these to pure taint too (the param-seed fallback already covers the no-statement
            // sub-case; this makes the nested case robust rather than incidental).
            let cfg_scope = if has_cfg && (multi_function || self.function_starts_at(file, line)) {
                trace.degraded = true;
                trace.warnings.push(format!(
                    "Seed line {file}:{line} is a function signature / hosts multiple functions; using pure-taint fallback"
                ));
                None
            } else {
                self.cfg_scope_for_seed(file, line, has_cfg, &mut trace)
            };
            let no_exclusions: ExcludedHops = &|_, _, _| false;
            for root in roots {
                walk_and_add_go_returns!(
                    self,
                    framed,
                    true,
                    &mut trace,
                    root,
                    file,
                    line,
                    cfg_scope.as_ref(),
                    has_cfg,
                    None,
                    (site_view, &mut proof_cache),
                    &mut descent_gate_cache,
                    no_exclusions,
                    return_flow_mode,
                    policy,
                    ledger,
                );
            }
        }
        self.attach_data_flow_hops(&mut trace);
        trace
    }

    /// Node-precise sibling of [`Self::taint_trace`]. It traverses only the supplied roots, while
    /// still computing the line-level CFG degradation guards over all variable nodes on each root's
    /// line so a single-node seed cannot bypass known minified/shared-line ambiguity.
    pub fn taint_trace_nodes(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
    ) -> Trace {
        self.taint_trace_nodes_with_mode(roots, order, ReturnFlowMode::Off)
    }

    pub fn taint_trace_nodes_with_mode(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
        return_flow_mode: ReturnFlowMode,
    ) -> Trace {
        self.taint_trace_nodes_impl(
            roots,
            order,
            &|_, _, _| false,
            return_flow_mode,
            "primary",
            true,
        )
    }

    /// P14 fix-wave BLOCKER fix: like [`Self::taint_trace_nodes`], but every hop `(from, to)` in
    /// `excluded_hops` is skipped outright, as if the edge did not exist — it is not merely refused
    /// as a boundary, it is never even considered (no `BoundaryEdge` is recorded for it either).
    /// `reasoning::taint_reaches::witness_mode` uses the per-hop form
    /// (`taint_trace_nodes_excluding_where`) to test whether a sink stays reachable from a single
    /// source root after cutting every proven sanitizer-transition hop, i.e. whether a `Sanitized`
    /// downgrade is bypass-proven (see `reasoning::sanitizer_walk::SanitizerHops`). Shares the SAME core
    /// (`taint_trace_from_root`) as [`Self::taint_trace`]/[`Self::taint_trace_nodes`] — doctrine-6,
    /// exactly one walk implementation.
    pub fn taint_trace_nodes_excluding(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
        excluded_hops: &BTreeSet<(NodeIndex, NodeIndex)>,
    ) -> Trace {
        self.taint_trace_nodes_excluding_with_mode(roots, order, excluded_hops, ReturnFlowMode::Off)
    }

    pub fn taint_trace_nodes_excluding_with_mode(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
        excluded_hops: &BTreeSet<(NodeIndex, NodeIndex)>,
        return_flow_mode: ReturnFlowMode,
    ) -> Trace {
        let excluded = |from, to, _| excluded_hops.contains(&(from, to));
        self.taint_trace_nodes_excluding_where(roots, order, &excluded, return_flow_mode)
    }

    /// The same with the exclusion decided per candidate hop `(from, to, relation)`, whether or not
    /// some published entry is that hop.
    pub(crate) fn taint_trace_nodes_excluding_where(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
        excluded: ExcludedHops<'_>,
        return_flow_mode: ReturnFlowMode,
    ) -> Trace {
        self.taint_trace_nodes_impl(roots, order, excluded, return_flow_mode, "bypass", true)
    }

    pub(super) fn taint_trace_nodes_impl(
        &self,
        roots: &[NodeIndex],
        order: Option<&dyn SameLineOrderView>,
        excluded_hops: ExcludedHops<'_>,
        return_flow_mode: ReturnFlowMode,
        walk: &'static str,
        add_go_returns: bool,
    ) -> Trace {
        super::trace_proofs::check_walk_proofs();
        let framed = Self::walk_proof_frames(return_flow_mode);
        let has_cfg = self.has_cfg_edges();
        let ledger = CrossingLedger::start(walk, order, true);
        let mut trace = Trace::default();
        let mut descent_gate_cache = DescentGates::default();
        let mut proof_cache = ProofCache::default();

        let mut by_line: BTreeMap<(String, usize), BTreeSet<NodeIndex>> = BTreeMap::new();
        for &root in roots {
            let CpgNode::Variable { file, line, .. } = &self.graph[root] else {
                continue;
            };
            by_line
                .entry((file.clone(), *line))
                .or_default()
                .insert(root);
        }

        for ((file, line), selected_roots) in by_line {
            let line_roots: Vec<NodeIndex> = self
                .nodes_at(&file, line)
                .into_iter()
                .filter(|&n| matches!(self.graph[n], CpgNode::Variable { .. }))
                .collect();
            if line_roots.is_empty() {
                trace
                    .warnings
                    .push(format!("Seed {file}:{line} resolved to no variable nodes"));
                continue;
            }

            let multi_function = line_roots
                .iter()
                .filter_map(|&n| match &self.graph[n] {
                    CpgNode::Variable {
                        function,
                        function_start_line,
                        ..
                    } => Some((function.as_str(), *function_start_line)),
                    _ => None,
                })
                .collect::<BTreeSet<(&str, usize)>>()
                .len()
                > 1;
            let cfg_scope = if has_cfg && (multi_function || self.function_starts_at(&file, line)) {
                trace.degraded = true;
                trace.warnings.push(format!(
                    "Seed line {file}:{line} is a function signature / hosts multiple functions; using pure-taint fallback"
                ));
                None
            } else {
                self.cfg_scope_for_seed(&file, line, has_cfg, &mut trace)
            };

            for root in selected_roots {
                walk_and_add_go_returns!(
                    self,
                    framed,
                    add_go_returns,
                    &mut trace,
                    root,
                    &file,
                    line,
                    cfg_scope.as_ref(),
                    has_cfg,
                    order,
                    (order, &mut proof_cache),
                    &mut descent_gate_cache,
                    excluded_hops,
                    return_flow_mode,
                    None,
                    ledger,
                );
            }
        }
        self.attach_data_flow_hops(&mut trace);
        trace
    }

    pub(super) fn ordering_admits(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        rel: Relation,
        order: Option<&dyn SameLineOrderView>,
        trace: &mut Trace,
    ) -> bool {
        let mut warnings = Vec::new();
        let admitted = self.ordering_admits_collect(from, to, rel, order, &mut warnings);
        trace.ordering_warnings.extend(warnings);
        admitted
    }

    pub(super) fn ordering_admits_collect(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        rel: Relation,
        order: Option<&dyn SameLineOrderView>,
        warnings: &mut Vec<OrderingWarning>,
    ) -> bool {
        if rel != Relation::RecoveredDefUse || !self.same_line_variables(from, to) {
            return true;
        }
        let Some(order) = order else {
            return true;
        };
        match order.admit_same_line_recovered_def_use(from, to) {
            OrderingDecision::Admit => true,
            OrderingDecision::AdmitWithWarning { warning } => {
                warnings.push(warning);
                true
            }
        }
    }

    fn same_line_variables(&self, a: NodeIndex, b: NodeIndex) -> bool {
        matches!(
            (&self.graph[a], &self.graph[b]),
            (
                CpgNode::Variable {
                    file: af,
                    line: al,
                    ..
                },
                CpgNode::Variable {
                    file: bf,
                    line: bl,
                    ..
                }
            ) if af == bf && al == bl
        )
    }

    pub(crate) fn node_file_fn(&self, idx: NodeIndex) -> Option<(String, String, usize)> {
        let (file, function, line) = self.node_owner(idx)?;
        Some((file.to_owned(), function.to_owned(), line))
    }

    pub(super) fn node_owner(&self, idx: NodeIndex) -> Option<(&str, &str, usize)> {
        match &self.graph[idx] {
            CpgNode::Variable {
                file,
                function,
                function_start_line,
                ..
            } => Some((file, function, *function_start_line)),
            CpgNode::ReturnValue {
                file,
                function,
                function_start_line,
                ..
            } => Some((file, function, *function_start_line)),
            _ => None,
        }
    }

    /// Does a function's signature start at `(file, line)`? Function nodes are indexed at their
    /// `start_line`, so this is where parameters are bound and where a callee's CFG entry is murky.
    ///
    /// Anonymous callable nodes (`<anon@L:C>`) do not count, so they add no new "signature line"
    /// cases once S2 mints them. It does not stop a callback line degrading to pure taint
    /// through other routes: on main a line can already degrade via `multi_function` when PR-B
    /// gives the callback its own data-flow owner on that line. [`Self::function_starts_at_including_anonymous`] is
    /// the anonymous-aware variant.
    pub(super) fn function_starts_at(&self, file: &str, line: usize) -> bool {
        self.function_starts_at_filtered(file, line, false)
    }

    /// Like [`Self::function_starts_at`], but an anonymous callable starting at `line` counts.
    #[allow(dead_code)] // opt-in for anonymous-aware callers (lane A2 S2+)
    pub(super) fn function_starts_at_including_anonymous(&self, file: &str, line: usize) -> bool {
        self.function_starts_at_filtered(file, line, true)
    }

    fn function_starts_at_filtered(
        &self,
        file: &str,
        line: usize,
        include_anonymous: bool,
    ) -> bool {
        self.nodes_at(file, line).iter().any(|&n| {
            matches!(
                &self.graph[n],
                CpgNode::Function { name, start_line, .. }
                    if *start_line == line
                        && (include_anonymous
                            || !crate::anon_owner::is_anonymous_owner_name(name))
            )
        })
    }

    /// Tier-1 opt-in adapter: preserve the existing FlowPath fan shape while
    /// sourcing reachability from the same mode-aware trace walker as Tier-2.
    /// Follows singleton returns. The additional Go interface returns require parsed
    /// files to certify the call and its return operands, which this entry point lacks.
    pub fn taint_forward_cfg_with_return_flow(
        &self,
        sources: &[(String, usize)],
    ) -> Vec<crate::data_flow::FlowPath> {
        self.taint_forward_cfg_with_return_flow_labeled_with_view(sources, None, None)
            .0
    }

    /// The labeled form of [Self::taint_forward_cfg_with_return_flow], with the same
    /// parsed-file requirement for Go interface returns.
    pub fn taint_forward_cfg_with_return_flow_labeled(
        &self,
        sources: &[(String, usize)],
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(crate::data_flow::VarLocation, crate::data_flow::VarLocation), EvidencePath>,
    ) {
        self.taint_forward_cfg_with_return_flow_labeled_policy(sources, None)
    }

    pub(crate) fn taint_forward_cfg_with_return_flow_labeled_policy(
        &self,
        sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(crate::data_flow::VarLocation, crate::data_flow::VarLocation), EvidencePath>,
    ) {
        let (paths, evidence) =
            self.taint_forward_cfg_with_return_flow_labeled_with_view(sources, policy, None);
        (paths, evidence.into_paths())
    }

    pub(super) fn taint_forward_cfg_with_return_flow_labeled_with_view(
        &self,
        sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
        site_view: Option<&dyn SameLineOrderView>,
    ) -> (Vec<crate::data_flow::FlowPath>, FlowEvidence) {
        let trace = self.taint_trace_lines(sources, ReturnFlowMode::On, policy, site_view);
        self.return_flow_paths(&trace)
    }

    pub(super) fn return_flow_paths(
        &self,
        trace: &Trace,
    ) -> (Vec<crate::data_flow::FlowPath>, FlowEvidence) {
        let mut paths = Vec::new();
        let mut evidence = EvidenceKeeper::default();
        let mut go_returns = BTreeMap::<_, Vec<_>>::new();
        for (root, frontier) in &trace.frontier_by_root {
            let Some(source) = self.to_var_location(*root) else {
                continue;
            };
            let mut targets: Vec<_> = frontier
                .iter()
                .filter(|&&node| node != *root && !self.is_later_argument_read(node))
                .filter_map(|&node| {
                    let location = self.to_var_location(node)?;
                    if trace.added.go_return(*root, node).is_some()
                        && !trace.added.constructor(*root, node)
                    {
                        go_returns.entry(*root).or_default().push((location, node));
                        None
                    } else {
                        Some((location, node))
                    }
                })
                .collect();
            // Of two nodes at one location, the one the walk reached in its first stage stands.
            targets.sort_by_key(|(at, node)| {
                (
                    at.clone(),
                    trace.added.constructor(*root, *node),
                    trace.added.contains(*root, *node),
                )
            });
            targets.dedup_by(|left, right| left.0 == right.0);
            if targets.is_empty() {
                continue;
            }
            let mut steps = TraceSteps::default();
            let keep = |(to, node): &(_, _)| {
                evidence.keep_trace(self, trace, (*root, *node), (&source, to), &mut steps)
            };
            paths.push(crate::data_flow::FlowPath {
                edges: targets.iter().map(keep).collect(),
                cleansed_for: BTreeSet::new(),
            });
        }
        // A Go return can share a legacy location key with an ordinary or wrapped witness.
        // Finish collecting main's paths first so the new witness cannot overwrite that key.
        for (root, mut targets) in go_returns {
            let source = self.to_var_location(root).expect("walk root location");
            targets.sort_by(|left, right| left.0.cmp(&right.0));
            let mut steps = TraceSteps::default();
            let edges: Vec<_> = targets
                .into_iter()
                .filter_map(|(to, node)| {
                    let new = !evidence.contains(&source, &to);
                    new.then(|| {
                        evidence.keep_trace(self, trace, (root, node), (&source, &to), &mut steps)
                    })
                })
                .collect();
            if !edges.is_empty() {
                paths.push(crate::data_flow::FlowPath {
                    edges,
                    cleansed_for: BTreeSet::new(),
                });
            }
        }
        (paths, evidence.finish())
    }

    /// Function-scoped forward reachability over the SAME edges [`CodePropertyGraph::taint_trace`]
    /// traverses: DataFlow edges plus function-scoped same-line assignment propagation (including the
    /// Def → same-line-Use arm that re-supplies `data_flow.rs`'s dropped same-line def→use edges),
    /// staying within `start`'s `(file,function,function_start_line)`. Boundary classification
    /// ([`crate::reasoning::shape::reachability_for_node`]) uses this instead of the legacy
    /// `dfg_forward_reachable`, whose same-line propagation keys on `(file,line)` alone and so leaks
    /// across functions that share a line in minified one-line-per-file JS/TS — there it would
    /// classify a sink in a *different* function as `BoundaryExited` off an unrelated boundary.
    /// Routing both the trace BFS and boundary classification through one function-scoped primitive
    /// — and through one shared `taint_neighbors` — keeps them from diverging. The same-line def→use
    /// recovery lives in `taint_neighbors`, so this primitive needs no special seeding.
    pub(crate) fn forward_reachable_in_function_ordered(
        &self,
        start: NodeIndex,
        order: Option<&dyn SameLineOrderView>,
        ordering_warnings: &mut Vec<OrderingWarning>,
    ) -> BTreeSet<NodeIndex> {
        let Some(start_fn) = self.node_file_fn(start) else {
            return BTreeSet::new();
        };
        let mut visited: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue: VecDeque<NodeIndex> = VecDeque::new();
        queue.push_back(start);
        while let Some(node) = queue.pop_front() {
            if !visited.insert(node) {
                continue;
            }
            for (next, rel, _, _) in self.taint_neighbors(node, ReturnFlowMode::Off) {
                if !self.ordering_admits_collect(node, next, rel, order, ordering_warnings) {
                    continue;
                }
                if self.node_file_fn(next).as_ref() == Some(&start_fn) && !visited.contains(&next) {
                    queue.push_back(next);
                }
            }
        }
        visited.remove(&start);
        visited
    }

    /// What the closure `reached` of [`Self::forward_reachable_in_function_ordered`] from `start`
    /// gains when the cross-line hops of wrapped assignments (`value_feed.rs`) count.
    pub(crate) fn forward_reachable_across_lines(
        &self,
        start: NodeIndex,
        reached: &BTreeSet<NodeIndex>,
        order: Option<&dyn SameLineOrderView>,
        ordering_warnings: &mut Vec<OrderingWarning>,
    ) -> BTreeSet<NodeIndex> {
        let fed = |node| {
            self.value_feed_targets(node, ReturnFlowMode::Off)
                .into_iter()
                .map(|(target, _)| target)
        };
        self.forward_reachable_with_feeds(start, reached, order, ordering_warnings, fed)
    }

    /// Final continuation for classifying a hypothetical path after a refused call.
    pub(crate) fn forward_reachable_through_element_stores(
        &self,
        start: NodeIndex,
        reached: &BTreeSet<NodeIndex>,
        order: Option<&dyn SameLineOrderView>,
        ordering_warnings: &mut Vec<OrderingWarning>,
    ) -> BTreeSet<NodeIndex> {
        let fed = |node| {
            self.element_store_edges
                .targets(node)
                .map(|(target, _)| target)
                .chain(
                    self.value_feed_targets(node, ReturnFlowMode::Off)
                        .into_iter()
                        .map(|(target, _)| target),
                )
        };
        self.forward_reachable_with_feeds(start, reached, order, ordering_warnings, fed)
    }

    fn forward_reachable_with_feeds<I: Iterator<Item = NodeIndex>>(
        &self,
        start: NodeIndex,
        reached: &BTreeSet<NodeIndex>,
        order: Option<&dyn SameLineOrderView>,
        ordering_warnings: &mut Vec<OrderingWarning>,
        fed: impl Fn(NodeIndex) -> I,
    ) -> BTreeSet<NodeIndex> {
        let mut queue: VecDeque<_> = std::iter::once(start)
            .chain(reached.iter().copied())
            .flat_map(&fed)
            .collect();
        let mut added = BTreeSet::new();
        while let Some(node) = queue.pop_front() {
            if node == start || reached.contains(&node) || !added.insert(node) {
                continue;
            }
            queue.extend(fed(node));
            for next in self.forward_reachable_in_function_ordered(node, order, ordering_warnings) {
                if next != start && !reached.contains(&next) && added.insert(next) {
                    queue.extend(fed(next));
                }
            }
        }
        added
    }

    /// Same-function, same-path `Use` nodes for a `Def` on ANY line — re-supplies the field def→use
    /// edges `data_flow.rs` drops (a field path's refs are filtered to lines after the def, so
    /// loop-carried / earlier uses have no edge). `cfg_valid` (back-edge aware) prunes the
    /// CFG-infeasible ones. Empty unless `def` is a Variable `Def`.
    pub(super) fn same_function_same_path_uses_any_line(&self, def: NodeIndex) -> Vec<NodeIndex> {
        let CpgNode::Variable {
            access: VarAccess::Def,
            file,
            function,
            function_start_line,
            path,
            ..
        } = &self.graph[def]
        else {
            return Vec::new();
        };
        let mut out: Vec<NodeIndex> = self
            .location_index
            .range((file.clone(), 0)..=(file.clone(), usize::MAX))
            .flat_map(|(_, nodes)| nodes.iter().copied())
            .filter(|&o| {
                matches!(
                    &self.graph[o],
                    CpgNode::Variable {
                        access: VarAccess::Use,
                        function: f2,
                        function_start_line: fsl2,
                        path: p2,
                        ..
                    } if f2 == function && fsl2 == function_start_line && p2 == path
                )
            })
            .collect();
        out.sort_by_key(|&i| self.node_sort_key(i));
        out
    }

    /// Same-line, same-function, same-path `Use` nodes for a `Def` — re-supplies the def→use edges
    /// `data_flow.rs` drops for a variable's own same-line references (param `ref_line == start`;
    /// regular `ref_line == def_line`). Empty unless `def` is a Variable `Def`. Used by
    /// [`Self::taint_neighbors`] so every hop (not just a boundary target) recovers these edges.
    pub(super) fn same_line_same_path_uses(&self, def: NodeIndex) -> Vec<NodeIndex> {
        let CpgNode::Variable {
            access: VarAccess::Def,
            file,
            line,
            function,
            function_start_line,
            path,
            ..
        } = &self.graph[def]
        else {
            return Vec::new();
        };
        let Some(at) = self.location_index.get(&(file.clone(), *line)) else {
            return Vec::new();
        };
        let mut out: Vec<NodeIndex> = at
            .iter()
            .copied()
            .filter(|&o| {
                matches!(
                    &self.graph[o],
                    CpgNode::Variable {
                        access: VarAccess::Use,
                        function: f2,
                        function_start_line: fsl2,
                        path: p2,
                        ..
                    } if f2 == function && fsl2 == function_start_line && p2 == path
                )
            })
            .collect();
        out.sort_by_key(|&i| self.node_sort_key(i));
        out
    }

    pub(super) fn cfg_scope_for_seed(
        &self,
        file: &str,
        line: usize,
        has_cfg: bool,
        trace: &mut Trace,
    ) -> Option<BTreeSet<(String, usize)>> {
        if !has_cfg {
            return Some(BTreeSet::new());
        }
        if self.statement_at(file, line).is_some() {
            // Union over ALL statements at the line, not just the first: a minified line can host
            // statements from two functions, and seeding the scope from one would CFG-prune the
            // other's roots into a false `NotReached` (the minified-JS class). The union is the safe
            // over-approximation.
            return Some(self.cfg_reachable_lines_unioned(file, line));
        }
        // A seed with no CFG statement node — e.g. a parameter def at the function-start line, or a
        // continuation line — falls back to pure taint: an over-approximation (no CFG pruning for
        // this seed's flow, the conservative/safe direction). CFG-precise parameter body-entry
        // handling is a tracked follow-up (docs/archive/plans/prism-query-layer/planA-followups.md).
        trace.degraded = true;
        trace.warnings.push(format!(
            "No CFG statement node at {file}:{line}; using pure-taint fallback for this seed"
        ));
        None
    }

    /// Per-node CFG validity. No CFG or a degraded seed means pure-taint fallback. Same source
    /// line is admitted explicitly because `cfg_reachable_lines` excludes the start line.
    ///
    /// PRECONDITION: this check applies only to intraprocedural hops reached at `depth == 0`.
    /// Once a node enters via a CallDescent edge, BFS intentionally walks callee-side flow in
    /// pure-taint mode to avoid falsely pruning legitimate re-entries into the seed function (e.g.
    /// mutual recursion). Stage B can refine this if a callee-scoped CFG strategy is introduced.
    pub(super) fn cfg_valid(
        &self,
        src_file: &str,
        src_line: usize,
        cfg_set: Option<&BTreeSet<(String, usize)>>,
        has_cfg: bool,
        target: NodeIndex,
        view: Option<&dyn SameLineOrderView>,
    ) -> bool {
        if !has_cfg {
            return true;
        }
        let Some(cfg_set) = cfg_set else {
            return true;
        };
        let (tfile, tline) = match &self.graph[target] {
            CpgNode::Variable { file, line, .. } => (file.clone(), *line),
            // Under the `return_input` rule the owning return STATEMENT's line stands for it (the
            // component's own line can be a later one). Without the source or a node the file's
            // own return list holds, the hop is refused (main's behaviour for a `ReturnValue`).
            node @ CpgNode::ReturnValue { file, .. } if self.walk_proof_maps_return_values() => {
                let statement = view
                    .and_then(|view| view.ledger_file(file))
                    .and_then(|parsed| super::walk_proofs::return_statement_line(parsed, node));
                let Some(statement) = statement else {
                    return false;
                };
                (file.clone(), statement)
            }
            _ => return false,
        };
        if tfile == src_file && tline == src_line {
            return true;
        }
        // Reasoning path: fail-open continuation scan (unbounded, any reachable preceding statement),
        // so a long multi-line call or one with an inline nested callback before the tainted argument
        // is not a false negative. Production `taint_forward_cfg` keeps the byte-stable nearest-only
        // 20-line cap.
        cfg_set.contains(&(tfile.clone(), tline))
            || self.cfg_reachable_including_continuation(
                &tfile,
                tline,
                cfg_set,
                super::cfg_queries::ContinuationScan::ReasoningFailOpen,
            )
    }
}
