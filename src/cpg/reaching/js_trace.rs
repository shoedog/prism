//! `PRISM_JS_CFG_TRACE=1` writes what the certified graph of every built JS/TS/TSX function says to stderr
//! (Refs #1092, slice J1a). The switch is read once; unset, nothing is computed. The trace never changes an
//! output, and a cache hit builds nothing (`--no-cache`). A function that the producer skips before the solve
//! (edge cap) has no row.
//!
//! One JSON object per line; the order of the functions is not fixed (they are built in parallel).
//! - a function: `{"file", "owner": [start, end], "refused", "nodes", "edges", "solver"}`. Byte ranges. A node
//!   is `[start, end]`; an edge is two nodes, the first of them `"entry"` or a node. A refused function has no
//!   `nodes` and no `edges`. `solver` is the stored labels' solve: `available` or why it was refused.
//! - a pair: `{"file", "owner", "pair": [name, definition byte, use line], "failed", "graph", "today"}`, one per
//!   name, definition and line among the edges between bare names of a certified function. `failed` is the
//!   condition that keeps the label (then `graph` is null), `graph` the label of the certified graph, `today`
//!   the stored label (null where the solve was refused).
use super::js_labels::JsLabels;
use super::{RdOutcome, RdUnavailable};
use crate::ast::ParsedFile;
use crate::cpg::FlowConfidence;
use crate::data_flow::{ExactFlowEdge, FlowEdge};
use crate::languages::Language;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::OnceLock;
use tree_sitter::Node;

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("PRISM_JS_CFG_TRACE").is_ok_and(|v| v == "1"))
}

/// The edges of a function that the producer labels: the legacy ones and the supplemental exact ones.
pub(super) type Edges<'a> = (&'a [FlowEdge], &'a [FlowEdge]);

/// Write the rows of `owner`.
pub(super) fn owner(parsed: &ParsedFile, owner: Node<'_>, edges: Edges<'_>, outcome: &RdOutcome) {
    let js = matches!(
        parsed.language,
        Language::JavaScript | Language::TypeScript | Language::Tsx
    );
    if !enabled() || !js {
        return;
    }
    let text = rows(parsed, owner, edges, outcome);
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

fn rows(parsed: &ParsedFile, owner: Node<'_>, edges: Edges<'_>, outcome: &RdOutcome) -> String {
    let file = &parsed.path;
    let span = [owner.start_byte(), owner.end_byte()];
    let solver = match outcome {
        RdOutcome::Available(_) => "available",
        RdOutcome::Unavailable(RdUnavailable::DefinitionsCapExceeded { .. }) => "definitions_cap",
        RdOutcome::Unavailable(RdUnavailable::StatementLinesCapExceeded { .. }) => {
            "statement_lines_cap"
        }
        RdOutcome::Unavailable(RdUnavailable::NoCfgEdges) => "no_cfg_edges",
    };
    let mut labels = match JsLabels::solve(parsed, owner) {
        Ok(labels) => labels,
        Err(reason) => {
            let row = json!({"file": file, "owner": span, "refused": reason, "solver": solver});
            return format!("{row}\n");
        }
    };
    let graph = labels.graph();
    let node = |index: usize| match index {
        0 => json!("entry"),
        _ => json!([graph.nodes[index].start, graph.nodes[index].end]),
    };
    let nodes: Vec<Value> = (1..graph.nodes.len()).map(node).collect();
    let flows: Vec<Value> = graph
        .successors
        .iter()
        .enumerate()
        .flat_map(|(from, list)| list.iter().map(move |&to| (from, to)))
        .map(|(from, to)| json!([node(from), node(to)]))
        .collect();
    let row = json!({
        "file": file, "owner": span, "refused": null, "nodes": nodes, "edges": flows, "solver": solver,
    });
    let mut text = format!("{row}\n");

    let stored = |edge: &FlowEdge, supplemental: bool| match outcome {
        RdOutcome::Available(result) if supplemental => result
            .exact_labels
            .get(&ExactFlowEdge::from_legacy(edge))
            .copied(),
        RdOutcome::Available(result) => result
            .labels
            .get(&(edge.from.clone(), edge.to.clone()))
            .copied(),
        RdOutcome::Unavailable(_) => None,
    };
    // Keyed by the definition's name. An edge between two names is listed only where no edge of the one name
    // has that definition and line.
    let mut pairs = BTreeMap::new();
    let (legacy, supplemental) = edges;
    let all = legacy
        .iter()
        .map(|edge| (edge, false))
        .chain(supplemental.iter().map(|edge| (edge, true)));
    for (edge, supplemental) in all {
        let (from, to) = (&edge.from, &edge.to);
        if !from.path.is_simple() || !to.path.is_simple() {
            continue;
        }
        let key = (from.path.base.as_str(), from.start_byte, to.line);
        let two_names = from.path.base != to.path.base;
        let today: Option<FlowConfidence> = stored(edge, supplemental);
        let row = pairs
            .entry(key)
            .or_insert_with(|| (two_names, labels.label(edge), None));
        if row.0 && !two_names {
            *row = (false, labels.label(edge), None);
        }
        if row.0 == two_names {
            row.2 = match (row.2, today) {
                (Some(one), Some(other)) => Some(FlowConfidence::worst(one, other)),
                (one, other) => one.or(other),
            };
        }
    }
    let spelled = |label: FlowConfidence| label.doubt_spelling().unwrap_or("exact");
    for ((name, byte, line), (_, label, today)) in pairs {
        let row = json!({
            "file": file, "owner": span, "pair": [name, byte, line],
            "failed": label.err().map(|failed| failed.name()),
            "graph": label.ok().map(spelled),
            "today": today.map(spelled),
        });
        text.push_str(&format!("{row}\n"));
    }
    text
}

#[cfg(test)]
#[path = "js_trace_tests.rs"]
mod tests;
