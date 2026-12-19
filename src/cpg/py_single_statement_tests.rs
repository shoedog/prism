//! #1085: a Python function whose statement universe is one node is labelled by
//! reaching definitions instead of the NoCfgEdges fallback, under the
//! certificate of `cfg::py_single`. Label-only: the DataFlow edge set must not
//! move (every row below keeps its endpoints on the base, only the label
//! differs).
use super::*;
use crate::ast::ParsedFile;
use crate::data_flow::test_support::label_snapshot;
use crate::languages::Language;
use std::collections::BTreeMap;

fn labels(language: Language, ext: &str, source: &str) -> (Vec<String>, usize) {
    let name = format!("a.{ext}");
    let file = ParsedFile::parse(&name, source, language).unwrap();
    assert_eq!(file.parse_error_count, 0, "{source}");
    let cpg = CodePropertyGraph::build(&BTreeMap::from([(name, file)]));
    let mut rows: Vec<String> = label_snapshot(&cpg.dfg)
        .into_iter()
        .map(|((from, to), label)| {
            format!(
                "{}:{}@{}->{}@{}:{label:?}",
                from.function, from.path, from.line, to.path, to.line
            )
        })
        .collect();
    rows.sort();
    (rows, cpg.dfg_label_stats.dfg_rd_functions_without_cfg)
}

fn py(source: &str) -> (Vec<String>, usize) {
    labels(Language::Python, "py", source)
}

fn exact(row: &str) -> String {
    format!("{row}:Exact")
}
fn cfg_incomplete(row: &str) -> String {
    format!("{row}:NameOnly(CfgIncomplete)")
}

#[test]
fn one_statement_return_is_exact() {
    let (rows, without_cfg) = py("def f(v):\n    return v\n");
    assert_eq!(rows, [exact("f:v@1->v@2")]);
    assert_eq!(without_cfg, 0);
    let (rows, without_cfg) = py("def f(v):\n    return g(\n        v)\n");
    assert_eq!(rows, [exact("f:v@1->v@3")]);
    assert_eq!(without_cfg, 0);
}

#[test]
fn one_line_def_keeps_a_doubt_but_not_cfg_incomplete() {
    // The formal's def line is the statement's line: SameLine, exactly as the JS family's
    // `function f(c) { exec(c); }` (js_single_statement_tests).
    let (rows, without_cfg) = py("def f(v): return g(v)\n");
    assert_eq!(rows, ["f:v@1->v@1:NameOnly(SameLine)"]);
    assert_eq!(without_cfg, 0);
}

#[test]
fn semicolon_statements_on_one_line_are_one_node() {
    let (rows, without_cfg) = py("def f(v):\n    y = g(v); return y\n");
    assert_eq!(rows, [exact("f:v@1->v@2")]);
    assert_eq!(without_cfg, 0);
}

/// Controls: each stays `NameOnly(CfgIncomplete)` and the owner stays without a CFG.
fn assert_refused(name: &str, source: &str, owner: &str) {
    let (rows, without_cfg) = py(source);
    let own: Vec<&String> = rows
        .iter()
        .filter(|row| row.starts_with(&format!("{owner}:")))
        .collect();
    assert!(!own.is_empty(), "{name}: no edge of {owner} in {rows:?}");
    assert!(
        own.iter()
            .all(|row| row.ends_with(":NameOnly(CfgIncomplete)")),
        "{name}: {rows:?}"
    );
    assert!(without_cfg >= 1, "{name}: {without_cfg}");
}

#[test]
fn control_walrus_keeps_the_fallback() {
    assert_refused("walrus", "def f(v):\n    return (y := v) + y\n", "f");
}

#[test]
fn control_comprehension_keeps_the_fallback() {
    assert_refused(
        "comprehension",
        "def f(v, x):\n    return [v for _ in x]\n",
        "f",
    );
}

#[test]
fn control_lambda_keeps_the_fallback() {
    assert_refused("lambda", "def f(v):\n    return lambda: v\n", "f");
    assert_refused("lambda-arg", "def f(v):\n    return g(v, lambda: 0)\n", "f");
}

#[test]
fn control_del_keeps_the_fallback() {
    assert_refused("del", "def f(v):\n    del v\n", "f");
    assert_refused("del-other", "def f(v, w):\n    g(v); del w\n", "f");
}

