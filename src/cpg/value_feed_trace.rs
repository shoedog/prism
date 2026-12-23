//! `PRISM_VALUE_FEED_TRACE=1`: the FEEDS relation (track stmt-span S0a, #1093) joined to the
//! assembled graph's Variable nodes, printed to stderr as `value-feed\tv1\t<json>` records. It reads
//! the graph and the parsed files and changes nothing: no edge, no node, no cache byte, no stdout.
//! With the switch unset, or set to anything but `1`, `report` returns before doing any work.
//! `PRISM_VALUE_FEED_TRACE_PAIRS=1` (with the switch on) adds one `pair` record per same-line node
//! pair, with its class and its feeding witness span (build-trace output only).
use super::CodePropertyGraph;
use crate::ast::ParsedFile;
use crate::languages::write_sites::FeedRole;
use petgraph::graph::NodeIndex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

#[cfg(test)]
mod cert_trace_tests;
#[cfg(test)]
mod forms_tests;
mod join;
mod nodes;
#[cfg(test)]
mod review1_tests;
#[cfg(test)]
mod tests;

/// Counts by block, then key.
type Blocks = BTreeMap<String, BTreeMap<String, u64>>;

pub(crate) const PREFIX: &str = "value-feed\tv1\t";

/// Per-file counts of the trace (brief 7.2 to 7.4), by block then key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileSummary {
    pub language: String,
    pub blocks: BTreeMap<String, BTreeMap<String, u64>>,
}

impl FileSummary {
    #[cfg(test)]
    pub(crate) fn count(&self, block: &str, key: &str) -> u64 {
        self.blocks
            .get(block)
            .and_then(|b| b.get(key))
            .copied()
            .unwrap_or(0)
    }
}

/// How one same-line (Use, Def) node pair was classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PairRecord {
    pub use_node: NodeIndex,
    pub def_node: NodeIndex,
    /// `feeds:<role>`, `notfeeds:<reason>` or `kept:<key>`.
    pub class: String,
    /// The lowest-byte feeding occurrence of a feeds pair (never an Unknown one).
    pub witness: Option<Range<usize>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Summary {
    pub files: BTreeMap<String, FileSummary>,
    /// Files and same-line pairs of languages without a table, by language.
    pub no_table: BTreeMap<String, BTreeMap<String, u64>>,
    pub(super) pairs: BTreeMap<String, Vec<PairRecord>>,
    /// Feeds across lines (7.3): (use, def, role of the first feeding token).
    pub(super) across: BTreeMap<String, Vec<(NodeIndex, NodeIndex, FeedRole)>>,
    /// The same enumeration on one line; must equal the feeds of the pair classification.
    pub(super) same_line: BTreeMap<String, Vec<(NodeIndex, NodeIndex)>>,
}

#[cfg(test)]
impl Summary {
    pub(crate) fn pairs(&self, file: &str) -> Vec<PairRecord> {
        self.pairs.get(file).cloned().unwrap_or_default()
    }
    pub(crate) fn across(&self, file: &str) -> Vec<(NodeIndex, NodeIndex, FeedRole)> {
        self.across.get(file).cloned().unwrap_or_default()
    }
    pub(crate) fn same_line_feeds(&self, file: &str) -> Vec<(NodeIndex, NodeIndex)> {
        self.same_line.get(file).cloned().unwrap_or_default()
    }
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("PRISM_VALUE_FEED_TRACE").is_ok_and(|v| v == "1"))
}

fn pairs_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("PRISM_VALUE_FEED_TRACE_PAIRS").is_ok_and(|v| v == "1"))
}

/// Pure: the trace's counts for a graph and its parsed files (what the tests call).
pub(crate) fn summarize(cpg: &CodePropertyGraph, files: &BTreeMap<String, ParsedFile>) -> Summary {
    let mut summary = Summary::default();
    for (path, parsed) in files {
        let Some(feeds) = parsed.value_feeds() else {
            let language = format!("{:?}", parsed.language).to_lowercase();
            let row = summary.no_table.entry(language).or_default();
            *row.entry("files".into()).or_default() += 1;
            *row.entry("line_pairs".into()).or_default() += nodes::count_line_pairs(cpg, path);
            continue;
        };
        let j = join::FileJoin::run(cpg, path, parsed, &feeds);
        summary.files.insert(path.clone(), j.summary);
        summary.pairs.insert(path.clone(), j.pairs);
        summary.across.insert(path.clone(), j.across);
        summary.same_line.insert(path.clone(), j.same_line);
    }
    summary
}

