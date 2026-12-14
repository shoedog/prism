//! Helpers and fixtures of the I2 publishing-pass tests (lane 10, Python element recall).
use super::*;
use crate::subscript_matrix_routes::{at, Bytes, Graph};
use petgraph::graph::NodeIndex;
use prism::access_path::AccessPath;
use prism::cpg::{CpgEdge, CpgNode, FlowConfidence, FlowDoubt, ReturnFlowMode, VarAccess};
use prism::cpg_cache::compute_file_hashes;
use prism::navigation::types::SymbolRef;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::order::AstOrderView;
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::shape::reachability_for_node_from_ordered;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::reasoning::types::Reachability;
use prism::repo_loader::load_repo;
use serde_json::{json, Value};
use std::sync::Arc;

pub const WEAK: &str = "nameonly/cfg_incomplete";
pub const P14: &str = "def case():\n    t = src()\n    d = {\"a\": \"s0\", \"b\": \"s0\"}\n    d[\"a\"] = t # W\n    sink(d) # R\n";
// Two stores, three whole reads (argument, direct RHS, return) and five refused occurrences.
pub const MULTI: &str = "def case(t, u):\n    d = {}\n    d[\"a\"] = t\n    d[\"b\"] = u\n    sink(d)\n    use(d[\"a\"])\n    n = d\n    x = len(d)\n    y = d.get(\"a\")\n    z = \"a\" in d\n    w = d is n\n    return d\n";
pub const TWO: &str = "def case():\n    t = src_a()\n    u = src_b()\n    d = {}\n    d[\"a\"] = t\n    d[\"b\"] = u\n    sink(d)\n";
pub const RET_A: &str = "def make(value):\n    d = {}\n    d[\"a\"] = value\n    return d\n";
pub const RET_B: &str = "from a import make\n\ndef case(t):\n    x = make(t)\n    sink(x)\n";

pub struct Built {
    _dir: TempDir,
    pub session: NavigationSession,
}

pub fn build(files: &[(&str, &str)]) -> Built {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    Built {
        _dir: dir,
        session: NavigationSession { repo, index },
    }
}

impl Built {
    pub fn cpg(&self) -> &CodePropertyGraph {
        self.session.index.cpg()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    pub file: String,
    pub owner: String,
    pub owner_line: usize,
    pub path: AccessPath,
    pub bytes: Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub from: Site,
    pub to: Site,
    pub label: String,
}

pub fn label(c: FlowConfidence) -> String {
    match c {
        FlowConfidence::Exact => "exact".into(),
        FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete) => WEAK.into(),
        other => format!("{other:?}"),
    }
}

pub fn site(node: &CpgNode, want: VarAccess) -> Option<Site> {
    match node {
        CpgNode::Variable {
            file,
            function,
            function_start_line,
            path,
            start_byte,
            end_byte,
            access,
            ..
        } if *access == want => Some(Site {
            file: file.clone(),
            owner: function.clone(),
            owner_line: *function_start_line,
            path: path.clone(),
            bytes: [*start_byte, *end_byte],
        }),
        _ => None,
    }
}

/// Every Variable-to-Variable DataFlow edge with its typed endpoints, sorted.
pub fn dataflow(cpg: &CodePropertyGraph) -> Vec<Edge> {
    let mut edges: Vec<_> = cpg
        .graph
        .edge_indices()
        .filter_map(|e| {
            let (a, b) = cpg.graph.edge_endpoints(e)?;
            let CpgEdge::DataFlow(confidence) = cpg.graph[e] else {
                return None;
            };
            Some(Edge {
                from: site(&cpg.graph[a], VarAccess::Def)?,
                to: site(&cpg.graph[b], VarAccess::Use)?,
                label: label(confidence),
            })
        })
        .collect();
    edges.sort();
    edges
}

/// An element edge is a store Def (`d[]`) reaching a strict ancestor Use (`d`).
pub fn is_element(e: &Edge) -> bool {
    e.from.path.fields.last().is_some_and(|f| f == "[]")
        && e.to.path != e.from.path
        && e.to.path.is_prefix_of(&e.from.path)
}

pub fn element(cpg: &CodePropertyGraph) -> Vec<Edge> {
    dataflow(cpg).into_iter().filter(is_element).collect()
}

pub fn ordinary(cpg: &CodePropertyGraph) -> Vec<Edge> {
    dataflow(cpg)
        .into_iter()
        .filter(|e| !is_element(e))
        .collect()
}

/// Bytes of `inner` (its last occurrence) inside the first occurrence of `outer` in `src`.
pub fn find(src: &str, outer: &str, inner: &str) -> Bytes {
    let start = src
        .find(outer)
        .unwrap_or_else(|| panic!("{outer:?} not in source"));
    let at = start + outer.rfind(inner).unwrap();
    [at, at + inner.len()]
}

pub fn path(text: &str, store: bool) -> AccessPath {
    let head = text.split('[').next().unwrap();
    let mut parts = head.split('.').map(str::to_string);
    let base = parts.next().unwrap();
    let mut fields: Vec<_> = parts.collect();
    if store {
        fields.push("[]".into());
    }
    AccessPath::with_fields(base, fields)
}

