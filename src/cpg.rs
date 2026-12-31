//! Code Property Graph — unified graph merging AST, DFG, call graph, and (future) CFG.
//!
//! Built on `petgraph`, this module provides:
//! - **Schema types:** `CpgNode`, `CpgEdge` — node and edge types for the unified graph
//! - **Builder:** `CodePropertyGraph::build()` — constructs the graph from parsed files
//! - **Query methods:** edge-filtered reachability, SCC, shortest paths, subgraph views
//!
//! Algorithms can query the CPG instead of separately accessing `DataFlowGraph`,
//! `CallGraph`, and `ast.rs`. Edge-filtered traversals let each algorithm select
//! which relationship types to follow.
//!
//! See `docs/features/cpg/architecture.md` for the full design.
//!
//! This module is a façade: its implementation lives in the `src/cpg/`
//! submodules (`context`, `types`, `build`, `query`, `cfg_queries`). The
//! `pub use` re-exports below preserve the original `crate::cpg::*` API surface.

#[cfg(test)]
pub(crate) mod anon_guard_tests;
#[cfg(test)]
mod asserted_member_tests;
pub(crate) mod binding_facts;
#[cfg(test)]
mod go_field_local_walk_tests;
#[cfg(test)]
mod go_promoted_walk_tests;
#[cfg(test)]
mod go_spread_argument_tests;
pub(crate) use build::spread_args::dense_array_length;
#[cfg(test)]
mod bare_arrow_cross_file_tests;
mod build;
mod go_argument_values;
pub(crate) mod later_reads;
#[cfg(test)]
mod later_reads_tests;
pub(crate) use build::python_constructor_arguments::Bindings as ConstructorArgumentBindings;
#[cfg(test)]
mod callback_identity_tests;
#[cfg(test)]
pub(crate) mod census_label_tests;
mod certain_routes;
mod cfg_queries;
mod closure_reads;
mod context;
#[cfg(test)]
mod d3_authority_tests;
#[cfg(test)]
mod d3_label_tests;
#[cfg(test)]
mod deferred_read_tests;
#[cfg(test)]
mod dfg_missing_label_tests;
#[cfg(test)]
#[path = "cpg_cache/dfg_observation.rs"]
pub(crate) mod dfg_observation;
#[cfg(test)]
mod direct_result_tests;
mod direct_results;
mod entry_scope;
#[cfg(test)]
mod exact_parameter_binding_tests;
#[cfg(test)]
pub(crate) mod fallback_lifetime_tests;
pub(crate) mod react_state;
pub(crate) use direct_results::DirectResults;
mod flow_confidence;
mod flow_evidence;
mod free_single_cha;
#[cfg(test)]
mod free_single_label_tests;
#[cfg(test)]
mod go_argument_cache_tests;
#[cfg(test)]
mod go_argument_values_tests;
#[cfg(test)]
mod go_collection_value_tests;
#[cfg(test)]
mod go_element_value_tests;
#[cfg(test)]
mod go_foreign_embed_value_tests;
mod go_loop_cycles;
mod go_package_fields;
#[cfg(test)]
mod go_promoted_field_value_tests;
#[cfg(test)]
mod go_promoted_result_value_tests;
#[cfg(test)]
mod inert_default_parameter_tests;
#[cfg(test)]
mod js_cfg_797_784_label_tests;
#[cfg(test)]
mod js_loop_exit_cert_label_tests;
#[cfg(test)]
mod js_loop_exit_kill_label_tests;
#[cfg(test)]
mod js_loop_exit_route_label_tests;
#[cfg(test)]
mod js_param_defs_tests;
#[cfg(test)]
mod js_single_statement_tests;
#[cfg(test)]
mod jsx_props_replay;
#[cfg(test)]
mod loop_header_def_tests;
#[cfg(test)]
mod loop_plan_cache_tests;
#[cfg(test)]
mod member_only_param_leftflow_tests;
#[cfg(test)]
mod member_only_param_r1_tests;
#[cfg(test)]
mod member_only_param_r2_tests;
#[cfg(test)]
mod member_only_param_tests;
#[cfg(test)]
mod multiline_call_arg_parity_tests;
#[cfg(test)]
mod multiline_call_arg_tests;
#[cfg(test)]
mod object_literal_arg_r1_tests;
#[cfg(test)]
mod object_literal_arg_r2_tests;
#[cfg(test)]
mod object_literal_arg_tests;
#[cfg(test)]
mod optional_parameter_tests;
#[cfg(test)]
mod param_binding_builtin_tests;
#[cfg(test)]
mod param_binding_matrix_tests;
#[cfg(test)]
mod parameter_property_tests;
#[cfg(test)]
mod parameter_slots_parity_tests;
#[cfg(test)]
pub(crate) mod props_alias_tests;
#[cfg(test)]
mod props_generated_tests;
#[cfg(test)]
mod props_matrix_tests;
#[cfg(test)]
mod props_s2_coverage_tests;
#[cfg(test)]
mod props_s2_generated_tests;
#[cfg(test)]
mod props_s2_matrix_evidence;
#[cfg(test)]
mod props_s2_matrix_evidence_tests;
#[cfg(test)]
mod props_s2_pending_tests;
#[cfg(test)]
mod props_s2_refusal_tests;
#[cfg(test)]
mod props_s2_selected_tests;
#[cfg(test)]
mod props_s2_test_support;
#[cfg(test)]
mod props_s3_certificate_tests;
#[cfg(test)]
mod props_s3_coverage_tests;
#[cfg(test)]
mod props_s3_evidence_tests;
#[cfg(test)]
mod props_s3_generated_tests;
#[cfg(test)]
mod props_s3_replay_tests;
#[cfg(test)]
mod props_s3_selected_tests;
#[cfg(test)]
mod py_single_statement_tests;
pub mod query;
mod reaching;
#[cfg(test)]
mod recorded_kill_tests;
#[cfg(test)]
mod required_parameter_tests;
mod review_reach;
pub use crate::cfg::exits::ExitWalk;
#[cfg(test)]
mod cpp_header_build_tests;
#[cfg(test)]
mod cpp_member_call_tests;
#[cfg(test)]
mod cpp_operator_body_tests;
#[cfg(test)]
mod cpp_overload_build_tests;
mod element_store_edges;
pub(crate) mod go_returns;
#[cfg(test)]
mod js_field_class_cache_tests;
#[cfg(test)]
mod python_constructor_argument_tests;
#[cfg(test)]
mod python_keyword_argument_tests;
mod python_keyword_arguments;
#[cfg(test)]
mod python_super_call_build_tests;
#[cfg(test)]
mod python_super_call_tests;
pub(crate) mod s1_trace;
#[cfg(test)]
mod s1_trace_tests;
#[cfg(test)]
mod s1c_label_tests;
#[cfg(test)]
mod s1d_label_tests;
#[cfg(test)]
mod statement_calls_tests;
#[cfg(test)]
mod super_call_build_tests;
mod taint_policy;
#[cfg(test)]
mod taint_policy_adapter_tests;
#[cfg(test)]
mod taint_policy_return_parity_tests;
#[cfg(test)]
mod taint_policy_return_tests;
#[cfg(test)]
mod taint_policy_tests;
#[cfg(test)]
mod tests;
mod trace;
#[cfg(test)]
mod trace_call_cache_tests;
mod trace_cuts;
mod trace_descent;
#[cfg(test)]
mod trace_descent_tests;
mod trace_feeds;
mod trace_frames;
#[cfg(test)]
mod trace_frames_cov_tests;
#[cfg(test)]
mod trace_frames_fallback_tests;
#[cfg(test)]
mod trace_frames_o1_tests;
#[cfg(test)]
mod trace_frames_rows_tests;
#[cfg(test)]
mod trace_frames_rule_tests;
#[cfg(test)]
mod trace_frames_tests;
#[cfg(test)]
mod trace_pair_sites_tests;
mod trace_proofs;
#[cfg(test)]
mod trace_proofs_tests;
#[cfg(test)]
mod trace_proofs_walk_tests;
mod trace_vetoes;
mod trace_walk;
mod types;
mod value_feed;
pub(crate) mod var_index;
mod walk_proofs;
#[cfg(test)]
mod walk_proofs_cover2_tests;
#[cfg(test)]
mod walk_proofs_cover3_tests;
#[cfg(test)]
mod walk_proofs_cover_tests;
#[cfg(test)]
mod walk_proofs_dispatch_tests;
#[cfg(test)]
mod walk_proofs_fold1_cfg_tests;
#[cfg(test)]
mod walk_proofs_fold1_tests;
#[cfg(test)]
mod walk_proofs_fold2_tests;
#[cfg(test)]
mod walk_proofs_golden_tests;
#[cfg(test)]
mod walk_proofs_limits_tests;
#[cfg(test)]
mod walk_proofs_return_flow_tests;
#[cfg(test)]
mod walk_proofs_return_input_leftovers_tests;
#[cfg(test)]
mod walk_proofs_return_input_r2_tests;
#[cfg(test)]
mod walk_proofs_return_input_tests;
#[cfg(test)]
mod walk_proofs_slot_cover_tests;
#[cfg(test)]
mod walk_proofs_slot_destructure_tests;
#[cfg(test)]
mod walk_proofs_slot_fold1_tests;
#[cfg(test)]
mod walk_proofs_slot_fold2_tests;
#[cfg(test)]
mod walk_proofs_slot_fold3_tests;
#[cfg(test)]
mod walk_proofs_slot_fold3b_tests;
#[cfg(test)]
mod walk_proofs_slot_fold4_tests;
#[cfg(test)]
mod walk_proofs_slot_fold5_tests;
#[cfg(test)]
mod walk_proofs_slot_fold6_tests;
#[cfg(test)]
mod walk_proofs_slot_python_tests;
#[cfg(test)]
mod walk_proofs_slot_rest_tests;
#[cfg(test)]
mod walk_proofs_slot_tests;
#[cfg(test)]
mod walk_proofs_slot_unit_tests;
#[cfg(test)]
mod walk_proofs_tests;
#[cfg(test)]
mod walk_proofs_version_tests;
#[cfg(test)]
mod wrapped_argument_tests;