#[test]
fn control_rebinding_the_formal_keeps_the_fallback() {
    // Two defs of base `v` on one node (the formal's and the body's): distinctness refuses.
    let (rows, without_cfg) = py("def f(v):\n    v = g(v)\n");
    assert_eq!(
        rows,
        [cfg_incomplete("f:v@1->v@2"), cfg_incomplete("f:v@2->v@1")]
    );
    assert_eq!(without_cfg, 1);
    let (rows, without_cfg) = py("def f(v):\n    v += 1\n");
    assert_eq!(
        rows,
        [cfg_incomplete("f:v@1->v@2"), cfg_incomplete("f:v@2->v@1")]
    );
    assert_eq!(without_cfg, 1);
}

#[test]
fn control_nested_def_keeps_the_fallback() {
    assert_refused("nested-def", "def f(v):\n    def h(b=v): return b\n", "f");
}

#[test]
fn control_global_and_nonlocal_keep_the_fallback() {
    assert_refused("global", "def f(v):\n    global x; g(v)\n", "f");
    assert_refused(
        "nonlocal",
        "def o():\n    x = 1\n    def f(v):\n        nonlocal x; g(v, x)\n    return f\n",
        "f",
    );
}

#[test]
fn control_import_keeps_the_fallback() {
    // Beyond the design's list: an import binds a local name with no recorded def.
    assert_refused("import", "def f(v):\n    import v; g(v)\n", "f");
}

#[test]
fn control_two_statement_function_is_unchanged() {
    let (rows, without_cfg) = py("def f(v):\n    w = g(v)\n    return w\n");
    assert_eq!(rows, [exact("f:v@1->v@2"), exact("f:w@2->w@3")]);
    assert_eq!(without_cfg, 0);
}

#[test]
fn control_js_function_of_the_same_shape_is_unchanged() {
    let (rows, without_cfg) = labels(
        Language::JavaScript,
        "js",
        "function f(v) {\n  return v;\n}\n",
    );
    assert_eq!(rows, [exact("f:v@1->v@2")]);
    assert_eq!(without_cfg, 0);
    let (rows, without_cfg) = labels(
        Language::JavaScript,
        "js",
        "function f(v) {\n  v = g(v);\n}\n",
    );
    assert!(
        rows.iter()
            .all(|row| row.ends_with(":NameOnly(CfgIncomplete)")),
        "{rows:?}"
    );
    assert_eq!(without_cfg, 1);
}

#[test]
fn without_cfg_counter_falls_by_the_admitted_owners_only() {
    // Two admitted one-node owners, one refused one-node owner, one two-statement owner.
    let source = "def a(v):\n    return v\n\ndef b(v):\n    return g(v)\n\n\
                  def c(v):\n    v = g(v)\n\ndef d(v):\n    w = g(v)\n    return w\n";
    let (rows, without_cfg) = py(source);
    assert_eq!(without_cfg, 1, "{rows:?}");
    assert!(rows.contains(&exact("a:v@1->v@2")), "{rows:?}");
    assert!(rows.contains(&exact("b:v@4->v@5")), "{rows:?}");
}

#[test]
fn methods_and_inline_if_are_one_node() {
    let (rows, without_cfg) = py("class C:\n    def m(self, v):\n        return v\n");
    assert_eq!(rows, [exact("m:v@2->v@3")]);
    assert_eq!(without_cfg, 0);
    // No back edge: an inline `if` only skips; the formal is the only def of `v`.
    let (rows, without_cfg) = py("def f(v):\n    if v: return g(v)\n");
    assert_eq!(rows, [exact("f:v@1->v@2")]);
    assert_eq!(without_cfg, 0);
}

#[test]
fn decorated_owner_is_admitted_but_its_formal_edge_keeps_cfg_incomplete() {
    // A decorated owner's formal edge is `cfg_incomplete` with RD available on the base too, for a
    // two-statement body (`f:v@1->v@3`, the def sits on the decorator line); the one-node admission
    // moves only the availability counter here, never to a wrong `exact` on a decorator read.
    let (rows, without_cfg) = py("@deco(v)\ndef f(v):\n    return v\n");
    assert_eq!(
        rows,
        [cfg_incomplete("f:v@1->v@1"), cfg_incomplete("f:v@1->v@3")]
    );
    assert_eq!(without_cfg, 0);
    let (rows, _) = py("@deco\ndef f(v):\n    w = g(v)\n    return w\n");
    assert_eq!(rows, [cfg_incomplete("f:v@1->v@3"), exact("f:w@3->w@4")]);
}
