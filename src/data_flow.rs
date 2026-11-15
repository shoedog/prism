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
/// Survey-only #818 arm: true when any PRISM_XREAD_SURVEY_* env is set (callers bypass caches).
pub(crate) fn xread_survey_active() -> bool {
    build::xread_survey_active()
}
mod compact;
mod queries;
mod storage;
pub mod terraform;
mod types;
mod views;
pub(crate) use compact::assembly::{AssemblyId, AssemblyView};
pub use compact::views::{IdIter, Locations};
pub use storage::DataFlowGraph;
pub(crate) use types::{ExactFlowEdge, ExactVarLocation};
pub use types::{FlowEdge, FlowPath, VarAccessKind, VarLocation};
pub use views::{BindingKey, Edges, FlowEdgeRef};
#[cfg(test)]
pub mod test_support;
#[cfg(test)]
mod tests;
