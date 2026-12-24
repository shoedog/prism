use crate::input::MAX_RESULTS_CAP;
use crate::output::{McpToolResult, StructuredContentMode};
use serde_json::Value;

pub(crate) fn result_advice(
    current: usize,
    available: usize,
    improves: impl FnOnce(usize, &str) -> bool,
) -> Option<String> {
    let limit = available.min(MAX_RESULTS_CAP);
    if limit <= current {
        return None;
    }
    let advice = format!("Set max_results={limit}.");
    improves(limit, &advice).then_some(advice)
}

pub(crate) fn taint_narrow(witness: bool) -> &'static str {
    if witness {
        "Query fewer sinks or more specific sources."
    } else {
        "Use more specific source seeds."
    }
}

/// A JSON answer that names what shows more. The retry is built as the client would get it, with
/// its own advice in it, and is named only when it then carries more rows.
pub(crate) fn advise_json(
    shape: impl Fn(Option<usize>, usize) -> McpToolResult,
    limit: Option<(usize, usize)>,
    narrow: &str,
    cap: usize,
    mode: StructuredContentMode,
) -> McpToolResult {
    let result = shape(None, cap);
    let shown = result.structured.as_ref().map(rows);
    if !is_cut(&result) {
        return result;
    }
    let advice = limit.and_then(|(current, available)| {
        result_advice(current, available, |limit, _| {
            // Nothing is above this limit, so the retry can only advise to narrow the query.
            let retry = deliver(|room| shape(Some(limit), room), narrow, cap, mode);
            retry.structured.as_ref().map(rows) > shown
        })
    });
    let advice = advice.as_deref().unwrap_or(narrow);
    deliver(|room| shape(None, room), advice, cap, mode)
}

fn is_cut(result: &McpToolResult) -> bool {
    let evidence = result.structured.as_ref();
    evidence.is_some_and(|evidence| evidence["truncated"] == true)
}

/// The answer for `cap` bytes with `advice` in it when it is cut.
fn deliver(
    shape: impl Fn(usize) -> McpToolResult,
    advice: &str,
    cap: usize,
    mode: StructuredContentMode,
) -> McpToolResult {
    let plain = shape(cap);
    if !is_cut(&plain) {
        return plain;
    }
    let mut advised = plain.clone();
    append_json_advice(&mut advised, advice);
    let advised_len = advised.wire_len(mode);
    if advised_len <= crate::transport::payload_budget(cap) {
        return advised;
    }
    if mode != StructuredContentMode::Always {
        return plain;
    }
    // Refit with room for the advice in both copies and the original cap metadata.
    let reserve = advised_len.saturating_sub(plain.wire_len(mode)) + cap.to_string().len();
    let mut refitted = shape(cap.saturating_sub(reserve));
    if !refitted.is_error {
        refitted.meta = plain.meta;
        append_json_advice(&mut refitted, advice);
    }
    refitted
}

fn append_json_advice(result: &mut McpToolResult, advice: &str) {
    if let Some(evidence) = &mut result.structured {
        if append_advice(evidence, advice) {
            result.content_text =
                serde_json::to_string_pretty(evidence).expect("JSON value serializes");
        }
    }
}

fn append_advice(evidence: &mut Value, advice: &str) -> bool {
    if let Some(message) = evidence["warnings"]
        .as_array_mut()
        .and_then(|warnings| {
            warnings
                .iter_mut()
                .find(|warning| warning["kind"] == "ResultTruncated")
        })
        .and_then(|warning| warning.get_mut("message"))
    {
        *message = Value::String(format!("{} {advice}", message.as_str().unwrap_or_default()));
        true
    } else {
        false
    }
}

/// Use the number of rows a retry can carry on the wire, independent of the text view.
pub(crate) struct StructuredRetry {
    pub limit: usize,
    pub shown: usize,
}

pub(crate) fn advise_structured(
    evidence: Option<&mut Value>,
    retry: Option<&StructuredRetry>,
    narrow: &str,
) {
    let Some(evidence) = evidence.filter(|evidence| evidence["truncated"] == true) else {
        return;
    };
    let advice = retry
        .filter(|retry| retry.shown > rows(evidence))
        .map(|retry| format!("Set max_results={}.", retry.limit));
    append_advice(evidence, advice.as_deref().unwrap_or(narrow));
}

pub(crate) fn rows(evidence: &Value) -> usize {
    [
        &evidence["reasoning"]["per_sink"],
        &evidence["graph"]["nodes"],
        &evidence["items"],
    ]
    .into_iter()
    .filter_map(Value::as_array)
    .map(Vec::len)
    .find(|len| *len > 0)
    .unwrap_or(0)
}