/// The weak edge expected from store `w = (statement, target)` to read `r = (statement, operand)`.
pub fn want(src: &str, file: &str, owner: (&str, usize), w: (&str, &str), r: (&str, &str)) -> Edge {
    let site = |(outer, inner): (&str, &str), store| Site {
        file: file.into(),
        owner: owner.0.into(),
        owner_line: owner.1,
        path: path(inner, store),
        bytes: find(src, outer, inner),
    };
    Edge {
        from: site(w, true),
        to: site(r, false),
        label: WEAK.into(),
    }
}

pub fn sorted(mut edges: Vec<Edge>) -> Vec<Edge> {
    edges.sort();
    edges
}

pub fn line_of(src: &str, needle: &str) -> usize {
    src[..src.find(needle).unwrap()].matches('\n').count() + 1
}

pub fn stats(cpg: &CodePropertyGraph) -> Value {
    serde_json::to_value(&cpg.dfg_label_stats).unwrap()
}

/// The element-recall counters of a stats object (the keys the pass adds).
pub fn counters(stats: &Value) -> Value {
    let keep = stats
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| k.starts_with("dfg_element_recall_"));
    Value::Object(keep.map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// DESIGN section 5's nine counters, in the table's order; all-zero is omitted from the object.
pub fn ledger(n: [u64; 9]) -> Value {
    let names = [
        "candidates",
        "max_candidates",
        "functions_capped",
        "candidates_capped",
        "reads_over_fanin",
        "functions_over_edge_cap",
        "edges",
        "functions_over_rd_cap",
        "functions_without_cfg",
    ];
    Value::Object(
        names
            .iter()
            .zip(n)
            .map(|(k, v)| (format!("dfg_element_recall_{k}"), json!(v)))
            .collect(),
    )
}

/// `taint_reaches` verdict and the DataFlow hops (def bytes, use bytes) of its witness graph.
pub fn reach(
    b: &Built,
    file: &str,
    src_line: usize,
    sink_line: usize,
) -> (String, Vec<(Bytes, Bytes)>) {
    let seed = |line| SeedSpec::Loc {
        file: file.into(),
        line,
    };
    let ev = taint_reaches(&b.session, &[seed(src_line)], Some(&[seed(sink_line)])).unwrap();
    let hops = ev.graph.iter().flat_map(|g| {
        g.edges
            .iter()
            .filter(|e| e.kind == "DataFlow")
            .filter_map(|e| match (&g.nodes[e.from].symbol, &g.nodes[e.to].symbol) {
                (
                    Some(SymbolRef::Variable {
                        start_byte: a,
                        end_byte: b,
                        ..
                    }),
                    Some(SymbolRef::Variable {
                        start_byte: c,
                        end_byte: d,
                        ..
                    }),
                ) => Some(([*a, *b], [*c, *d])),
                _ => None,
            })
    });
    let hops = hops.collect();
    let verdict = ev
        .reasoning
        .and_then(|r| r.reachability)
        .map(|r| format!("{r:?}"))
        .unwrap();
    (verdict, hops)
}

pub fn node(b: &Built, file: &str, bytes: Bytes, access: VarAccess) -> NodeIndex {
    let g: &Graph = &b.cpg().graph;
    let found: Vec<_> = g
        .node_indices()
        .filter(|&n| at(&g[n], file, bytes, access))
        .collect();
    assert_eq!(found.len(), 1, "{access:?} at {bytes:?}");
    found[0]
}

/// Reachability of `sink` from `root` with the hops in `masked` withheld, return flow on.
pub fn reach_masked(
    b: &Built,
    root: NodeIndex,
    sink: NodeIndex,
    masked: &[(NodeIndex, NodeIndex)],
) -> Reachability {
    let cpg = b.cpg();
    let order = AstOrderView::new(cpg, &b.session.repo.files);
    let excluded = masked.iter().copied().collect();
    let trace = cpg.taint_trace_nodes_excluding_with_mode(
        &[root],
        Some(&order),
        &excluded,
        ReturnFlowMode::On,
    );
    reachability_for_node_from_ordered(cpg, &trace, root, sink, Some(&order), &mut Vec::new())
}

pub fn parse_all(files: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    let parse = |(p, s): &(&str, &str)| {
        (
            p.to_string(),
            ParsedFile::parse(p, s, Language::from_path(p).unwrap()).unwrap(),
        )
    };
    files.iter().map(parse).collect()
}

pub fn hashes(f: &BTreeMap<String, ParsedFile>) -> BTreeMap<String, String> {
    compute_file_hashes(
        &f.iter()
            .map(|(p, f)| (p.clone(), f.source.clone()))
            .collect(),
    )
}

/// The weak edge of `case.py`'s owner `case`: store `w` = (statement, target) to read `r`.
pub fn pair(src: &str, w: (&str, &str), r: (&str, &str)) -> Edge {
    want(src, "case.py", ("case", 1), w, r)
}

pub fn only_weak(edges: &[Edge]) -> bool {
    edges.iter().all(|e| e.label == WEAK)
}
