//! The `CodePropertyGraph` struct definition and its construction methods:
//! building the unified graph from parsed files, assembling nodes/edges, and
//! statement classification.

#[path = "argument_nodes.rs"]
mod argument_nodes;

#[path = "bare_param_admission.rs"]
pub(in crate::cpg) mod bare_param_admission;

#[path = "builtin_callbacks.rs"]
mod builtin_callbacks;

#[path = "callee_params.rs"]
pub(super) mod callee_params;

#[path = "callee_returns.rs"]
pub(in crate::cpg) mod callee_returns;

#[path = "e5_trace.rs"]
mod e5_trace;

#[path = "go_argument_forms.rs"]
pub(super) mod go_argument_forms;

#[path = "go_field_only.rs"]
mod go_field_only;

#[path = "jsx_props.rs"]
mod jsx_props;

#[cfg(test)]
#[path = "jsx_plain_read_tests.rs"]
mod jsx_plain_read_tests;

#[path = "object_literal_args.rs"]
mod object_literal_args;

#[path = "props_binding.rs"]
pub(super) mod props_binding;

#[path = "python_constructor_arguments.rs"]
pub(super) mod python_constructor_arguments;

#[path = "rest_params.rs"]
pub(in crate::cpg) mod rest_params;

#[path = "spread_args.rs"]
pub(crate) mod spread_args;

#[path = "wrapped_arguments.rs"]
mod wrapped_arguments;

#[cfg(test)]
#[path = "mem_s1_tests.rs"]
mod mem_s1_tests;
#[path = "step4.rs"]
mod step4;
#[cfg(test)]
#[path = "step4_reference.rs"]
mod step4_reference;
#[cfg(test)]
#[path = "step4_tests.rs"]
mod step4_tests;
#[cfg(test)]
#[path = "var_index_tests.rs"]
mod var_index_tests;

#[path = "recall_hidden.rs"]
mod recall_hidden;
#[path = "scoped_build.rs"]
mod scoped_build;

#[path = "step5c.rs"]
mod step5c;

#[cfg(test)]
#[path = "step5c_reference.rs"]
mod step5c_reference;

#[cfg(test)]
#[path = "step5b_reference.rs"]
mod step5b_reference;

#[cfg(test)]
#[path = "callee_cases.rs"]
mod callee_cases;

#[cfg(test)]
#[path = "callee_legacy.rs"]
mod callee_legacy;

#[cfg(test)]
#[path = "param_binding_parity_tests.rs"]
mod param_binding_parity_tests;

#[cfg(test)]
#[path = "param_binding_builtin_evidence_tests.rs"]
mod param_binding_builtin_evidence_tests;

#[cfg(test)]
#[path = "rest_params_tests.rs"]
mod rest_params_tests;

#[cfg(test)]
#[path = "callee_identity_tests.rs"]
mod callee_identity_tests;

#[cfg(test)]
#[path = "callee_census_tests.rs"]
mod callee_census_tests;

#[cfg(test)]
#[path = "callee_cost_tests.rs"]
mod callee_cost_tests;

#[cfg(test)]
#[path = "anon_prep_tests.rs"]
mod anon_prep_tests;

#[cfg(test)]
#[path = "namespace_flow_audit_tests.rs"]
mod namespace_flow_audit_tests;

#[cfg(test)]
#[path = "nested_execution_owner_audit_tests.rs"]
mod nested_execution_owner_audit_tests;

#[cfg(test)]
#[path = "same_line_occurrence_tests.rs"]
mod same_line_occurrence_tests;

#[cfg(test)]
#[path = "exact_caller_read_tests.rs"]
mod exact_caller_read_tests;

#[cfg(test)]
#[path = "props_binding_tests.rs"]
mod props_binding_tests;

#[path = "statement_calls.rs"]
mod statement_calls;

use crate::access_path::AccessPath;
use crate::call_graph::{CallGraph, CallSite, FunctionId, ScopeGraphBuildInputs};
use crate::cfg;
use crate::data_flow::{DataFlowGraph, VarAccessKind, VarLocation};
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use crate::type_db::TypeDatabase;

use petgraph::graph::{DiGraph, EdgeIndex, NodeIndex};
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

use super::{CpgEdge, CpgNode, FlowConfidence, FlowDoubt, StmtKind, VarAccess};
use crate::ast::ParsedFile;

pub(super) use super::var_index::LegacyVarKey;
use super::var_index::{VarIndex, VarKeyRef};
pub(super) type ExactVarIndex = BTreeMap<LegacyVarKey, BTreeMap<(usize, usize), Vec<NodeIndex>>>;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReturnFlowStats {
    pub return_flow_edges: usize,
    pub return_input_edges: usize,
    pub return_flow_skipped_nameonly: usize,
    pub return_flow_skipped_multi: usize,
    pub return_flow_skipped_mixed: usize,
    pub return_flow_skipped_go_target_limit: usize,
    pub return_flow_go_partial: usize,
    pub return_flow_skipped_non_simple_lhs: usize,
    pub return_flow_skipped_blank_lhs: usize,
    pub return_flow_skipped_arity_mismatch: usize,
    pub return_flow_skipped_named_return: usize,
    pub return_flow_skipped_forwarded_return: usize,
    pub return_flow_suppression_certified: usize,
    pub return_flow_suppression_void_incomplete_returns: usize,
    pub return_flow_suppression_void_unbound_uses: usize,
    pub return_flow_field_base_inputs: usize,
    pub return_flow_field_base_site_refused: usize,
}

// The `Serialize`/`Deserialize` impls are in `reaching/element_recall/stats.rs` (flat JSON keys).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(remote = "Self")]
pub struct DfgLabelStats {
    pub dfg_label_exact: usize,
    pub dfg_label_loop_carried: usize,
    pub dfg_label_nameonly_killed: usize,
    pub dfg_label_nameonly_sameline: usize,
    pub dfg_label_nameonly_cfg_incomplete: usize,
    pub dfg_label_nameonly_alias_unstable: usize,
    pub dfg_label_nameonly_call: usize,
    pub dfg_label_nameonly_builtin_callback: usize,
    pub dfg_rd_functions_over_cap: usize,
    pub dfg_rd_functions_without_cfg: usize,
    pub dfg_fallback_functions_capped: usize,
    pub dfg_fallback_edges_capped: usize,
    pub dfg_pruned_write_only: usize,
    pub dfg_pruned_scope: usize,
    pub dfg_pruned_dominated: usize,
    pub dfg_pruned_order: usize,
    pub dfg_recall_candidates: usize,
    pub dfg_recall_max_candidates: usize,
    pub dfg_recall_functions_capped: usize,
    pub dfg_recall_candidates_capped: usize,
    pub dfg_recall_functions_over_rd_cap: usize,
    pub dfg_recall_functions_without_cfg: usize,
    pub dfg_recall_receiver_field_refused: usize,
    /// Python element recall (lane 10, I2): `dfg_element_recall_*` in JSON, omitted when all zero.
    pub dfg_element_recall: crate::cpg::ElementLedger,
    /// JS/TS/TSX loop-plan counters summed over the files (#693, #697): `trees`, `admitted`,
    /// `refused.<reason>`, `overlap.<class>`, `owners_refused`. Empty when no file has a loop.
    pub dfg_loop_plan: BTreeMap<String, usize>,
    /// Literal props inventory, refusals and pending edges from Step 5b.
    pub dfg_props: BTreeMap<String, usize>,
}

impl DfgLabelStats {
    pub(super) fn record_label(&mut self, confidence: FlowConfidence) {
        *self.label_count_mut(confidence) += 1;
    }

    fn label_count_mut(&mut self, confidence: FlowConfidence) -> &mut usize {
        match confidence {
            FlowConfidence::Exact => &mut self.dfg_label_exact,
            FlowConfidence::NameOnly(FlowDoubt::Killed { .. }) => {
                &mut self.dfg_label_nameonly_killed
            }
            FlowConfidence::NameOnly(FlowDoubt::SameLine) => &mut self.dfg_label_nameonly_sameline,
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete) => {
                &mut self.dfg_label_nameonly_cfg_incomplete
            }
            FlowConfidence::NameOnly(FlowDoubt::AliasUnstable) => {
                &mut self.dfg_label_nameonly_alias_unstable
            }
            FlowConfidence::NameOnly(FlowDoubt::CallNameOnly) => &mut self.dfg_label_nameonly_call,
            FlowConfidence::NameOnly(FlowDoubt::BuiltinCallback) => {
                &mut self.dfg_label_nameonly_builtin_callback
            }
        }
    }

    fn record_rd_stats(&mut self, dfg: &DataFlowGraph) {
        self.record_recall_stats(dfg);
        self.record_element_stats(dfg);
        self.dfg_fallback_functions_capped = dfg
            .rd_function_stats()
            .values()
            .map(|s| s.fallback_functions_capped)
            .sum();
        self.dfg_fallback_edges_capped = dfg
            .rd_function_stats()
            .values()
            .map(|s| s.fallback_edges_capped)
            .sum();
        self.dfg_rd_functions_over_cap = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.functions_over_cap)
            .sum();
        self.dfg_rd_functions_without_cfg = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.functions_without_cfg)
            .sum();
        self.dfg_pruned_write_only = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.dfg_pruned_write_only)
            .sum();
        self.dfg_pruned_scope = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.dfg_pruned_scope)
            .sum();
        self.dfg_pruned_dominated = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.dfg_pruned_dominated)
            .sum();
        self.dfg_pruned_order = dfg
            .rd_function_stats()
            .values()
            .map(|stats| stats.dfg_pruned_order)
            .sum();
        self.dfg_loop_plan.clear();
        for stats in dfg.rd_function_stats().values() {
            for (key, n) in &stats.loop_plan {
                *self.dfg_loop_plan.entry(key.clone()).or_insert(0) += n;
            }
        }
    }
}

