//! Trace rows beyond the matrix files (track stmt-span S0a): a target rooted at no name beside a
//! def, unlisted kinds and stored closures across lines, the pair buckets, and the records
//! (`file`, `pair`, `total`, `no_table`) the trace prints.
use super::{endpoint, records, summarize, Summary};
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode, VarAccess};
use crate::languages::Language;
use petgraph::graph::NodeIndex;
use serde_json::Value;
use std::collections::BTreeMap;

struct Built {
    cpg: CodePropertyGraph,
    files: BTreeMap<String, ParsedFile>,
    summary: Summary,
}

fn build(sources: &[(&str, &str, Language)]) -> Built {
    let files: BTreeMap<String, ParsedFile> = sources
        .iter()
        .map(|(path, src, lang)| {
            (
                path.to_string(),
                ParsedFile::parse(path, src, *lang).unwrap(),
            )
        })
        .collect();
    let cpg = CodePropertyGraph::build(&files);
    let summary = summarize(&cpg, &files);
    Built {
        cpg,
        files,
        summary,
    }
}

/// The Variable node of `file` on `line` with this access whose path prints as `path`.
fn node(b: &Built, file: &str, line: usize, access: VarAccess, path: &str) -> NodeIndex {
    let at = &b.cpg.location_index[&(file.to_string(), line)];
    at.iter()
        .copied()
        .find(|&i| {
            matches!(&b.cpg.graph[i], CpgNode::Variable { path: p, access: a, .. }
                if *a == access && p.to_string() == path)
        })
        .unwrap_or_else(|| panic!("no {access:?}({path}) on {file}:{line}"))
}

fn pair(b: &Built, file: &str, line: usize, u: &str, d: &str) -> String {
    let (u, d) = (
        node(b, file, line, VarAccess::Use, u),
        node(b, file, line, VarAccess::Def, d),
    );
    b.summary
        .pairs(file)
        .into_iter()
        .find(|p| p.use_node == u && p.def_node == d)
        .map(|p| p.class)
        .unwrap_or_else(|| "missing".into())
}

fn count(b: &Built, file: &str, block: &str, key: &str) -> u64 {
    b.summary.files[file].count(block, key)
}

const BASELESS_PY: &str = "def g(x):
    import os; y = os
    \"s\".q, z = 1, x
";

#[test]
fn target_rooted_at_no_name_beside_a_def() {
    let b = build(&[("b.py", BASELESS_PY, Language::Python)]);
    assert_eq!(pair(&b, "b.py", 2, "os", "y"), "feeds:copy");
    assert_eq!(
        pair(&b, "b.py", 3, "x", "\"s\".q"),
        "kept:unexplained:assignment",
        "no site target has the Def's base, so the origin is the enclosing site kind"
    );
    assert_eq!(pair(&b, "b.py", 3, "x", "z"), "feeds:copy");
    assert_eq!(
        count(&b, "b.py", "unmapped", "targets:assignment"),
        1,
        "the literal-rooted target maps to no Def"
    );
}

const MODULE_PY: &str = "y = 1
x = y
def g(d, k):
    d[
        k] = k
";

#[test]
fn module_reads_are_unmapped_and_the_lowest_byte_read_wins_across_lines() {
    let b = build(&[("m.py", MODULE_PY, Language::Python)]);
    assert_eq!(
        count(&b, "m.py", "unmapped", "reads"),
        1,
        "module code has no Variable nodes: the read of y maps to no Use"
    );
    let u = node(&b, "m.py", 5, VarAccess::Use, "k");
    let across = b.summary.across("m.py");
    let roles: Vec<_> = across
        .iter()
        .filter(|(x, _, _)| *x == u)
        .map(|e| e.2)
        .collect();
    assert_eq!(
        roles,
        vec![crate::languages::write_sites::FeedRole::Key],
        "the index k (earlier on its line) is the witness, not the stored k"
    );
}

const UNLISTED_PY: &str = "def g(h, x, a):
    t = h(x as y)
    t = h(
        x as y)
    t = (lambda:
        a)
";

const UNLISTED_GO: &str = "package p

func f(F func(), a int) {
\tu := F[int, string]
\tw := (
\t\tF[int, string])
\t_, _ = u, w
}
";

