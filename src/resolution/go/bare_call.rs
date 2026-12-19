//! PR 0x (#1088): a Go bare call never leaves the caller's package.

use crate::call_graph::CallGraph;
use crate::resolution::ResolutionOutcome;

impl CallGraph {
    /// Called after R4 and R4.5 found no function of `name` in the caller's package.
    pub(crate) fn go_bare_call_outside_package(
        &self,
        _caller_file: &str,
        _name: &str,
    ) -> Option<ResolutionOutcome<'_>> {
        None
    }
}
