//! Zero-argument `super()` calls (#1087).

use crate::call_graph::{CallGraph, CallSite, FunctionId};

impl CallGraph {
    pub(crate) fn python_super_offset(
        &self,
        _site: &CallSite,
        _target: &FunctionId,
    ) -> Option<usize> {
        None
    }
}
