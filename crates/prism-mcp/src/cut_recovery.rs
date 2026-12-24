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

/// The spaces before the advice in the two copies, and the digits of the cap in the metadata.
const ADVICE_SLACK: usize = 32;

/// A JSON retry is only useful if the actual wire fitter can carry additional rows.
pub(crate) fn advise_json(
    shape: impl Fn(Option<usize>, usize) -> McpToolResult,
    limit: Option<(usize, usize)>,
    narrow: &str,
    cap: usize,
    mode: StructuredContentMode,
) -> McpToolResult {
    let mut result = shape(None, cap);
    let Some(evidence) = result.structured.as_ref() else {
        return result;
    };
    if !evidence["truncated"].as_bool().unwrap_or(false) {
        return result;
    }
    let shown = rows(evidence);
    let advice = limit.and_then(|(current, available)| {
        result_advice(current, available, |limit, _| {
            let carries_more = |room: usize, whole: bool| {
                let retry = shape(Some(limit), room);
                retry.structured.is_some_and(|evidence| {
                    rows(&evidence) > shown && (!whole || evidence["truncated"] == false)
                })
            };
            // A retry that is cut again gives up rows for its own advice, in both copies.
            let spare = if mode == StructuredContentMode::Always {
                2 * narrow.len() + ADVICE_SLACK
            } else {
                0
            };
            carries_more(cap.saturating_sub(spare), false) || carries_more(cap, true)
        })
    });
    let advice = advice.as_deref().unwrap_or(narrow);
    let mut revised = evidence.clone();
    if !append_advice(&mut revised, advice) {
        return result;
    }
    let original_len = result.wire_len(mode);
    let text = serde_json::to_string_pretty(&revised).expect("JSON value serializes");
    let old_text = std::mem::replace(&mut result.content_text, text);
    let old_structured = result.structured.replace(revised);
    let budget = crate::transport::payload_budget(cap);
    let advised_len = result.wire_len(mode);
    if advised_len <= budget {
        return result;
    }
    if mode != StructuredContentMode::Always {
        result.content_text = old_text;
        result.structured = old_structured;
        return result;
    }

    // Refit with room for the advice in both copies and the original cap metadata.
    let reserve = advised_len.saturating_sub(original_len) + cap.to_string().len();
    let mut refitted = shape(None, cap.saturating_sub(reserve));
    if !refitted.is_error {
        refitted.meta = result.meta;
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