// Items the test module reaches via `use super::*;`. On the original
// single-file module these were ordinary top-of-file imports; re-export them
// here so the moved (verbatim) test module keeps compiling.
#[cfg(test)]
use crate::access_path::AccessPath;
#[cfg(test)]
use std::collections::{BTreeMap, BTreeSet};

pub use build::{CodePropertyGraph, DfgLabelStats, ReturnFlowStats};
pub use context::{CpgContext, CpgScope};
pub use flow_confidence::{FlowConfidence, FlowDoubt};
/// Shared walk evidence for the review crate.
#[doc(hidden)]
pub use flow_evidence::{FlowEvidence, FlowWitness};
#[cfg(test)]
pub(crate) use reaching::element_recall::without_publication as without_element_recall;
pub use reaching::element_recall::ElementLedger;
pub(crate) use reaching::element_recall::{FileTrace as ElementTrace, Final as ElementFinal};
pub(crate) use reaching::js_trace::FileTrace as JsCfgTrace;
pub use reaching::RdFileStats;
pub(crate) use reaching::{ReceiverEdge, ReceiverKey};
mod recall_telemetry;
#[cfg(test)]
pub(crate) use reaching::loop_plan_tests;
#[cfg(test)]
pub(crate) use reaching::with_recall_cap;
#[cfg(test)]
pub(crate) use reaching::without_go_literal_writes;
#[cfg(test)]
pub(crate) use reaching::without_go_operands;
pub(crate) use reaching::{
    census_def_cap_overflow, pattern_one_node_refusal, placed_lines,
    reaching_definitions_with_exact, record_go_recall_skip, unavailable_before_edges, DefId,
    DefSite, FileCfgEdgeIndex, RdOutcome, RdUnavailable,
};
#[cfg(test)]
pub(crate) use reaching::{with_availability_limits, RD_MAX_DEFS, RD_MAX_LINES};
pub use taint_policy::{CrossingCeiling, TaintCrossingPolicy};
pub use trace::{
    BoundaryKind, OrderingDecision, OrderingUnavailableReason, OrderingWarning, Relation,
    ReturnFlowMode, SameLineOrderView, Trace,
};
pub use trace_cuts::{BoundaryEdge, CrossingSite, TraceCut};
pub use trace_descent::LossReason;
pub use trace_feeds::AddedReach;
pub use types::{CpgEdge, CpgNode, StmtKind, VarAccess};
