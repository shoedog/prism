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

/// Find the longest fitting prefix. Try the whole answer first since a cut adds a notice.
pub(crate) fn fitted_prefix<T>(count: usize, mut fit: impl FnMut(usize) -> Option<T>) -> Option<T> {
    if let Some(full) = fit(count) {
        return Some(full);
    }
    let mut best = None;
    let (mut start, mut end) = (0, count);
    while start < end {
        let mid = start + (end - start) / 2;
        if let Some(candidate) = fit(mid) {
            best = Some(candidate);
            start = mid + 1;
        } else {
            end = mid;
        }
    }
    best
}

pub(crate) fn markdown_result(
    structured: &serde_json::Value,
    cap: usize,
    freshness_shape: crate::freshness::FreshnessShape,
    text: String,
    cut: bool,
) -> McpToolResult {
    let mut meta = crate::output::result_meta(cap);
    meta.insert(
        crate::output::CONTENT_TEXT_FORMAT_META_KEY.into(),
        "agent_markdown".into(),
    );
    meta.insert("prism/view_clipped".into(), cut.into());
    McpToolResult {
        content_text: text,
        structured: Some(structured.clone()),
        is_error: false,
        meta,
        freshness_shape,
    }
}

pub(crate) fn fit_notice(
    mut result: McpToolResult,
    budget: ViewBudget,
    notices: &[String],
) -> Option<McpToolResult> {
    result
        .meta
        .insert("prism/view_notice_only".into(), true.into());
    for notice in notices {
        if notice.len() <= 98 {
            result.content_text.clone_from(notice);
            if budget.fits(&result) {
                return Some(result);
            }
        }
    }
    None
}

pub(crate) fn size_error(cap: usize, message: &str) -> McpToolResult {
    let mut result = crate::output::terminal_over_cap_result();
    result.content_text = message.to_owned();
    result.meta = crate::output::result_meta(cap);
    result
}
