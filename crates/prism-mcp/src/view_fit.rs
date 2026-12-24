use crate::output::{McpToolResult, StructuredContentMode};
use crate::transport::payload_budget;

/// The limits on a composed tool result. Transport has already reserved room
/// for freshness and refresh metadata in the cap passed by the caller.
#[derive(Clone, Copy)]
pub(crate) struct ViewBudget {
    max_text: usize,
    payload_bytes: usize,
    mode: StructuredContentMode,
}

impl ViewBudget {
    pub(crate) fn new(cap: usize, max_text: usize, mode: StructuredContentMode) -> Self {
        Self {
            max_text,
            payload_bytes: payload_budget(cap),
            mode,
        }
    }

    /// Check the result with its final text and metadata in place.
    pub(crate) fn fits(self, result: &McpToolResult) -> bool {
        result.content_text.len() <= self.max_text
            && result.wire_len(self.mode) <= self.payload_bytes
    }
}
