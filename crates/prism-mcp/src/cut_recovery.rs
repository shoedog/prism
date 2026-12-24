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

/// A JSON retry is only useful if the actual wire fitter can carry additional rows.
pub(crate) fn advise_json(
    mut result: McpToolResult,
    limit: Option<(usize, usize)>,
    retry: impl FnOnce(usize) -> McpToolResult,
    narrow: &str,
    cap: usize,
    mode: StructuredContentMode,
) -> McpToolResult {
    let Some(evidence) = result.structured.as_ref() else {
        return result;
    };
    let warning = evidence["warnings"].as_array().and_then(|warnings| {
        warnings
            .iter()
            .position(|warning| warning["kind"] == "ResultTruncated")
    });
    let Some(index) = warning else { return result };
    let shown = rows(evidence);
    let advice = limit.and_then(|(current, available)| {
        result_advice(current, available, |limit, _| {
            retry(limit)
                .structured
                .as_ref()
                .is_some_and(|evidence| rows(evidence) > shown)
        })
    });
    let mut revised = evidence.clone();
    let message = &mut revised["warnings"][index]["message"];
    *message = Value::String(format!(
        "{} {}",
        message.as_str().unwrap_or_default(),
        advice.as_deref().unwrap_or(narrow)
    ));
    let text = serde_json::to_string_pretty(&revised).expect("JSON value serializes");
    let old_text = std::mem::replace(&mut result.content_text, text);
    let old_structured = result.structured.replace(revised);
    if result.wire_len(mode) > crate::transport::payload_budget(cap) {
        result.content_text = old_text;
        result.structured = old_structured;
    }
    result
}

fn rows(evidence: &Value) -> usize {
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