/// The one fail-closed callee predicate shared by build and trace ascent.
pub(crate) fn singleton_exact<'a>(
    outcome: &'a ResolutionOutcome<'a>,
) -> Option<&'a ResolvedCallee<'a>> {
    (outcome.resolved.len() == 1 && outcome.resolved[0].confidence == ResolutionConfidence::Exact)
        .then(|| &outcome.resolved[0])
}

/// The normalized parameter-name list for a resolved callee, as Step 5b computes it.
/// Pure function of `(callee.file, callee.name, callee.start_line)` + the immutable
/// `callee_parsed` - memoizable per callee. `None` mirrors the current
/// `let Some(info) = ... else { continue }` (callee FunctionInfo not found -> skip the site).
pub(crate) fn compute_param_names(
    callee_parsed: &ParsedFile,
    callee_id: &FunctionId,
) -> Option<Vec<String>> {
    let info = callee_parsed.functions().iter().find(|f| {
        f.name.as_deref() == Some(callee_id.name.as_str()) && f.start_line == callee_id.start_line
    })?;
    // S3 (spec §3.3): a Python METHOD's self/cls receiver never binds to an explicit
    // call arg. Gate on actual ownership — a free function whose first param merely
    // happens to be named `self` must keep all its params.
    let normalized: Vec<String> = callee_parsed
        .all_functions()
        .into_iter()
        .find(|node| {
            callee_parsed
                .language
                .function_name(node)
                .map(|name| callee_parsed.node_text(&name) == callee_id.name.as_str())
                .unwrap_or(false)
                && callee_parsed.node_line_range(node).0 == callee_id.start_line
        })
        .and_then(|node| callee_parsed.function_parameter_slots(&node))
        .or_else(|| info.param_names.clone())?;
    let final_names = match normalized.first().map(String::as_str) {
        Some("self") | Some("cls")
            if info.owner.is_some()
                && callee_parsed.language == crate::languages::Language::Python =>
        {
            normalized[1..].to_vec()
        }
        _ => normalized,
    };
    Some(final_names)
}

#[cfg(test)]
use callee_params::compute_param_def_nodes;
use callee_params::ParamCache;

struct PendingStatement {
    line: usize,
    kind: StmtKind,
    start_byte: usize,
    end_byte: usize,
}

/// An edge pending insertion: (from, to, weight). Collected in deterministic
/// unit order, then applied by a serial `add_edge` loop (S1 C2 pattern).
pub(crate) type PendingEdge = (NodeIndex, NodeIndex, CpgEdge);

/// Argument flow retains the resolution evidence needed by the new-source guard.
struct PendingArgumentFlow {
    edge: PendingEdge,
    cross_file_free_single_exact: bool,
    bare_literal: bool,
}

// ---------------------------------------------------------------------------
// Code Property Graph
// ---------------------------------------------------------------------------

/// The unified Code Property Graph.
///
/// Merges data flow, call graph, and containment relationships into a single
/// petgraph DiGraph. Algorithms query this graph with edge-type filters instead
/// of separately accessing DataFlowGraph and CallGraph.
pub struct CodePropertyGraph {
    /// Sticky cache refusal: clearing the call-graph sidecar cannot erase edges.
    pub(crate) ephemeral_owner: bool,
    /// The graph has `ValueFeed` edges; without them no reader looks for one.
    pub(crate) value_feeds: bool,
    /// The underlying petgraph directed graph. Indexed `Variable` nodes must
    /// not be mutated after the build (see `cpg::var_index`).
    pub graph: DiGraph<CpgNode, CpgEdge>,

    /// Index: (file, function_name, start_line) → function node index
    pub(crate) func_index: BTreeMap<(String, String, usize), NodeIndex>,

    /// First header line by function node index.
    pub(crate) function_header_starts: BTreeMap<usize, usize>,

    /// Index: (file, function_name) → function node indexes sorted by start_line.
    pub(crate) name_index: BTreeMap<(String, String), Vec<NodeIndex>>,

    /// Index: VarLocation-like key → variable node index.
    /// Key: (file, function, function_start_line, line, path, access_kind)
    pub(crate) var_index: VarIndex,

    /// Index: (file, line) → all node indices at that location
    pub(crate) location_index: BTreeMap<(String, usize), Vec<NodeIndex>>,

    /// Retained call graph for call site line lookups.
    /// Algorithms like membrane_slice and echo_slice need specific call site
    /// locations (which line does caller X call callee Y on), which the CPG's
    /// Function→Function Call edges don't capture.
    pub call_graph: CallGraph,

    /// Retained data flow graph for direct edge access.
    /// Used by delta_slice for edge diffing.
    pub dfg: DataFlowGraph,

    /// Optional type database for C/C++ type enrichment.
    /// When present, enables precise whole-struct detection, typedef resolution,
    /// field enumeration, and virtual dispatch via class hierarchy analysis.
    pub type_db: Option<TypeDatabase>,

    /// Additive call-stats custody for return-flow construction decisions.
    pub return_flow_stats: ReturnFlowStats,
    pub(crate) go_return_sites: super::go_returns::GoReturnSites,
    pub(super) go_return_index: std::sync::OnceLock<super::go_returns::ReturnIndex>,
    pub(crate) later_reads: BTreeMap<usize, super::later_reads::Read>,
    pub(crate) constructor_arguments: python_constructor_arguments::Bindings,
    pub(crate) direct_results: super::direct_results::DirectResults,

    /// Additive telemetry derived from every assembled DataFlow edge label.
    pub dfg_label_stats: DfgLabelStats,
}

impl CodePropertyGraph {
    /// Reverse reachability includes locals, interprocedural argument/return
    /// flow, and conservative labels. It cannot miss an already assembled E5
    /// path by inspecting only direct reads of the formal. Bare literal edges
    /// bypass the static Def, so check their individual read targets as well.
    fn refuse_new_sources_exposing_free_single_calls(
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        files: &BTreeMap<String, ParsedFile>,
        argument_seeds: Vec<NodeIndex>,
        mut bare_literal_edges: BTreeSet<EdgeIndex>,
        stats: &mut DfgLabelStats,
        registered: &BTreeMap<(String, String, usize), NodeIndex>,
    ) {
        let mut new_sources = BTreeSet::new();
        for (file, parsed) in files {
            if !matches!(
                parsed.language,
                crate::languages::Language::JavaScript
                    | crate::languages::Language::TypeScript
                    | crate::languages::Language::Tsx
            ) {
                continue;
            }
            for function in parsed.all_functions() {
                let Some(id) = crate::anon_owner::identity(parsed, &function, file) else {
                    continue;
                };
                let owner = crate::anon_owner::owner_key(file, &id.name, id.start_line);
                if crate::anon_owner::is_anonymous_owner_name(&id.name)
                    && !registered.contains_key(&owner)
                {
                    continue;
                }
                for (start, end) in crate::anon_owner::d12_source_spans(parsed, &function) {
                    new_sources.insert((owner.clone(), start, end));
                }
            }
        }
        if argument_seeds.is_empty() || (new_sources.is_empty() && bare_literal_edges.is_empty()) {
            return;
        }
        let trace_seeds = e5_trace::enabled().then(|| argument_seeds.clone());
        let mut reached = BTreeSet::new();
        let mut stack = argument_seeds;
        while let Some(node) = stack.pop() {
            if !reached.insert(node) {
                continue;
            }
            stack.extend(
                graph
                    .edges_directed(node, petgraph::Direction::Incoming)
                    .filter(|e| matches!(e.weight(), CpgEdge::DataFlow(_)))
                    .map(|e| e.source()),
            );
        }
        bare_literal_edges.retain(|&edge| {
            let (_, read) = graph
                .edge_endpoints(edge)
                .expect("assembled bare literal edge");
            reached.contains(&read)
        });
        let refused: BTreeSet<_> = reached.into_iter().filter(|&n| {
            matches!(&graph[n], CpgNode::Variable { file, function, function_start_line,
                access: VarAccess::Def, start_byte, end_byte, .. }
                if new_sources.contains(&((file.clone(), function.clone(), *function_start_line), *start_byte, *end_byte)))
        }).collect();
        if refused.is_empty() && bare_literal_edges.is_empty() {
            return;
        }
        if let Some(seeds) = trace_seeds {
            e5_trace::for_each_witness(graph, seeds, &refused, |source, seed, path| {
                e5_trace::report(graph, source, seed, path);
            });
        }
        let mut remove: Vec<_> = graph
            .edge_references()
            .filter(|e| {
                bare_literal_edges.contains(&e.id())
                    || (refused.contains(&e.source()) && matches!(e.weight(), CpgEdge::DataFlow(_)))
            })
            .map(|e| e.id())
            .collect();
        remove.sort_by_key(|e| std::cmp::Reverse(e.index()));
        for edge in remove {
            let (from, to) = graph.edge_endpoints(edge).expect("assembled DataFlow edge");
            // Step 4 counts local Def-to-Use edges; Step 5b counts literal leaves too.
            let local_def_use = matches!((&graph[from], &graph[to]),
                (CpgNode::Variable { file: f, function: n, function_start_line: s, access: VarAccess::Def, .. },
                 CpgNode::Variable { file: g, function: m, function_start_line: t, access: VarAccess::Use, .. })
                 if (f,n,s) == (g,m,t));
            if let Some(CpgEdge::DataFlow(label)) = graph.remove_edge(edge) {
                if local_def_use || bare_literal_edges.contains(&edge) {
                    *stats.label_count_mut(label) -= 1;
                }
                if local_def_use
                    && label.is_exact()
                    && matches!((&graph[from], &graph[to]),
                        (CpgNode::Variable { line: f, .. }, CpgNode::Variable { line: t, .. }) if t < f)
                {
                    stats.dfg_label_loop_carried -= 1;
                }
            }
        }
        // Retain the raw DFG. Incremental reconstruction must be able to
        // restore these gains when an inferred target changes or disappears.
    }