#[test]
fn unlisted_kinds_and_closures_across_lines() {
    let b = build(&[
        ("u.py", UNLISTED_PY, Language::Python),
        ("u.go", UNLISTED_GO, Language::Go),
    ]);
    assert_eq!(
        pair(&b, "u.py", 2, "x", "t"),
        "kept:unknown:unlisted_kind:as_pattern"
    );
    assert_eq!(
        count(
            &b,
            "u.py",
            "cross_line_occurrences",
            "unknown:unlisted_kind:as_pattern"
        ),
        2,
        "x and y below the wrapped call"
    );
    assert_eq!(
        count(
            &b,
            "u.py",
            "cross_line_occurrences",
            "deferred:closure_value"
        ),
        1
    );
    assert_eq!(
        pair(&b, "u.go", 4, "F", "u"),
        "kept:unknown:unlisted_kind:type_instantiation_expression"
    );
    assert!(
        count(
            &b,
            "u.go",
            "cross_line_occurrences",
            "unknown:unlisted_kind:type_instantiation_expression"
        ) >= 1
    );
}

/// One line of `n` targets paired element-wise with `n` values: n * n same-line pairs.
fn wide_line(n: usize) -> String {
    let lefts: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
    let rights: Vec<String> = (0..n).map(|i| format!("b{i}")).collect();
    format!("    {} = {}\n", lefts.join(", "), rights.join(", "))
}

#[test]
fn line_pairs_fall_into_their_buckets() {
    let mut src = String::from("def g():\n");
    for n in [5, 9, 20, 33] {
        src.push_str(&wide_line(n));
    }
    let b = build(&[("w.py", &src, Language::Python)]);
    for (bucket, n) in [("17-64", 5), ("65-256", 9), ("257-1024", 20), (">1024", 33)] {
        assert_eq!(
            count(&b, "w.py", "line_pairs", bucket),
            1,
            "{n} x {n}: {:?}",
            b.summary.files["w.py"]
        );
    }
    assert_eq!(count(&b, "w.py", "line_pairs", "1-16"), 0);
}

fn parse_records(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|l| serde_json::from_str(l).expect("a JSON record"))
        .collect()
}

fn events<'v>(recs: &'v [Value], event: &str) -> Vec<&'v Value> {
    recs.iter().filter(|r| r["event"] == event).collect()
}

#[test]
fn records_print_file_pair_total_and_no_table_events() {
    let b = build(&[
        ("a.rs", "fn f(x: i32) { let y = x; }\n", Language::Rust),
        ("b.py", BASELESS_PY, Language::Python),
        ("empty.py", "pass\n", Language::Python),
    ]);
    let recs = parse_records(&records(&b.cpg, &b.files, &b.summary, 7, true));
    assert!(recs.iter().all(|r| r["build"] == 7), "{recs:?}");
    let files = events(&recs, "file");
    assert_eq!(files.len(), 1, "a file without counts prints no record");
    assert_eq!(files[0]["file"], "b.py");
    assert_eq!(files[0]["language"], "python");
    let pairs = events(&recs, "pair");
    assert_eq!(pairs.len(), b.summary.pairs("b.py").len());
    let feeds = pairs
        .iter()
        .find(|p| p["class"] == "feeds:copy" && p["def"]["path"] == "z")
        .expect("the z pair");
    assert_eq!(feeds["witness"]["text"], "x");
    assert_eq!(feeds["use"]["line"], 3);
    assert_eq!(feeds["use"]["owner"], "g");
    let kept = pairs
        .iter()
        .find(|p| p["class"] == "kept:unexplained:assignment")
        .expect("the kept pair");
    assert!(kept["witness"].is_null(), "a kept pair has no witness");
    let totals = events(&recs, "total");
    assert_eq!(totals.len(), 1);
    assert_eq!(totals[0]["language"], "python");
    assert_eq!(totals[0]["files"], 2, "the empty file still counts");
    let no_table = events(&recs, "no_table");
    assert_eq!(no_table.len(), 1);
    assert_eq!(no_table[0]["language"], "rust");
    assert_eq!(no_table[0]["files"], 1);
    assert_eq!(
        no_table[0]["line_pairs"],
        b.summary.no_table["rust"]["line_pairs"]
    );
    let without = parse_records(&records(&b.cpg, &b.files, &b.summary, 7, false));
    assert!(events(&without, "pair").is_empty());
    assert_eq!(without.len(), recs.len() - pairs.len());
}

#[test]
fn endpoint_of_a_non_variable_is_null() {
    let b = build(&[("b.py", BASELESS_PY, Language::Python)]);
    let function = b
        .cpg
        .graph
        .node_indices()
        .find(|&i| matches!(b.cpg.graph[i], CpgNode::Function { .. }))
        .expect("a function node");
    assert_eq!(endpoint(&b.cpg, function), Value::Null);
    let past = NodeIndex::new(b.cpg.graph.node_count() + 10);
    assert_eq!(endpoint(&b.cpg, past), Value::Null);
    let z = node(&b, "b.py", 3, VarAccess::Def, "z");
    assert_eq!(endpoint(&b.cpg, z)["path"], "z");
}
