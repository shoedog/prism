//! # Prism
//!
//! Code Property Graph (CPG) engine and 30 code slicing algorithms for defect-focused
//! automated code review and whole-repo structural navigation.
//!
//! ## Paper Algorithms (arXiv:2505.17928)
//!
//! - **OriginalDiff**: Raw diff lines only (baseline)
//! - **ParentFunction**: Entire enclosing function of each diff line
//! - **LeftFlow**: Backward data-flow from L-values on diff lines
//! - **FullFlow**: LeftFlow + forward tracing from R-values
//!
//! ## Established Taxonomy (Section 4)
//!
//! - **ThinSlice**: Data deps only, no control flow context
//! - **BarrierSlice**: Interprocedural with depth/boundary controls
//! - **Chop**: All paths between source and sink
//! - **Taint**: Forward trace of untrusted values
//! - **RelevantSlice**: Backward + alternate branch paths
//! - **ConditionedSlice**: Slice under a value assumption
//! - **DeltaSlice**: Behavioral diff between program versions
//!
//! ## Theoretical Extensions (Section 5)
//!
//! - **SpiralSlice**: Adaptive-depth concentric rings
//! - **CircularSlice**: Data flow cycle detection
//! - **QuantumSlice**: Concurrent state enumeration
//! - **HorizontalSlice**: Peer pattern consistency
//! - **VerticalSlice**: End-to-end feature path
//! - **AngleSlice**: Cross-cutting concern trace
//! - **ThreeDSlice**: Temporal-structural risk integration
//!
//! ## Novel Extensions
//!
//! - **AbsenceSlice**: Missing counterparts (open/close, lock/unlock)
//! - **ResonanceSlice**: Co-change coupling from git history
//! - **SymmetrySlice**: Broken symmetric pairs (serialize/deserialize)
//! - **GradientSlice**: Continuous relevance scoring with distance decay
//! - **ProvenanceSlice**: Data origin classification
//! - **PhantomSlice**: Recently deleted code dependencies
//! - **MembraneSlice**: Cross-file API caller impact
//! - **EchoSlice**: Downstream callers missing error/null handling
//! - **ContractSlice**: Implicit precondition/postcondition violation detection
//! - **PeerConsistencySlice**: Sibling-function NULL-guard divergence (C/C++)
//! - **CallbackDispatcherSlice**: Struct function-pointer dispatch resolution
//! - **PrimitiveSlice**: Security-primitive fingerprints

// P7: `navigation::queries::call_stats`'s `serde_json::json!({...})` literal grew
// past the default macro recursion limit (128) with the new property-access
// telemetry keys (three more object entries alongside P5's Go func-value
// counters). Bump rather than restructure the call-stats literal.
#![recursion_limit = "256"]

pub mod access_path;
pub mod anon_owner;
#[cfg_attr(not(test), allow(dead_code))] // S3a1a: syntax only; S3a1b attaches it.
pub(crate) mod anonymous;
pub mod api;
pub mod ast;
pub mod build_pool;
pub mod call_graph;
pub mod cfg;
pub mod cpg;
pub mod cpg_cache;
pub mod data_flow;
pub mod diff;
#[allow(dead_code)] // Retain private full/subset audit seams beside selected activation.
mod executable_owner;
pub mod finding_confidence;
pub mod framework_entries;
pub mod frameworks;
#[path = "ast/js_write_census.rs"]
pub(crate) mod js_write_census;
pub use js_write_census::unique_def::UniqueDefRefusal;
pub mod languages;
pub mod process_usage;
pub mod profile;

/// The one list of fixture directories the fixture sweeps read, shared with `tests/common`.
#[cfg(test)]
#[path = "../tests/common/fixture_corpus.rs"]
pub(crate) mod fixture_corpus;
pub mod live_types;
mod manifest_snapshot;
#[cfg(test)]
mod nested_execution_owner_audit;
pub use manifest_snapshot::{ManifestSnapshot, ManifestSnapshotEntry};
pub mod name_resolution;
pub mod navigation;
mod parameter_slots;
pub mod queries;
pub mod reasoning;
mod receiver_index;
pub mod repo_loader;
pub mod resolution;
pub mod resolution_disproof;
pub mod resolution_identity;
pub mod resolution_receiver;
mod review_context;
pub mod rule_registry;
pub mod sanitizers;
pub mod slice;
pub mod type_db;
pub mod type_provider;
pub mod type_providers;