fn blocks_json(blocks: &BTreeMap<String, BTreeMap<String, u64>>) -> Map<String, Value> {
    let mut out = Map::new();
    for (block, counts) in blocks {
        let inner: Map<String, Value> = counts.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        out.insert(block.clone(), Value::Object(inner));
    }
    out
}

/// The records of one assembled graph, in file order then language order.
pub(crate) fn records(
    cpg: &CodePropertyGraph,
    files: &BTreeMap<String, ParsedFile>,
    summary: &Summary,
    build: u64,
    with_pairs: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut totals: BTreeMap<String, (u64, Blocks)> = BTreeMap::new();
    for (path, file) in &summary.files {
        let total = totals.entry(file.language.clone()).or_default();
        total.0 += 1;
        for (block, counts) in &file.blocks {
            let t = total.1.entry(block.clone()).or_default();
            for (k, v) in counts {
                *t.entry(k.clone()).or_default() += v;
            }
        }
        if file.blocks.is_empty() {
            continue;
        }
        let mut rec = Map::new();
        rec.insert("event".into(), json!("file"));
        rec.insert("build".into(), json!(build));
        rec.insert("file".into(), json!(path));
        rec.insert("language".into(), json!(file.language));
        rec.extend(blocks_json(&file.blocks));
        lines.push(Value::Object(rec).to_string());
        if with_pairs {
            lines.extend(pair_records(cpg, files, summary, path, build));
        }
    }
    for (language, (count, blocks)) in &totals {
        let mut rec = Map::new();
        rec.insert("event".into(), json!("total"));
        rec.insert("build".into(), json!(build));
        rec.insert("language".into(), json!(language));
        rec.insert("files".into(), json!(count));
        rec.extend(blocks_json(blocks));
        lines.push(Value::Object(rec).to_string());
    }
    for (language, counts) in &summary.no_table {
        let mut rec = Map::new();
        rec.insert("event".into(), json!("no_table"));
        rec.insert("build".into(), json!(build));
        rec.insert("language".into(), json!(language));
        for (k, v) in counts {
            rec.insert(k.clone(), json!(v));
        }
        lines.push(Value::Object(rec).to_string());
    }
    lines
}

fn endpoint(cpg: &CodePropertyGraph, idx: NodeIndex) -> Value {
    match cpg.graph.node_weight(idx) {
        Some(super::CpgNode::Variable {
            path,
            line,
            start_byte,
            end_byte,
            function,
            ..
        }) => json!({
            "line": line, "path": path.to_string(), "start": start_byte, "end": end_byte,
            "owner": function,
        }),
        _ => Value::Null,
    }
}

fn pair_records(
    cpg: &CodePropertyGraph,
    files: &BTreeMap<String, ParsedFile>,
    summary: &Summary,
    path: &str,
    build: u64,
) -> Vec<String> {
    let source = files.get(path).map(|f| f.source.as_str()).unwrap_or("");
    summary
        .pairs
        .get(path)
        .into_iter()
        .flatten()
        .map(|p| {
            let witness = p.witness.as_ref().map(|w| {
                json!({"start": w.start, "end": w.end, "text": source.get(w.clone()).unwrap_or("")})
            });
            json!({
                "event": "pair", "build": build, "file": path, "class": p.class,
                "use": endpoint(cpg, p.use_node), "def": endpoint(cpg, p.def_node),
                "witness": witness,
            })
            .to_string()
        })
        .collect()
}

/// Print the trace when `PRISM_VALUE_FEED_TRACE=1`; otherwise return at once. Stderr only; write
/// errors are ignored.
pub(crate) fn report(cpg: &CodePropertyGraph, files: &BTreeMap<String, ParsedFile>) {
    if !enabled() {
        return;
    }
    static BUILD: AtomicU64 = AtomicU64::new(0);
    let build = BUILD.fetch_add(1, Ordering::Relaxed) + 1;
    let summary = summarize(cpg, files);
    let lines = records(cpg, files, &summary, build, pairs_enabled());
    let stderr = std::io::stderr();
    let mut out = stderr.lock();
    for line in lines {
        let _ = writeln!(out, "{PREFIX}{line}");
    }
}