    /// Build a CPG from parsed files, with optional type enrichment.
    ///
    /// When `type_db` is provided, the CPG gains virtual dispatch Call edges
    /// (via CHA) and type-aware query methods. When `None`, behavior is
    /// identical to an unenriched build.
    ///
    /// Constructs the graph by:
    /// 1. Building DataFlowGraph and CallGraph from the same parsed files
    /// 2. Creating Function nodes for each function definition
    /// 3. Creating Variable nodes for each def/use from the DFG
    /// 4. Adding DataFlow edges from DFG edges
    /// 5. Adding Call edges from the call graph
    /// 6. Adding Contains edges (function → its variables)
    /// 7. (If type_db) Adding virtual dispatch Call edges
    /// Build a CPG without type enrichment.
    pub fn build(files: &BTreeMap<String, ParsedFile>) -> Self {
        Self::build_enriched(files, None)
    }

    /// Reconstruct a CPG from pre-built parts (used by cache deserialization).
    ///
    /// The caller is responsible for ensuring that indexes are consistent
    /// with the graph contents.
    pub(crate) fn from_parts(
        graph: DiGraph<CpgNode, CpgEdge>,
        func_index: BTreeMap<(String, String, usize), NodeIndex>,
        name_index: BTreeMap<(String, String), Vec<NodeIndex>>,
        var_index: VarIndex,
        location_index: BTreeMap<(String, usize), Vec<NodeIndex>>,
        call_graph: CallGraph,
        dfg: DataFlowGraph,
    ) -> Self {
        CodePropertyGraph {
            value_feeds: super::value_feed::has_value_feeds(&graph),
            graph,
            func_index,
            function_header_starts: BTreeMap::new(),
            name_index,
            var_index,
            location_index,
            ephemeral_owner: call_graph.owner_ephemeral,
            call_graph,
            dfg,
            type_db: None,
            return_flow_stats: ReturnFlowStats::default(),
            go_return_sites: Default::default(),
            go_return_index: Default::default(),
            later_reads: Default::default(),
            constructor_arguments: Default::default(),
            direct_results: Default::default(),
            dfg_label_stats: DfgLabelStats::default(),
        }
    }

    /// Create an empty CPG with no nodes or edges.
    ///
    /// Used by `CpgContext::without_cpg` for AST-only algorithms.
    pub fn empty() -> Self {
        CodePropertyGraph {
            graph: DiGraph::new(),
            func_index: BTreeMap::new(),
            function_header_starts: BTreeMap::new(),
            name_index: BTreeMap::new(),
            var_index: VarIndex::new(),
            location_index: BTreeMap::new(),
            call_graph: CallGraph::empty(),
            ephemeral_owner: false,
            dfg: DataFlowGraph::empty(),
            type_db: None,
            return_flow_stats: ReturnFlowStats::default(),
            go_return_sites: Default::default(),
            go_return_index: Default::default(),
            later_reads: Default::default(),
            constructor_arguments: Default::default(),
            direct_results: Default::default(),
            dfg_label_stats: DfgLabelStats::default(),
            value_feeds: false,
        }
    }

    /// Build a CPG with optional type enrichment.
    ///
    /// When `type_db` is `Some`, virtual dispatch Call edges are added via CHA
    /// and type-aware queries become available. When `None`, identical to `build()`.
    pub fn build_enriched(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
    ) -> Self {
        let inputs = ScopeGraphBuildInputs::from_files_convention(files);
        Self::build_impl(files, type_db.cloned(), Some(&inputs))
    }

    pub fn build_enriched_with_scope_graph_inputs(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        Self::build_impl(files, type_db.cloned(), scope_inputs)
    }

    fn build_impl(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        // Run the whole build (DFG + call-graph + assemble, all recursive AST
        // walks) on the large-stack pool so deep ASTs don't overflow a default
        // ~2 MiB rayon worker. install() makes every nested par_iter use it.
        // Routed through the shared wrapper so test counter generations are
        // inherited by the worker (P15a-fix2).
        crate::build_pool::install(|| Self::build_impl_inner(files, type_db, scope_inputs))
    }

    /// The body of `build_impl`, split out so a full-rebuild fallback that is
    /// ALREADY running inside a `build_pool().install()` closure (e.g. the
    /// P8 macro-shadow mismatch guard in `build_incremental_with_scope_graph_inputs`
    /// below) can call it directly instead of re-entering `install()`.
    fn build_impl_inner(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let dfg = DataFlowGraph::build(files);
        let cg = CallGraph::build_with_scope_graph_inputs(files, scope_inputs);
        Self::assemble_graph(cg, dfg, files, type_db)
    }

