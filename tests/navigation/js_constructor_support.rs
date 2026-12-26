//! Helpers of the `js_constructor_*` tests (#892): the complete list of links of a session,
//! the `js_constructor_site` rows of the dump, and the shared programs.

use prism::call_graph::FunctionId;
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;
use std::sync::Arc;

pub type Files<'a> = &'a [(&'a str, &'a str)];

pub fn write_tree(dir: &std::path::Path, files: Files) {
    for (name, src) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, src).unwrap();
    }
}

pub fn session(files: Files) -> NavigationSession {
    let dir = tempfile::tempdir().unwrap();
    write_tree(dir.path(), files);
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    NavigationSession { repo, index }
}

// --- the complete list of links, read from the call-edge index ---

#[derive(serde::Deserialize)]
pub struct Resolved {
    pub target: FunctionId,
    pub confidence: ResolutionConfidence,
    pub kind: ResolutionKind,
}
#[derive(serde::Deserialize)]
pub struct Outgoing {
    pub callee_name: String,
    pub call_site_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    pub qualifier: Option<String>,
    pub resolved: Vec<Resolved>,
}
#[derive(serde::Deserialize)]
pub struct Incoming {
    pub caller: FunctionId,
    pub callee_name: String,
    pub call_site_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    pub qualifier: Option<String>,
    pub confidence: ResolutionConfidence,
    pub kind: ResolutionKind,
}
/// The leading fields of `NavigationCallEdgeIndex`, read back from its bincode form.
#[derive(serde::Deserialize)]
pub struct Edges {
    pub outgoing_by_caller: BTreeMap<FunctionId, Vec<Outgoing>>,
    pub incoming_by_target: BTreeMap<FunctionId, Vec<Incoming>>,
}

pub fn edges(s: &NavigationSession) -> Edges {
    let bytes = bincode::serialize(s.index.resolved_call_edges()).unwrap();
    bincode::deserialize(&bytes).unwrap()
}

pub fn id(f: &FunctionId) -> String {
    format!("{}:{}@{}", f.file, f.name, f.start_line)
}

#[allow(clippy::too_many_arguments)]
pub fn row(
    caller: &str,
    class: &str,
    target: &str,
    line: usize,
    start: usize,
    end: usize,
    kind: &str,
    confidence: ResolutionConfidence,
    qualifier: Option<&str>,
) -> String {
    let qualifier = qualifier.map_or(String::new(), |q| format!(" qualifier={q}"));
    format!(
        "{caller} -{class}-> {target} L{line} [{start}..{end}] {kind} {confidence:?}{qualifier}"
    )
}

/// Every link of the new kind, which must read the same in both directions.
pub fn links(s: &NavigationSession) -> Vec<String> {
    let edges = edges(s);
    let new = |kind: ResolutionKind| kind.as_str() == "js_constructor_call";
    let mut outgoing = Vec::new();
    for (caller, sites) in &edges.outgoing_by_caller {
        for site in sites {
            for r in site.resolved.iter().filter(|r| new(r.kind)) {
                outgoing.push(row(
                    &id(caller),
                    &site.callee_name,
                    &id(&r.target),
                    site.call_site_line,
                    site.start_byte,
                    site.end_byte,
                    r.kind.as_str(),
                    r.confidence,
                    site.qualifier.as_deref(),
                ));
            }
        }
    }
    let mut incoming = Vec::new();
    for (target, calls) in &edges.incoming_by_target {
        for c in calls.iter().filter(|c| new(c.kind)) {
            incoming.push(row(
                &id(&c.caller),
                &c.callee_name,
                &id(target),
                c.call_site_line,
                c.start_byte,
                c.end_byte,
                c.kind.as_str(),
                c.confidence,
                c.qualifier.as_deref(),
            ));
        }
    }
    outgoing.sort();
    incoming.sort();
    assert_eq!(incoming, outgoing, "callers and callees disagree");
    outgoing
}

/// The expected row of one link: `needle` is the text of the `new` expression, its `nth`
/// (from 0) occurrence in `src`.
pub fn link(
    src: &str,
    needle: &str,
    nth: usize,
    caller: &str,
    class: &str,
    target: &str,
) -> String {
    let start = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("{needle} #{nth} not in source"))
        .0;
    let line = src[..start].matches('\n').count() + 1;
    row(
        caller,
        class,
        target,
        line,
        start,
        start + needle.len(),
        "js_constructor_call",
        ResolutionConfidence::Exact,
        None,
    )
}

