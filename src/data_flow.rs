//! Data flow graph construction for intraprocedural and interprocedural analysis.
//!
//! Builds def-use chains within functions and tracks flow through function
//! arguments and return values. Used by chopping, taint analysis, circular
//! slice, and delta slice.

use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::{FlowConfidence, RdFileStats};
use std::collections::{BTreeMap, BTreeSet};
mod build;
mod compact;
mod queries;
pub mod s1_evidence;
mod storage;
pub mod terraform;
mod types;
mod views;
pub(crate) use build::is_signature_pair as is_s1_signature_pair;
pub(crate) use build::{
    is_declaring_name, is_plain_write_site, is_storage_access, js_occurrence_is_reference,
    js_owner_has_dynamic_scope, retain_read_definitions, LaterReadFileFacts,
};
pub(crate) use compact::assembly::{AssemblyId, AssemblyView};
pub use compact::views::{IdIter, Locations};
pub use storage::DataFlowGraph;
pub(crate) use types::{ExactFlowEdge, ExactVarLocation};
pub use types::{FlowEdge, FlowPath, PathEdge, VarAccessKind, VarLocation};
pub use views::{BindingKey, Edges, FlowEdgeRef};
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod tests;