    pub(crate) fn build_with_staged_owner(
        epoch: &crate::executable_owner::AuthenticatedProgramEpoch,
        files: &BTreeMap<String, ParsedFile>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Result<Self, String> {
        let (cg, owned) =
            crate::executable_owner::integration::graph_and_inputs(epoch, files, scope_inputs)?;
        Ok(Self::assemble_graph(
            cg,
            DataFlowGraph::build(&owned),
            &owned,
            None,
        ))
    }

    /// Build a CPG with type enrichment from a TypeDatabase.
    ///
    /// Convenience method — equivalent to `build_impl(files, Some(type_db))`.
    pub fn build_with_types(files: &BTreeMap<String, ParsedFile>, type_db: TypeDatabase) -> Self {
        let inputs = ScopeGraphBuildInputs::from_files_convention(files);
        Self::build_impl(files, Some(type_db), Some(&inputs))
    }

    /// Build a CPG incrementally from a cached CG/DFG and a set of changed files.
    ///
    /// 1. Removes data for changed files from the cached CG/DFG.
    /// 2. Builds fresh CG/DFG for only the changed files.
    /// 3. Merges the fresh data into the retained cached data.
    /// 4. Assembles the full petgraph from the merged CG/DFG.
    ///
    /// The graph assembly (Steps 1–9) runs on the merged CG/DFG, so all
    /// cross-file edges (interprocedural DFG, call edges) are correct.
    /// Build a CPG incrementally by merging cached data with fresh analysis
    /// of changed files.
    ///
    /// # Limitations
    ///
    /// Indirect call resolution (Phase 3: function pointers, struct callbacks)
    /// is recomputed over the merged whole call graph because derived indirect
    /// edges can depend on unchanged callers and changed targets/assignments.
    ///
    /// Rust macro-argument call extraction (P8) is similarly whole-program
    /// dependent — see `build_incremental_with_scope_graph_inputs`'s internal
    /// macro-shadow mismatch guard, which falls back to a full rebuild instead
    /// of attempting a partial recompute.
    pub fn build_incremental(
        cached_cg: CallGraph,
        cached_dfg: DataFlowGraph,
        changed_files: &BTreeSet<String>,
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
    ) -> Self {
        let inputs = ScopeGraphBuildInputs::from_files_convention(files);
        Self::build_incremental_with_scope_graph_inputs(
            cached_cg,
            cached_dfg,
            changed_files,
            files,
            type_db,
            Some(&inputs),
        )
    }

    #[cfg_attr(test, allow(unused_mut))] // Test adapters take ownership of the mutable graphs.
    pub fn build_incremental_with_scope_graph_inputs(
        mut cached_cg: CallGraph,
        mut cached_dfg: DataFlowGraph,
        changed_files: &BTreeSet<String>,
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        #[cfg(test)]
        let lifetime = super::fallback_lifetime_tests::Probe::current();
        #[cfg(test)]
        let (mut cached_cg, mut cached_dfg) =
            (lifetime.track(cached_cg, 1), lifetime.track(cached_dfg, 1));
        // An ordinary incremental entry cannot inherit opted-in authority.
        if cached_cg.owner_ephemeral {
            drop((cached_cg, cached_dfg)); // Abandoned owner graphs.
            #[cfg(test)]
            lifetime.record("incremental_owner");
            return Self::build_impl(files, type_db, scope_inputs);
        }
        // Same large-stack pool as build_impl — the subset CG/DFG builds and the
        // assemble below are the same recursive AST walks (install() routes every
        // nested par_iter onto big-stack workers). Routed through the shared
        // wrapper so test counter generations are inherited by the worker
        // (P15a-fix2).
        crate::build_pool::install(move || {
            let mut p = crate::profile::Stages::new("cpg.incremental", "cpg.incremental.proofs");
            let old_python_imported_class_proofs =
                crate::call_graph::python_imported_class_proof_keys(
                    &cached_cg.import_bindings,
                    &cached_cg.indexed_files,
                    &cached_cg.clean_class_spans,
                    &cached_cg.python_inert_initializers,
                );

            // P8 F1 fix (codex re-review BLOCKER): Rust macro-arg call
            // extraction (`call_graph::rust::macro_args::is_transparent_arg_macro`)
            // depends on the repo-wide macro shadow set, but this
            // incremental path only re-extracts `changed_files` below —
            // `remove_files` RETAINS every unchanged file's call sites and
            // `macro_arg_facts` as-is (see its P8 comment). If a
            // `macro_rules!` definition was added to, or removed from, ANY
            // file in the repo (changed or not) such that the ALLOWLISTED
            // shadow intersection differs from what it was at
            // `cached_cg`'s last build, an unchanged file's retained
            // macro-arg call sites can be silently stale (a suppressed
            // site that should now be minted, or vice versa). Detect this
            // BEFORE any of the mutation below by comparing the persisted
            // intersection against a fresh whole-`files` computation, and
            // fall back to a full rebuild on mismatch. This is the
            // simplest sound option: selective re-extraction of just the
            // unchanged files whose extraction depended on the OLD shadow
            // value would need a reverse index of "which files' extraction
            // used this shadowed name," which doesn't exist and isn't
            // worth building for what should be a rare event (adding or
            // removing a std-named `macro_rules!` definition). The full
            // rebuild seam (`build_impl_inner`) is directly reachable from
            // here (same `impl` block), so there is no reason to avoid it.
            let fresh_macro_shadow_intersection =
                crate::call_graph::rust::macro_args::transparent_shadow_intersection(
                    &crate::call_graph::rust::macro_args::collect_macro_shadow_set(files),
                );
            if fresh_macro_shadow_intersection != cached_cg.macro_shadow_intersection {
                drop(p);
                drop((cached_cg, cached_dfg)); // Abandoned macro-shadow graphs.
                #[cfg(test)]
                lifetime.record("incremental_macro");
                return Self::build_impl_inner(files, type_db, scope_inputs);
            }

            // Fold 3 (#630 slice 5): Rust rules U and D read a repo-wide macro census (which
            // spellings can emit a `macro_rules!`). Unchanged files keep the DFG built under
            // the cached census, so a different fresh digest rebuilds in full, the same
            // shape and reason as the macro-shadow guard above.
            let fresh_macro_census =
                crate::call_graph::rust::macro_args::RustMacroCensus::from_files(files);
            if fresh_macro_census.digest() != cached_dfg.rust_macro_census_digest() {
                drop(p);
                drop((cached_cg, cached_dfg)); // Abandoned macro-census graphs.
                #[cfg(test)]
                lifetime.record("incremental_macro_census");
                return Self::build_impl_inner(files, type_db, scope_inputs);
            }

            // Slice 6a (#630 slice 6): the C/C++ macro census guards the cached DFG the same
            // way; nothing reads it yet, but its digest is persisted and compared.
            let fresh_c_macro_census =
                crate::call_graph::c::macro_census::CMacroCensus::from_files(files);
            if fresh_c_macro_census.digest() != cached_dfg.c_macro_census_digest() {
                drop(p);
                drop((cached_cg, cached_dfg)); // Abandoned C macro-census graphs.
                #[cfg(test)]
                lifetime.record("incremental_c_macro_census");
                return Self::build_impl_inner(files, type_db, scope_inputs);
            }

            p.next("cpg.incremental.remove");
            // Step 1: Remove stale data for changed files.
            cached_cg.remove_files(changed_files);
            cached_dfg.remove_files(changed_files);

            // Step 2: Build fresh CG/DFG for changed files only. The merged graph
            // recomputes derived whole-program indexes below.
            p.next("call_graph.incremental_direct");
            let fresh_cg = CallGraph::build_direct_subset(files, changed_files);
            p.next("dfg.incremental_build");
            let fresh_dfg = DataFlowGraph::build_subset_with_census(
                files,
                changed_files,
                &fresh_macro_census,
                &fresh_c_macro_census,
            );

            p.next("cpg.incremental.merge");
            // Step 3: Merge fresh into retained.
            cached_cg.merge(fresh_cg);
            cached_dfg.merge(fresh_dfg);

            // Python imported receiver classification depends on whole-program
            // import-module cardinality and clean class identity. If either proof
            // changes, call sites retained from unchanged files carry stale
            // receiver state. Re-extract the complete graph rather than maintaining
            // a reverse dependency index solely for this rare transition.
            p.next("cpg.incremental.proofs_after_merge");
            let fresh_python_imported_class_proofs =
                crate::call_graph::python_imported_class_proof_keys(
                    &cached_cg.import_bindings,
                    &cached_cg.indexed_files,
                    &cached_cg.clean_class_spans,
                    &cached_cg.python_inert_initializers,
                );
            if fresh_python_imported_class_proofs != old_python_imported_class_proofs {
                drop(p);
                drop((cached_cg, cached_dfg)); // Abandoned merged Python graphs.
                #[cfg(test)]
                lifetime.record("incremental_python");
                return Self::build_impl_inner(files, type_db, scope_inputs);
            }

            // Rebuild-together: this also refreshes Phase-2a Rust receiver indices
            // and re-materializes CallSite.receiver_outcome before assemble reads it.
            p.next("call_graph.incremental_refresh");
            cached_cg.rebuild_scope_graph(files, scope_inputs);
            // Phase-IP: Go embedding/interface dispatch are whole-program — recompute
            // after scope/Rust receiver state to mirror full-build derived ordering.
            // P15a-fix1: dispatch runs BEFORE the plain provider is constructed
            // (same rationale as the full build — at most one full extraction
            // alive at a time; promotion and dispatch are mutually independent
            // and all downstream consumers run after both).
            cached_cg.apply_go_interface_dispatch_with_scope_inputs(files, scope_inputs);
            // P15a: one plain provider shared by embedding promotion +
            // receiver rematerialization, retained (Arc clone) on the graph
            // for `CpgContext::build_registry` reuse.
            let shared_go_provider =
                crate::call_graph::CallGraph::plain_go_provider_for_build(files);
            cached_cg.shared_plain_go_provider = shared_go_provider.clone();
            cached_cg
                .apply_go_embedding_promotion_with_provider(files, shared_go_provider.as_ref());
            // P5: Go func-value callbacks are ALSO whole-program derived (S1
            // field-typing needs every Go file's struct declarations; S2
            // registration target resolution needs the complete function
            // index) — recompute here too, S1 before S2 (S2 keys registrations
            // against S1's index), mirroring the embedding/interface ordering.
            cached_cg.apply_go_func_value_fields(files);
            cached_cg.apply_go_registrations(files);
            // P11: Go receiver-typing indices + post-merge rematerialization
            // pass (S1/S2/S3) — needs the Go owner declaration snapshots,
            // already captured above by
            // `apply_go_interface_dispatch`; recomputes from scratch every
            // rebuild so a type/return/package-var-defining file edited
            // elsewhere always updates a retained consuming file's recovery.
            // This incremental path has no receiver-config seam of its own
            // (`CallGraph::build_direct_subset` above already always uses
            // the default config too — see its doc), so this matches the
            // pre-existing incremental-rebuild behavior exactly.
            cached_cg.apply_go_receiver_indices_with_provider(
                files,
                &crate::resolution::ReceiverRecoveryConfig::default(),
                shared_go_provider.as_ref(),
            );
            // P7: Python property accesses are ALSO whole-program derived
            // (S2's unknown-receiver fanout needs the complete cross-file S1
            // index) — recompute after the Go passes, mirroring their
            // ordering (this repopulates `method_owners`/`method_class_span`/
            // `class_bases`-dependent state fresh from the merged graph).
            cached_cg.apply_python_property_accesses(files);
            cached_cg.apply_python_constructor_calls(files, scope_inputs);
            // P9: framework-entry edges (Flask/FastAPI/Express route
            // registrations) are ALSO whole-program derived (Express
            // identifier-arg resolution needs the complete `functions`/
            // `js_ts_function_locals` index) — recompute after the Python
            // pass, same rationale as the Go/Python passes above.
            cached_cg.apply_framework_entries(files);
            // P4: JS/TS export-fact resolution (re-export chains/barrels) is
            // ALSO whole-program derived — recompute after merge, same
            // rationale as the Go passes above.
            cached_cg.apply_js_paths(scope_inputs);
            cached_cg.apply_js_module_routes(files, scope_inputs);
            cached_cg.apply_js_export_resolution();
            // Match full construction: recompute the remaining indirect passes,
            // including Go B1 Level-3 callbacks, after every whole-program
            // resolution fact is restored.
            cached_cg.recompute_indirect_calls(files);

            p.next("cpg.incremental.assembly");
            #[cfg(test)]
            let (cached_cg, cached_dfg) = (cached_cg.into_inner(), cached_dfg.into_inner());
            Self::assemble_graph(cached_cg, cached_dfg, files, type_db)
        })
    }

    fn legacy_var_key(loc: &VarLocation, access: VarAccess) -> LegacyVarKey {
        (
            loc.file.clone(),
            loc.function.clone(),
            loc.function_start_line,
            loc.line,
            loc.path.clone(),
            access,
        )
    }

    fn exact_occurrence_language(files: &BTreeMap<String, ParsedFile>, file: &str) -> bool {
        files.get(file).is_some_and(|parsed| {
            matches!(
                parsed.language,
                crate::languages::Language::JavaScript
                    | crate::languages::Language::TypeScript
                    | crate::languages::Language::Tsx
            )
        })
    }

    #[cfg(test)]
    fn exact_var_index_from_graph(graph: &DiGraph<CpgNode, CpgEdge>) -> ExactVarIndex {
        let mut exact = ExactVarIndex::new();
        for idx in graph.node_indices() {
            if let CpgNode::Variable {
                path,
                file,
                function,
                function_start_line,
                line,
                access,
                start_byte,
                end_byte,
            } = &graph[idx]
            {
                if start_byte >= end_byte {
                    continue;
                }
                exact
                    .entry((
                        file.clone(),
                        function.clone(),
                        *function_start_line,
                        *line,
                        path.clone(),
                        *access,
                    ))
                    .or_default()
                    .entry((*start_byte, *end_byte))
                    .or_default()
                    .push(idx);
            }
        }
        exact
    }

    fn materialize_var_location(
        loc: &VarLocation,
        access: VarAccess,
        files: &BTreeMap<String, ParsedFile>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        var_index: &mut VarIndex,
        exact_var_index: &mut ExactVarIndex,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
    ) -> NodeIndex {
        let legacy_key = Self::legacy_var_key(loc, access);
        let (file, function, start_line, ..) = &legacy_key;
        let nonzero = loc.start_byte < loc.end_byte;
        let mut materialize_exact = nonzero && Self::exact_occurrence_language(files, file);
        if !materialize_exact {
            if let Some(existing) = var_index.get(graph, &legacy_key) {
                materialize_exact = nonzero
                    && access == VarAccess::Use
                    && !matches!(&graph[existing], CpgNode::Variable { start_byte, end_byte, .. }
                        if (*start_byte, *end_byte) == (loc.start_byte, loc.end_byte))
                    && files.get(file).is_some_and(|parsed| {
                        let span = loc.start_byte..loc.end_byte;
                        let header = parsed.cpp_template_header_at(function, *start_line, &span);
                        header.is_some()
                    });
                if !materialize_exact {
                    return existing;
                }
            }
        }

        if materialize_exact {
            if let Some(existing) = exact_var_index
                .get(&legacy_key)
                .and_then(|spans| spans.get(&(loc.start_byte, loc.end_byte)))
                .and_then(|nodes| nodes.first())
                .copied()
            {
                var_index.insert_first_wins(graph, existing);
                return existing;
            }
        }

        let idx = graph.add_node(CpgNode::Variable {
            path: loc.path.clone(),
            file: loc.file.clone(),
            function: loc.function.clone(),
            function_start_line: loc.function_start_line,
            line: loc.line,
            access,
            start_byte: loc.start_byte,
            end_byte: loc.end_byte,
        });
        var_index.insert_first_wins(graph, idx);
        if materialize_exact {
            exact_var_index
                .entry(legacy_key)
                .or_default()
                .entry((loc.start_byte, loc.end_byte))
                .or_default()
                .push(idx);
        }
        location_index
            .entry((loc.file.clone(), loc.line))
            .or_default()
            .push(idx);
        idx
    }

    fn validated_exact_nodes(
        exact_var_index: &ExactVarIndex,
        legacy_key: &LegacyVarKey,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Vec<NodeIndex> {
        let mut nodes = BTreeSet::new();
        let Some(spans) = exact_var_index.get(legacy_key) else {
            return Vec::new();
        };
        for (&(start_byte, end_byte), bucket) in spans {
            if start_byte >= end_byte {
                continue;
            }
            for &idx in bucket {
                if matches!(
                    graph.node_weight(idx),
                    Some(CpgNode::Variable {
                        file,
                        function,
                        function_start_line,
                        line,
                        path,
                        access,
                        start_byte: actual_start,
                        end_byte: actual_end,
                    }) if file == &legacy_key.0
                        && function == &legacy_key.1
                        && *function_start_line == legacy_key.2
                        && *line == legacy_key.3
                        && path == &legacy_key.4
                        && *access == legacy_key.5
                        && (*actual_start, *actual_end) == (start_byte, end_byte)
                ) {
                    nodes.insert(idx);
                }
            }
        }
        nodes.into_iter().collect()
    }

    fn dfg_endpoint_node(
        loc: &VarLocation,
        access: VarAccess,
        files: &BTreeMap<String, ParsedFile>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Option<NodeIndex> {
        #[cfg(test)]
        step4_tests::endpoint_probe();
        let key = Self::legacy_var_key(loc, access);
        if loc.start_byte < loc.end_byte && Self::exact_occurrence_language(files, &loc.file) {
            Self::exact_dfg_endpoint_node(loc, access, exact_var_index, graph)
        } else {
            var_index.get(graph, &key)
        }
    }

    fn exact_dfg_endpoint_node(
        loc: &VarLocation,
        access: VarAccess,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Option<NodeIndex> {
        if loc.start_byte >= loc.end_byte {
            return None;
        }
        let key = Self::legacy_var_key(loc, access);
        let matching: Vec<_> = Self::validated_exact_nodes(exact_var_index, &key, graph)
            .into_iter()
            .filter(|&idx| {
                matches!(
                    &graph[idx],
                    CpgNode::Variable { start_byte, end_byte, .. }
                        if (*start_byte, *end_byte) == (loc.start_byte, loc.end_byte)
                )
            })
            .collect();
        (matching.len() == 1).then(|| matching[0])
    }

    /// Assemble a CPG petgraph from pre-built CG and DFG.
    /// Shared by `build_impl` (full build) and `build_incremental` (partial).
    /// Runs Steps 1–9 of graph construction. `package_files`: the whole
    /// repository when `files` is a scoped subset (`go_package_fields`).
    pub(super) fn assemble_graph_in(
        cg: CallGraph,
        mut dfg: DataFlowGraph,
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
        package_files: Option<&BTreeMap<String, ParsedFile>>,
    ) -> Self {
        let mut profile = crate::profile::Stages::new("cpg_assembly", "cpg.init");
        recall_hidden::refuse_func_fields(&mut dfg, files, package_files);
        let ephemeral_owner = cg.owner_ephemeral;
        let mut graph = DiGraph::new();
        let mut func_index: BTreeMap<(String, String, usize), NodeIndex> = BTreeMap::new();
        let mut name_index: BTreeMap<(String, String), Vec<NodeIndex>> = BTreeMap::new();
        let mut var_index = VarIndex::new();
        let mut exact_var_index = ExactVarIndex::new();
        let mut location_index: BTreeMap<(String, usize), Vec<NodeIndex>> = BTreeMap::new();

        profile.next("cpg.step1");
        // --- Step 1: Function nodes ---
        let mut source_indexes = crate::anon_owner::source_index::Step1Sources::new(files);
        let mut function_header_starts = BTreeMap::new();
        for func_ids in cg.functions.values() {
            for fid in func_ids {
                let (start_byte, end_byte) = source_indexes.source_bytes(fid).unwrap_or((0, 0));
                let idx = graph.add_node(CpgNode::Function {
                    name: fid.name.clone(),
                    file: fid.file.clone(),
                    start_line: fid.start_line,
                    end_line: fid.end_line,
                    start_byte,
                    end_byte,
                });
                if let Some(first) = files
                    .get(&fid.file)
                    .and_then(|parsed| parsed.cpp_function_header_start(start_byte, end_byte))
                {
                    function_header_starts.insert(idx.index(), first);
                }
                func_index.insert(
                    crate::anon_owner::owner_key(&fid.file, &fid.name, fid.start_line),
                    idx,
                );
                name_index
                    .entry((fid.file.clone(), fid.name.clone()))
                    .or_default()
                    .push(idx);
                location_index
                    .entry((fid.file.clone(), fid.start_line))
                    .or_default()
                    .push(idx);
            }
        }
        drop(source_indexes);
        for nodes in name_index.values_mut() {
            nodes.sort_by_key(|&n| match &graph[n] {
                CpgNode::Function { start_line, .. } => *start_line,
                _ => usize::MAX,
            });
        }

        profile.next("cpg.steps2_3");
        // --- Steps 2-3: Variable nodes from DFG ---
        for locs in dfg.defs().map(|(_, v)| v) {
            for loc in locs {
                Self::materialize_var_location(
                    loc,
                    VarAccess::Def,
                    files,
                    &mut graph,
                    &mut var_index,
                    &mut exact_var_index,
                    &mut location_index,
                );
            }
        }
        let hidden = Self::materialize_uses(
            &dfg,
            files,
            &mut graph,
            &mut var_index,
            &mut exact_var_index,
            &mut location_index,
        );

        profile.next("cpg.step4");
        let mut dfg_label_stats =
            Self::assemble_step4(&mut dfg, files, &var_index, &exact_var_index, &mut graph);
        let mut hidden_nodes = hidden.node_set();
        let detached = hidden.detach(&mut var_index, &mut exact_var_index);
        let lookup: &VarIndex = &detached;
        let exact_lookup = &exact_var_index;

        profile.next("cpg.step5");
        // These phases mutate only the CPG. Keep a shared borrow of the fixed
        // CallGraph until all three have finished, then release derived state.
        let go_satisfiers = crate::resolution::go::satisfiers::GoSatisfierMemo::new(&cg);
        // --- Step 5: Call edges ---
        for (from, to, w) in Self::collect_step5_edges_with_memo(&go_satisfiers, &func_index) {
            graph.add_edge(from, to, w);
        }

        profile.next("cpg.step5b");
        // --- Step 5b: Interprocedural data flow edges ---
        #[cfg(test)]
        let props_observer = super::props_s2_test_support::observer(files);
        #[cfg(test)]
        if let Some(observer) = &props_observer {
            observer.pre_binding(&graph, lookup, exact_lookup);
        }
        let mut later =
            super::later_reads::Candidates::collect(&go_satisfiers, files, lookup, &mut graph);
        let mut later_flows = Vec::new();
        let mut argument_seeds = Vec::new();
        let mut bare_literal_edges = BTreeSet::new();
        let mut step5b = Self::collect_step5b_edges_with_exact(
            &go_satisfiers,
            lookup,
            exact_lookup,
            &graph,
            files,
            &later,
        );
        let converted = std::mem::take(&mut step5b.converted);
        for flow in step5b.into_flows(
            &mut dfg_label_stats,
            #[cfg(test)]
            props_observer.as_ref(),
        ) {
            #[cfg(test)]
            if let Some(observer) = &props_observer {
                observer.pending(
                    &flow.edge,
                    flow.cross_file_free_single_exact,
                    flow.bare_literal,
                );
            }
            let (from, to, w) = flow.edge;
            if later.contains(from) {
                later_flows.push((from, to, w));
                continue;
            }
            if flow.cross_file_free_single_exact {
                argument_seeds.push(from);
            }
            if let CpgEdge::DataFlow(confidence) = w {
                dfg_label_stats.record_label(confidence);
            }
            let edge = graph.add_edge(from, to, w);
            if flow.bare_literal {
                bare_literal_edges.insert(edge);
            }
        }

        let mut constructor_arguments =
            python_constructor_arguments::collect(&cg, files, lookup, exact_lookup, &graph, &later);
        let keyword_arguments = super::python_keyword_arguments::collect(
            &cg,
            files,
            lookup,
            exact_lookup,
            &graph,
            &later,
        )
        .finish();
        let wrapped_arguments =
            wrapped_arguments::collect(&cg, files, lookup, exact_lookup, &graph).finish();
        let bound = later_flows
            .iter()
            .map(|(from, _, _)| from.index())
            .chain(constructor_arguments.source_indices())
            .chain(keyword_arguments.keys().map(|&(from, _)| from))
            .chain(converted.keys().map(|&(from, _)| from))
            .filter(|&index| later.contains(NodeIndex::new(index)))
            .collect();
        let remap = later.retain_bound(&mut graph, &bound);
        hidden_nodes.extend(later.indices());
        constructor_arguments.remap_sources(&remap);
        // Nothing reads the build-local exact index after argument collection.
        drop(exact_var_index);

        profile.next("cpg.step5c");
        // --- Step 5c: callee-return → exact caller-LHS flow ---
        let (return_flow_stats, go_return_sites) = Self::assemble_step5c_return_flow(
            &go_satisfiers,
            lookup,
            &hidden_nodes,
            &func_index,
            &mut graph,
            &mut location_index,
            files,
        );
        // An inner constructor's binding cannot certify an outer call's RHS.
        constructor_arguments.insert_edges(&mut graph, &mut dfg_label_stats);
        super::python_keyword_arguments::insert_edges(
            keyword_arguments,
            &remap,
            &mut graph,
            &mut dfg_label_stats,
        );
        // Like the keyword edges, these go in after Step 5c, which must not see them.
        super::python_keyword_arguments::insert_edges(
            wrapped_arguments,
            &BTreeMap::new(),
            &mut graph,
            &mut dfg_label_stats,
        );
        // Put the hidden entries back before anything reads `var_index` again.
        drop(detached);
        drop(go_satisfiers);

        // D12 incoming holes do not isolate outgoing E5 paths. After all flow
        // construction, guard the new Defs and bare literal-leaf destinations
        // against paths to cross-file Exact free_single argument edges.
        #[cfg(test)]
        if let Some(observer) = &props_observer {
            observer.guard_input(
                &graph,
                &argument_seeds,
                &bare_literal_edges,
                &dfg_label_stats.dfg_props,
            );
        }
        Self::refuse_new_sources_exposing_free_single_calls(
            &mut graph,
            files,
            argument_seeds,
            bare_literal_edges,
            &mut dfg_label_stats,
            &func_index,
        );

        profile.next("cpg.step6");
        // --- Step 6: Contains edges ---
        let variable_nodes: Vec<_> = graph
            .node_indices()
            .filter(|&idx| matches!(graph[idx], CpgNode::Variable { .. }))
            .collect();
        for var_idx in variable_nodes {
            let CpgNode::Variable {
                file,
                function,
                function_start_line,
                ..
            } = &graph[var_idx]
            else {
                unreachable!();
            };
            if let Some(&func_idx) = func_index.get(&crate::anon_owner::owner_key(
                file,
                function,
                *function_start_line,
            )) {
                graph.add_edge(func_idx, var_idx, CpgEdge::Contains);
            }
        }

        profile.next("cpg.step7");
        // --- Step 7: Statement nodes for CFG ---
        let stmt_index = Self::assemble_step7(files, &mut graph, &mut location_index);

        profile.next("cpg.step8");
        // --- Step 8: ControlFlow edges ---
        for (from, to, w) in Self::collect_step8_edges(&stmt_index, files) {
            graph.add_edge(from, to, w);
        }

        profile.next("cpg.step9");
        // --- Step 9: Virtual dispatch enrichment ---
        if let Some(ref tdb) = type_db {
            let mut virtual_edges: Vec<(NodeIndex, NodeIndex, ResolutionConfidence)> = Vec::new();
            let live_classes = TypeDatabase::collect_live_classes(files);
            // §17: restrict CHA enrichment to type_db-owned (C/C++) functions so a
            // same-named function in another language (e.g. Go `Handle`) can never be
            // minted a cross-language Exact override edge. Sound exact file match on the
            // `RecordInfo.file` set; empty set (records without file info, e.g. synthetic
            // tests) disables the filter rather than excluding everything. NOTE: absolute
            // vs. repo-relative path reconciliation is deferred to PR-2 — exact match is
            // conservative (it can only *drop* edges, never mint a wrong one).
            let owned: BTreeSet<&str> = tdb
                .records
                .values()
                .map(|r| r.file.as_str())
                .filter(|f| !f.is_empty())
                .collect();
            let mut virtual_method_nodes: BTreeMap<String, Vec<(String, NodeIndex)>> =
                BTreeMap::new();
            for record in tdb.records.values() {
                for method_name in record.virtual_methods.keys() {
                    for ((file, name, _start_line), &idx) in &func_index {
                        if name == method_name
                            && (owned.is_empty() || owned.contains(file.as_str()))
                        {
                            virtual_method_nodes
                                .entry(method_name.clone())
                                .or_default()
                                .push((record.name.clone(), idx));
                        }
                    }
                }
            }
            let demoted = super::free_single_cha::demoted_calls(&cg, files, &func_index);
            let mut seeds = demoted.clone();
            for ((caller_file, _name, _start_line), &caller_idx) in &func_index {
                if !owned.is_empty() && !owned.contains(caller_file.as_str()) {
                    continue;
                }
                // EFT: only Exact call edges seed CHA expansion. A NameOnly edge must not
                // launder into freshly minted Exact CHA edges. A demoted #891 hit seeds by its
                // binding grade, as on main, and its override edges report NameOnly.
                let callees = super::free_single_cha::cha_seeds(&graph, caller_idx, &mut seeds);
                for (callee_idx, seed) in callees {
                    if let CpgNode::Function { name, .. } = &graph[callee_idx] {
                        if let Some(override_entries) = virtual_method_nodes.get(name) {
                            for (class_name, override_idx) in override_entries {
                                if *override_idx == callee_idx {
                                    continue;
                                }
                                if !live_classes.is_empty() && !live_classes.contains(class_name) {
                                    continue;
                                }
                                virtual_edges.push((caller_idx, *override_idx, seed));
                            }
                        }
                    }
                }
            }
            // CHA dispatch is type-confirmed = Exact. Guard only on an existing Exact edge
            // (main's grade of a demoted hit's edge too) so a NameOnly pair is upgraded.
            for (from, to, grade) in
                super::free_single_cha::cha_edges(&graph, &virtual_edges, &demoted)
            {
                graph.add_edge(from, to, CpgEdge::Call(grade));
                graph.add_edge(to, from, CpgEdge::Return(grade));
            }
        }

        for nodes in location_index.values_mut() {
            nodes.sort_by_key(|&i| match &graph[i] {
                CpgNode::Variable {
                    start_byte,
                    end_byte,
                    access,
                    ..
                } => (
                    0u8,
                    *start_byte,
                    *end_byte,
                    match access {
                        VarAccess::Def => 0,
                        VarAccess::Use => 1,
                    },
                    i.index(),
                ),
                _ => (1u8, 0, 0, 0, i.index()),
            });
        }

        for (from, to, edge) in later_flows {
            let from = NodeIndex::new(remap[&from.index()]);
            if let CpgEdge::DataFlow(label) = edge {
                dfg_label_stats.record_label(label);
            }
            graph.add_edge(from, to, edge);
        }
        // After the ordinary later flows, whose edges it must see.
        go_argument_forms::insert_edges(converted, &remap, &mut graph, &mut dfg_label_stats);
        let later_reads = later.publish(&mut graph, files, &mut dfg_label_stats);
        let value_feeds = Self::add_value_feeds(files, &mut graph, &location_index);
        profile.next("cpg.direct_results");
        let direct_results =
            super::direct_results::collect(&cg, files, &var_index, &hidden_nodes, &mut graph);

        // Vec doubling leaves up to ~50% slack in node/edge storage that the
        // finished graph never uses.
        graph.shrink_to_fit();

        let cpg = CodePropertyGraph {
            graph,
            func_index,
            function_header_starts,
            name_index,
            var_index,
            location_index,
            call_graph: cg,
            ephemeral_owner,
            dfg,
            type_db,
            return_flow_stats,
            go_return_sites,
            go_return_index: Default::default(),
            constructor_arguments,
            direct_results,
            later_reads,
            dfg_label_stats,
            value_feeds,
        };
        cpg.prepare_go_return_index();
        cpg
    }

    // -----------------------------------------------------------------------
    // CFG construction helpers (Phase 6)
    // -----------------------------------------------------------------------

    /// Collect all statement-level AST nodes within functions and create
    /// `CpgNode::Statement` nodes in the graph.
    pub(crate) fn assemble_step7(
        files: &BTreeMap<String, ParsedFile>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
    ) -> BTreeMap<(String, usize), NodeIndex> {
        use rayon::prelude::*;

        // 1. Ordered files (BTreeMap order — NOT scheduler order).
        let ordered: Vec<(&String, &ParsedFile)> = files.iter().collect();

        // 2. Parallel collect (read-only).
        let per_file: Vec<(&String, Vec<PendingStatement>)> = crate::build_pool::per_item(&ordered)
            .map(|(path, parsed)| {
                let out = statement_calls::collect_file(parsed);
                (*path, out)
            })
            .collect(); // rayon indexed collect is order-preserving => ordered-files order

        // 3. Serial create (the ONLY mutation, in files-order x walk-order).
        let mut stmt_index: BTreeMap<(String, usize), NodeIndex> = BTreeMap::new();
        for (path, stmts) in &per_file {
            for s in stmts {
                let idx = graph.add_node(CpgNode::Statement {
                    file: (*path).clone(),
                    line: s.line,
                    kind: s.kind.clone(),
                    start_byte: s.start_byte,
                    end_byte: s.end_byte,
                });
                stmt_index.insert(((*path).clone(), s.line), idx);
                location_index
                    .entry(((*path).clone(), s.line))
                    .or_default()
                    .push(idx);
            }
        }
        stmt_index
    }

    /// Step 5: Function->Function Call + Return edges. Parallel collect over
    /// ordered caller units (`par_iter`, order-preserving), then serial `add_edge`.
    #[cfg(test)]
    pub(crate) fn collect_step5_edges(
        cg: &CallGraph,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
    ) -> Vec<PendingEdge> {
        Self::collect_step5_edges_with_memo(
            &crate::resolution::go::satisfiers::GoSatisfierMemo::new(cg),
            func_index,
        )
    }

    fn collect_step5_edges_with_memo(
        go_satisfiers: &crate::resolution::go::satisfiers::GoSatisfierMemo<'_>,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
    ) -> Vec<PendingEdge> {
        use rayon::prelude::*;
        #[cfg(test)]
        go_satisfiers.set_phase(0);
        let cg = go_satisfiers.graph();
        let ordered: Vec<_> = cg.calls.iter().collect();
        crate::build_pool::per_item(&ordered)
            .map(|(caller_id, sites)| {
                Self::step5_edges_for_caller(caller_id, sites, go_satisfiers, func_index)
            })
            .collect::<Vec<Vec<PendingEdge>>>()
            .into_iter()
            .flatten()
            .collect()
    }

    /// The per-caller Step-5 emission - verbatim semantics of the original inline
    /// loop (caller-skip on `func_index` miss; Call then Return per resolved callee).
    fn step5_edges_for_caller(
        caller_id: &FunctionId,
        sites: &BTreeSet<CallSite>,
        cg: &crate::resolution::go::satisfiers::GoSatisfierMemo<'_>,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
    ) -> Vec<PendingEdge> {
        let mut out: Vec<PendingEdge> = Vec::new();
        let caller_key = (
            caller_id.file.clone(),
            caller_id.name.clone(),
            caller_id.start_line,
        );
        let caller_idx = match func_index.get(&caller_key) {
            Some(&idx) => idx,
            None => return out,
        };
        for site in sites {
            // S3: Exact + NameOnly included; drops excluded. The edges carry the reported
            // grade (#891), like the reference's public resolution.
            for resolved in cg.resolve_site_execution(site) {
                let callee_id = resolved.target;
                let callee_key = (
                    callee_id.file.clone(),
                    callee_id.name.clone(),
                    callee_id.start_line,
                );
                if let Some(&callee_idx) = func_index.get(&callee_key) {
                    let grade = cg.graph().reported_confidence(site, &resolved);
                    out.push((caller_idx, callee_idx, CpgEdge::Call(grade)));
                    out.push((callee_idx, caller_idx, CpgEdge::Return(grade)));
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn collect_step5_edges_reference(
        cg: &CallGraph,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
    ) -> Vec<PendingEdge> {
        let mut out: Vec<PendingEdge> = Vec::new();
        for (caller_id, sites) in &cg.calls {
            let caller_key = (
                caller_id.file.clone(),
                caller_id.name.clone(),
                caller_id.start_line,
            );
            let caller_idx = match func_index.get(&caller_key) {
                Some(&idx) => idx,
                None => continue,
            };
            for site in sites {
                // S3: Exact + NameOnly included; drops excluded.
                for resolved in cg.resolve_call_site(site) {
                    let callee_id = resolved.target;
                    let callee_key = (
                        callee_id.file.clone(),
                        callee_id.name.clone(),
                        callee_id.start_line,
                    );
                    if let Some(&callee_idx) = func_index.get(&callee_key) {
                        out.push((caller_idx, callee_idx, CpgEdge::Call(resolved.confidence)));
                        out.push((callee_idx, caller_idx, CpgEdge::Return(resolved.confidence)));
                    }
                }
            }
        }
        out
    }

    /// Step 5b: interprocedural arg->param DataFlow edges. Parallel collect
    /// over ordered caller units (`par_iter`, order-preserving), then serial
    /// `add_edge`. Prewarms each file's `call_args` OnceLock first so the
    /// parallel collect reads an initialized, deterministic index.
    #[cfg(test)]
    pub(crate) fn collect_step5b_edges(
        cg: &CallGraph,
        var_index: &VarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PendingEdge> {
        let exact_var_index = Self::exact_var_index_from_graph(graph);
        Self::collect_step5b_edges_with_exact(
            &crate::resolution::go::satisfiers::GoSatisfierMemo::new(cg),
            var_index,
            &exact_var_index,
            graph,
            files,
            &Default::default(),
        )
        .flows
        .into_iter()
        .map(|flow| flow.edge)
        .collect()
    }

    fn collect_step5b_edges_with_exact(
        go_satisfiers: &crate::resolution::go::satisfiers::GoSatisfierMemo<'_>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
        files: &BTreeMap<String, ParsedFile>,
        later: &super::later_reads::Candidates<'_>,
    ) -> props_binding::Step5bOutput {
        use rayon::prelude::*;
        let cg = go_satisfiers.graph();
        #[cfg(test)]
        go_satisfiers.set_phase(1);
        #[cfg(test)]
        if callee_legacy::enabled() {
            return callee_legacy::collect(cg, var_index, exact_var_index, graph, files, later);
        }
        #[cfg(test)]
        if step5b_reference::enabled() {
            return Self::collect_step5b_flows_reference(
                cg,
                var_index,
                exact_var_index,
                graph,
                files,
                later,
            );
        }
        let shared_params = ParamCache::new(files);

        crate::build_pool::per_item(files.iter().collect::<Vec<_>>()).for_each(|(_, p)| {
            let _ = p.call_args_index();
        });
        let ordered: Vec<_> = cg.calls.iter().collect();
        crate::build_pool::per_item(&ordered)
            .map(|(caller_id, sites)| {
                Self::step5b_edges_for_caller_with_exact(
                    caller_id,
                    sites,
                    go_satisfiers,
                    var_index,
                    exact_var_index,
                    graph,
                    &shared_params,
                    spread_args::for_call,
                    later,
                )
            })
            .collect::<Vec<_>>()
            .into_iter()
            .fold(
                props_binding::Step5bOutput::default(),
                |mut output, caller| {
                    output.merge(caller);
                    output
                },
            )
    }

    /// Per-caller Step-5b emission with shared immutable parameter coordinates.
    /// Argument binding keeps the field path and base fallback.
    #[cfg(test)]
    fn step5b_edges_for_caller(
        caller_id: &FunctionId,
        sites: &BTreeSet<CallSite>,
        cg: &CallGraph,
        var_index: &VarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PendingEdge> {
        let exact_var_index = Self::exact_var_index_from_graph(graph);
        Self::step5b_edges_for_caller_with_exact(
            caller_id,
            sites,
            cg,
            var_index,
            &exact_var_index,
            graph,
            &ParamCache::new(files),
            spread_args::for_call,
            &Default::default(),
        )
        .flows
        .into_iter()
        .map(|flow| flow.edge)
        .collect()
    }

    fn step5b_edges_for_caller_with_exact(
        caller_id: &FunctionId,
        sites: &BTreeSet<CallSite>,
        cg: &impl crate::resolution::go::satisfiers::CpgCallResolver,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
        shared_params: &ParamCache<'_>,
        read_arguments: impl Fn(
            &ParsedFile,
            &CallSite,
        ) -> (Vec<spread_args::Argument>, spread_args::Offsets),
        later: &super::later_reads::Candidates<'_>,
    ) -> props_binding::Step5bOutput {
        let files = shared_params.files;
        let mut output = props_binding::Step5bOutput::default();
        let Some(caller_parsed) = files.get(&caller_id.file) else {
            return output;
        };
        let mut param_cache: BTreeMap<(FunctionId, Option<usize>), callee_params::FactCell> =
            BTreeMap::new();
        let trace_bare = bare_param_admission::trace_enabled();
        let trace_builtin = builtin_callbacks::diagnostic::enabled();
        let jsx = jsx_props::Collector::new(cg, caller_parsed, graph, var_index, exact_var_index);
        for site in sites {
            if let Some(parsed) = files.get(&caller_id.file) {
                builtin_callbacks::collect(
                    &mut output.flows,
                    site,
                    caller_id,
                    parsed,
                    var_index,
                    exact_var_index,
                    graph,
                    trace_builtin,
                );
            }
            let Some(resolved_site) = jsx.resolve_site(
                site,
                &mut output,
                jsx_props::Patterns::Cached(shared_params),
            ) else {
                continue;
            };
            let exact_singleton = object_literal_args::exact_singleton(&resolved_site);
            let mut traced = trace_bare.then(bare_param_admission::TraceKeys::default);
            let mut call_args = None;
            let literals = object_literal_args::inventory(
                caller_parsed,
                site,
                &mut call_args,
                &read_arguments,
                &resolved_site,
                files,
                &mut output.props,
            );
            for resolved in resolved_site {
                // P3 (F1): R6MultiOwnerCandidate is an unverified, capped NameOnly
                // maybe-edge (nav-only). DataFlow carries no confidence/kind and
                // taint consumes it directly, so wiring an arg->param edge here
                // would leak taint into an unconfirmed owner. The Call/Return CPG
                // edges (Step 5) are untouched — nav still sees the candidate.
                if resolved.kind == ResolutionKind::R6MultiOwnerCandidate {
                    continue;
                }
                let callee_id = resolved.target;
                let cross_file_free_single_exact = resolved.kind == ResolutionKind::FreeSingle
                    && resolved.confidence == ResolutionConfidence::Exact
                    && callee_id.file != caller_id.file;
                let (args, offsets) =
                    call_args.get_or_insert_with(|| read_arguments(caller_parsed, site));
                if args.is_empty() {
                    continue;
                }
                let callee_parsed = match files.get(&callee_id.file) {
                    Some(p) => p,
                    None => continue,
                };
                let receiver = cg.call_graph().python_class_method_offset(site, callee_id);
                let cell = param_cache
                    .entry((callee_id.clone(), receiver))
                    .or_insert_with(|| {
                        shared_params.get(callee_id, callee_parsed, var_index, graph, receiver)
                    });
                let param_nodes = callee_params::admit_anonymous_slots(
                    callee_id,
                    resolved.kind,
                    cell.get()
                        .expect("initialized parameter facts")
                        .as_deref()
                        .unwrap_or_default(),
                    |target| target.bare.is_some(),
                );
                let inputs = object_literal_args::SiteInputs {
                    #[cfg(test)]
                    call_bytes: (site.start_byte, site.end_byte),
                    caller_id,
                    caller_parsed,
                    callee_parsed,
                    args,
                    var_index,
                    exact_var_index,
                    graph,
                    cross_file_free_single_exact,
                };
                let bare = param_nodes
                    .first()
                    .and_then(Option::as_ref)
                    .and_then(|t| t.bare);
                let admission = bare_param_admission::Admission::new(
                    bare,
                    site,
                    cg.call_graph(),
                    &resolved,
                    exact_singleton,
                    cross_file_free_single_exact,
                );
                if let Some(traced) = &mut traced {
                    admission.report(traced, site, &resolved, bare);
                }
                object_literal_args::collect(
                    &mut output,
                    &literals,
                    &inputs,
                    site,
                    cg,
                    callee_id,
                    param_nodes,
                    &admission,
                    |target| target.bare,
                    |target| target.resolve(var_index, graph),
                    || shared_params.patterns(callee_id, callee_parsed, exact_var_index, graph),
                    |cell| cell.get().and_then(Option::as_ref),
                    |target| target.resolve(exact_var_index, graph),
                );
                for ((arg_text, arg_span), slot) in args.iter().zip(&offsets.slot) {
                    let Some((slot, param_target)) = slot.and_then(|slot| {
                        param_nodes
                            .get(slot)
                            .and_then(Option::as_ref)
                            .filter(|target| admission.ordinary(target.bare))
                            .map(|target| (slot, target))
                    }) else {
                        continue;
                    };
                    let mut arg_idxs = Self::argument_nodes(
                        caller_id,
                        caller_parsed,
                        arg_text,
                        arg_span,
                        var_index,
                        exact_var_index,
                        graph,
                    );
                    if arg_idxs.is_empty() {
                        arg_idxs.extend(later.lookup(site, arg_span));
                    }
                    if param_target.field_only {
                        go_field_only::admit(
                            &mut arg_idxs,
                            &inputs,
                            exact_singleton,
                            arg_span,
                            later,
                        );
                    }
                    if let Some(to) = param_target.resolve(var_index, graph) {
                        for from in arg_idxs {
                            if super::s1_trace::enabled() {
                                super::s1_trace::argument(graph, site, arg_span, slot, from, to);
                            }
                            output.flows.push(PendingArgumentFlow {
                                edge: (
                                    from,
                                    to,
                                    CpgEdge::DataFlow(FlowConfidence::from(resolved.confidence)),
                                ),
                                cross_file_free_single_exact,
                                bare_literal: false,
                            });
                        }
                    }
                }
                go_argument_forms::collect(
                    &mut output.converted,
                    &inputs,
                    site,
                    &offsets.slot,
                    FlowConfidence::from(resolved.confidence),
                    exact_singleton,
                    |slot| {
                        let target = param_nodes.get(slot)?.as_ref()?;
                        Some((target.resolve(var_index, graph)?, target.field_only))
                    },
                    || {
                        let rest =
                            shared_params.rest(callee_id, callee_parsed, var_index, graph)?;
                        Some((rest.0, rest.1.resolve(var_index, graph)?))
                    },
                    later,
                );
                if !rest_params::admitted(
                    &inputs,
                    site,
                    cg.call_graph(),
                    &resolved,
                    exact_singleton,
                ) {
                    continue;
                }
                let Some((offset, to)) = shared_params
                    .rest(callee_id, callee_parsed, var_index, graph)
                    .and_then(|(offset, target)| Some((offset, target.resolve(var_index, graph)?)))
                else {
                    continue;
                };
                rest_params::collect(
                    &mut output.flows,
                    &inputs,
                    (offset, to),
                    offsets,
                    resolved.confidence.into(),
                );
            }
        }
        output
    }

    /// Step 8: statement->statement ControlFlow edges. Parallel collect over
    /// ordered file units (`par_iter`, order-preserving), then serial `add_edge`.
    pub(crate) fn collect_step8_edges(
        stmt_index: &BTreeMap<(String, usize), NodeIndex>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PendingEdge> {
        use rayon::prelude::*;

        let ordered: Vec<(&String, &ParsedFile)> = files.iter().collect();
        crate::build_pool::per_item(&ordered)
            .map(|(_path, parsed)| {
                let mut out: Vec<PendingEdge> = Vec::new();
                for edge in cfg::build_cfg_edges(parsed) {
                    let from_idx = stmt_index.get(&(edge.file.clone(), edge.from_line));
                    let to_idx = stmt_index.get(&(edge.file.clone(), edge.to_line));
                    if let (Some(&from), Some(&to)) = (from_idx, to_idx) {
                        out.push((from, to, CpgEdge::ControlFlow));
                    }
                }
                out
            })
            .collect::<Vec<Vec<PendingEdge>>>()
            .into_iter()
            .flatten()
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn collect_step8_edges_reference(
        stmt_index: &BTreeMap<(String, usize), NodeIndex>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PendingEdge> {
        let mut out: Vec<PendingEdge> = Vec::new();
        for (_path, parsed) in files {
            let cfg_edges = cfg::build_cfg_edges(parsed);
            for edge in cfg_edges {
                let from_idx = stmt_index.get(&(edge.file.clone(), edge.from_line));
                let to_idx = stmt_index.get(&(edge.file.clone(), edge.to_line));
                if let (Some(&from), Some(&to)) = (from_idx, to_idx) {
                    out.push((from, to, CpgEdge::ControlFlow));
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn assemble_step7_reference(
        files: &BTreeMap<String, ParsedFile>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
    ) -> BTreeMap<(String, usize), NodeIndex> {
        let mut stmt_index: BTreeMap<(String, usize), NodeIndex> = BTreeMap::new();
        for (path, parsed) in files {
            let root = parsed.tree.root_node();
            let func_types = parsed.language.function_node_types();
            Self::collect_function_statements(
                root,
                &func_types,
                parsed,
                path,
                graph,
                &mut stmt_index,
                location_index,
            );
        }
        stmt_index
    }

    #[cfg(test)]
    fn collect_function_statements(
        node: tree_sitter::Node<'_>,
        func_types: &[&str],
        parsed: &ParsedFile,
        file: &str,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        stmt_index: &mut BTreeMap<(String, usize), NodeIndex>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
    ) {
        if func_types.contains(&node.kind()) {
            let stmts = parsed.statement_spans_in_function(&node);
            for stmt in stmts {
                let line = stmt.line;
                let key = (file.to_string(), line);
                if stmt_index.contains_key(&key) {
                    continue;
                }
                let kind = Self::classify_stmt_kind(&stmt.kind, parsed, line);
                let idx = graph.add_node(CpgNode::Statement {
                    file: file.to_string(),
                    line,
                    kind,
                    start_byte: stmt.start_byte,
                    end_byte: stmt.end_byte,
                });
                stmt_index.insert(key.clone(), idx);
                location_index.entry(key).or_default().push(idx);
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            Self::collect_function_statements(
                child,
                func_types,
                parsed,
                file,
                graph,
                stmt_index,
                location_index,
            );
        }
    }

    // Frozen pre-batch classifier for identity tests.
    #[cfg(test)]
    /// Classify a tree-sitter node kind string into a `StmtKind`.
    fn classify_stmt_kind(kind_str: &str, parsed: &ParsedFile, line: usize) -> StmtKind {
        if parsed.language.is_return_node(kind_str) {
            return StmtKind::Return;
        }
        if kind_str == "goto_statement" {
            // Extract target label
            let target = Self::extract_goto_target(parsed, line);
            return StmtKind::Goto {
                target: target.unwrap_or_default(),
            };
        }
        if kind_str == "labeled_statement" {
            let name = Self::extract_label_name(parsed, line);
            return StmtKind::Label {
                name: name.unwrap_or_default(),
            };
        }
        if parsed.language.is_loop_node(kind_str) {
            return StmtKind::Loop;
        }
        if parsed.language.is_control_flow_node(kind_str) {
            return StmtKind::Branch;
        }
        if parsed.language.is_assignment_node(kind_str) {
            return StmtKind::Assignment;
        }
        if parsed.language.is_declaration_node(kind_str) {
            return StmtKind::Declaration;
        }
        if parsed.language.is_call_node(kind_str) || kind_str == "expression_statement" {
            // expression_statement often wraps a call
            let calls = parsed.call_names_on_lines(&[line]);
            if let Some(names) = calls.get(&line) {
                if let Some(callee) = names.first() {
                    return StmtKind::Call {
                        callee: callee.clone(),
                    };
                }
            }
        }
        StmtKind::Other
    }

    fn extract_goto_target(parsed: &ParsedFile, line: usize) -> Option<String> {
        let root = parsed.tree.root_node();
        Self::find_goto_at_line(root, parsed, line)
    }

    fn find_goto_at_line(
        node: tree_sitter::Node<'_>,
        parsed: &ParsedFile,
        line: usize,
    ) -> Option<String> {
        if node.kind() == "goto_statement" && node.start_position().row + 1 == line {
            if let Some(label) = node.child_by_field_name("label") {
                return Some(parsed.node_text(&label).to_string());
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(found) = Self::find_goto_at_line(child, parsed, line) {
                return Some(found);
            }
        }
        None
    }

    fn extract_label_name(parsed: &ParsedFile, line: usize) -> Option<String> {
        let root = parsed.tree.root_node();
        Self::find_label_at_line(root, parsed, line)
    }

    fn find_label_at_line(
        node: tree_sitter::Node<'_>,
        parsed: &ParsedFile,
        line: usize,
    ) -> Option<String> {
        if node.kind() == "labeled_statement" && node.start_position().row + 1 == line {
            if let Some(label) = node.child_by_field_name("label") {
                return Some(parsed.node_text(&label).to_string());
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(found) = Self::find_label_at_line(child, parsed, line) {
                return Some(found);
            }
        }
        None
    }
}

#[cfg(test)]
mod dfg_label_stats_tests {
    use super::{DataFlowGraph, DfgLabelStats};
    use crate::cpg::RdFileStats;

    #[test]
    fn rd_function_counters_sum_across_files_and_keep_zero_as_the_edge_case() {
        let mut empty = DfgLabelStats::default();
        empty.record_rd_stats(&DataFlowGraph::empty());
        assert_eq!(empty.dfg_rd_functions_over_cap, 0);
        assert_eq!(empty.dfg_rd_functions_without_cfg, 0);

        let mut first = RdFileStats::default();
        first.record_over_cap("large".to_string(), 1);
        first.record_without_cfg("opaque".to_string(), 20);
        let mut second = RdFileStats::default();
        second.record_without_cfg("generated".to_string(), 8);

        let mut dfg = DataFlowGraph::empty();
        dfg.rd_function_stats_mut()
            .insert("a.py".to_string(), first);
        dfg.rd_function_stats_mut()
            .insert("b.py".to_string(), second);

        let mut stats = DfgLabelStats::default();
        stats.record_rd_stats(&dfg);
        assert_eq!(stats.dfg_rd_functions_over_cap, 1);
        assert_eq!(stats.dfg_rd_functions_without_cfg, 2);
    }
}