pub fn sorted(mut rows: Vec<String>) -> Vec<String> {
    rows.sort();
    rows
}

/// The ordinary rows of the calls to `probe`, both directions.
pub fn probe_rows(s: &NavigationSession) -> Vec<String> {
    let edges = edges(s);
    let mut rows = Vec::new();
    for (caller, sites) in &edges.outgoing_by_caller {
        for site in sites.iter().filter(|s| s.callee_name == "probe") {
            for r in &site.resolved {
                rows.push(format!(
                    "out {} -> {} L{} {}",
                    id(caller),
                    id(&r.target),
                    site.call_site_line,
                    r.kind.as_str()
                ));
            }
        }
    }
    for (target, calls) in &edges.incoming_by_target {
        for c in calls.iter().filter(|c| c.callee_name == "probe") {
            rows.push(format!(
                "in {} -> {} L{} {}",
                id(&c.caller),
                id(target),
                c.call_site_line,
                c.kind.as_str()
            ));
        }
    }
    sorted(rows)
}

// --- the dump rows and the counters ---

/// One entry per `js_constructor_site` row: `callee_text refusal` or `callee_text linked`.
pub fn dump(s: &NavigationSession) -> Vec<String> {
    queries::call_site_dump(s.index.call_graph())
        .into_iter()
        .filter(|r| r["record_kind"] == "js_constructor_site")
        .map(|r| {
            let callee = r["callee_text"].as_str().unwrap_or("-").to_string();
            let refused = r["refused"].as_str();
            assert_eq!(
                refused.is_some(),
                r["exact_target"].is_null(),
                "a row has a target or a reason: {r}"
            );
            assert_eq!(r["caller"].is_null(), r["exact_target"].is_null(), "{r}");
            let span = &r["source_span"];
            assert!(span["file"].is_string() && span["line"].is_u64(), "{r}");
            assert!(span["start_byte"].as_u64() < span["end_byte"].as_u64());
            format!("{callee} {}", refused.unwrap_or("linked"))
        })
        .collect()
}

/// `js_new` counts the dump rows: `sites = linked + refused`.
pub fn check_counts(s: &NavigationSession) {
    let rows = dump(s);
    let stats = queries::call_stats(s.index.call_graph());
    if rows.is_empty() {
        assert!(stats.get("js_new").is_none(), "{stats}");
        return;
    }
    let linked = rows.iter().filter(|r| r.ends_with(" linked")).count();
    let mut refused = BTreeMap::new();
    for r in rows.iter().filter(|r| !r.ends_with(" linked")) {
        *refused
            .entry(r.rsplit(' ').next().unwrap().to_string())
            .or_insert(0u64) += 1;
    }
    let new = &stats["js_new"];
    assert_eq!(new["sites"], rows.len() as u64, "{new}");
    assert_eq!(new["linked"], linked as u64, "{new}");
    assert_eq!(new["refused"], serde_json::json!(refused), "{new}");
    assert_eq!(
        rows.len() as u64,
        linked as u64 + refused.values().sum::<u64>()
    );
    let count = |key: &str| stats[key]["js_constructor_call"].as_u64().unwrap_or(0);
    assert_eq!(count("kinds"), linked as u64, "{stats}");
    assert_eq!(count("kind_exact"), linked as u64, "{stats}");
}

/// A program with no link, and the reason of each `new` in file and byte order.
#[track_caller]
pub fn refused(files: Files, expected: &[&str]) {
    let s = session(files);
    assert_eq!(links(&s), Vec::<String>::new());
    assert_eq!(dump(&s), expected);
    check_counts(&s);
}

pub const BOX: (&str, &str) = (
    "box.mjs",
    "export class Box {\n  constructor(v) { console.log(v); }\n}\n",
);
/// (N) prints x.
pub const FIRST: &str = "import { Box } from './box.mjs';
function probe(b) { return b; }
function direct() { return probe(new Box('x')); }
direct();
";
pub const FIRST_FILES: Files<'static> = &[BOX, ("main.mjs", FIRST)];
