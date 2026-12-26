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
//!   the worst published label for that owner's pair, or `no_edge` if no candidate survived publication.
use super::js_labels::JsLabels;
use super::{RdOutcome, RdUnavailable};
use crate::ast::ParsedFile;
use crate::cfg::js_names::Failed;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{ExactFlowEdge, FlowEdge, VarLocation};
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

type PairKey = (String, usize, usize);
type Comparison = (bool, Result<FlowConfidence, Failed>);

struct OwnerRows {
    header: Value,
    identity: (String, usize),
    pairs: BTreeMap<PairKey, Comparison>,
}

/// Pending trace rows for the file's solver calls. Publication can still remove or relabel pairs.
pub(crate) struct FileTrace(Vec<OwnerRows>);

impl FileTrace {
    pub(crate) fn new(parsed: &ParsedFile) -> Option<Self> {
        (enabled()
            && matches!(
                parsed.language,
                Language::JavaScript | Language::TypeScript | Language::Tsx
            ))
        .then(|| Self(Vec::new()))
    }

    pub(crate) fn capture(
        &mut self,
        parsed: &ParsedFile,
        owner: Node<'_>,
        legacy: &[FlowEdge],
        supplemental: &[FlowEdge],
        outcome: &RdOutcome,
    ) {
        self.0
            .push(rows(parsed, owner, legacy, supplemental, outcome));
    }

    pub(crate) fn finish(
        self,
        parsed: &ParsedFile,
        edges: &[FlowEdge],
        labels: &BTreeMap<(VarLocation, VarLocation), FlowConfidence>,
        exact: &BTreeMap<ExactFlowEdge, FlowConfidence>,
    ) {
        let mut published = Published::new();
        let fallback = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
        for edge in edges {
            let (from, to) = (&edge.from, &edge.to);
            if !from.path.is_simple() || !to.path.is_simple() {
                continue;
            }
            let mut label = labels
                .get(&(from.clone(), to.clone()))
                .copied()
                .unwrap_or(fallback);
            if label != fallback
                && exact.get(&ExactFlowEdge::from_legacy(edge)) == Some(&fallback)
                && crate::data_flow::is_s1_signature_pair(parsed, from, to)
            {
                label = fallback;
            }
            publish(
                &mut published,
                (&from.function, from.function_start_line),
                &from.path.base,
                from.start_byte,
                &to.path.base,
                to.line,
                label,
            );
        }
        for (edge, &label) in exact {
            let (from, to) = (&edge.from, &edge.to);
            if from.path.is_simple() && from.path == to.path {
                publish(
                    &mut published,
                    (&from.function, from.function_start_line),
                    &from.path.base,
                    from.start_byte,
                    &to.path.base,
                    to.line,
                    label,
                );
            }
        }
        let mut text = String::new();
        for owner in self.0 {
            owner.render(&published, &mut text);
        }
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
    }
}

type PublishedKey<'a> = ((&'a str, usize), &'a str, usize, usize, bool);
type Published<'a> = BTreeMap<PublishedKey<'a>, FlowConfidence>;

fn publish<'a>(
    published: &mut Published<'a>,
    owner: (&'a str, usize),
    from: &'a str,
    byte: usize,
    to: &str,
    line: usize,
    label: FlowConfidence,
) {
    published
        .entry((owner, from, byte, line, from != to))
        .and_modify(|stored| *stored = stored.worst(label))
        .or_insert(label);
}

fn rows(
    parsed: &ParsedFile,
    owner: Node<'_>,
    legacy: &[FlowEdge],
    supplemental: &[FlowEdge],
    outcome: &RdOutcome,
) -> OwnerRows {
    let file = &parsed.path;
    let span = [owner.start_byte(), owner.end_byte()];
    let name = parsed.dfg_owner_name(&owner).expect("DFG owner has a name");
    let identity = (name, parsed.node_line_range(&owner).0);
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
            return OwnerRows {
                header: json!({"file": file, "owner": span, "refused": reason, "solver": solver}),
                identity,
                pairs: BTreeMap::new(),
            };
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
    let header = json!({
        "file": file, "owner": span, "refused": null, "nodes": nodes, "edges": flows, "solver": solver,
    });
    // Keyed by the definition's name. An edge between two names is listed only where no edge of the one name
    // has that definition and line.
    let mut pairs = BTreeMap::new();
    for edge in legacy.iter().chain(supplemental) {
        let (from, to) = (&edge.from, &edge.to);
        if !from.path.is_simple() || !to.path.is_simple() {
            continue;
        }
        let key = (from.path.base.clone(), from.start_byte, to.line);
        let two_names = from.path.base != to.path.base;
        let row = pairs
            .entry(key)
            .or_insert_with(|| (two_names, labels.label(edge)));
        if row.0 && !two_names {
            *row = (false, labels.label(edge));
        }
    }
    OwnerRows {
        header,
        identity,
        pairs,
    }
}

impl OwnerRows {
    fn render(self, published: &Published<'_>, text: &mut String) {
        use std::fmt::Write as _;
        let _ = writeln!(text, "{}", self.header);
        let spelled = |label: FlowConfidence| label.doubt_spelling().unwrap_or("exact");
        let identity = (self.identity.0.as_str(), self.identity.1);
        for ((name, byte, line), (two_names, label)) in self.pairs {
            let today = published
                .get(&(identity, name.as_str(), byte, line, two_names))
                .copied();
            let row = json!({
                "file": self.header["file"], "owner": self.header["owner"], "pair": [name, byte, line],
                "failed": label.err().map(|failed| failed.name()),
                "graph": label.ok().map(spelled),
                "today": today.map_or("no_edge", spelled),
            });
            let _ = writeln!(text, "{row}");
        }
    }
}

#[cfg(test)]
#[path = "js_trace_tests.rs"]
mod tests;
