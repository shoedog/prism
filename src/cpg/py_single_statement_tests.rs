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
fn semicolon_statements_on_one_line_keep_the_fallback() {
    // #1105 fold 1: the certificate admits exactly one simple statement (rule a); a second
    // statement on the line can rebind or never run (`return; g(v)`, below).
    assert_refused("semicolon", "def f(v):\n    y = g(v); return y\n", "f");
    assert_refused("trailing-semicolon", "def f(v):\n    return g(v);\n", "f");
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

/// A spelling the Python read certificate (#1085 S1, `ast/python/read_roles.rs`) counts as no
/// read gets no edge at all: there is no label left to keep at the fallback.
fn assert_no_edge(name: &str, source: &str, owner: &str) {
    let (rows, _) = py(source);
    assert!(
        rows.iter()
            .all(|row| !row.starts_with(&format!("{owner}:"))),
        "{name}: {rows:?}"
    );
}

#[test]
fn control_del_keeps_the_fallback() {
    // A `del` target is no read (#1085 S1): the formal has no edge to it.
    assert_no_edge("del", "def f(v):\n    del v\n", "f");
    assert_refused("del-other", "def f(v, w):\n    g(v); del w\n", "f");
}

#[test]
fn control_rebinding_the_formal_keeps_the_fallback() {
    // Two defs of base `v` on one node (the formal's and the body's): distinctness refuses.
    // The formal is no read (#1085 S1), so the body def has no edge back to line 1.
    let (rows, without_cfg) = py("def f(v):\n    v = g(v)\n");
    assert_eq!(rows, [cfg_incomplete("f:v@1->v@2")]);
    assert_eq!(without_cfg, 1);
    let (rows, without_cfg) = py("def f(v):\n    v += 1\n");
    assert_eq!(rows, [cfg_incomplete("f:v@1->v@2")]);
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
fn methods_are_one_node_and_inline_if_is_unchanged() {
    let (rows, without_cfg) = py("class C:\n    def m(self, v):\n        return v\n");
    assert_eq!(rows, [exact("m:v@2->v@3")]);
    assert_eq!(without_cfg, 0);
    // An inline `if` has a CFG edge on the base already (RD-available, `exact` there): it never
    // reaches the one-node certificate, which would refuse the compound statement (rule a).
    let (rows, without_cfg) = py("def f(v):\n    if v: return g(v)\n");
    assert_eq!(rows, [exact("f:v@1->v@2")]);
    assert_eq!(without_cfg, 0);
}

#[test]
fn decorated_owner_keeps_the_fallback() {
    // A decorated owner's formal edge is `cfg_incomplete` with RD available on the base too, for a
    // two-statement body (`f:v@1->v@3`, the def sits on the decorator line), so admitting it gains no
    // `exact`; #1105 fold 1 admits a plain `function_definition` owner only.
    let (rows, without_cfg) = py("@deco(v)\ndef f(v):\n    return v\n");
    assert_eq!(
        rows,
        [cfg_incomplete("f:v@1->v@1"), cfg_incomplete("f:v@1->v@3")]
    );
    assert_eq!(without_cfg, 1);
    let (rows, _) = py("@deco\ndef f(v):\n    w = g(v)\n    return w\n");
    assert_eq!(rows, [cfg_incomplete("f:v@1->v@3"), exact("f:w@3->w@4")]);
}

/// Review round 1 of #1105, finding class 1: a binding the producer records no def for. Every row
/// was a wrong `exact` on 6a75982fe (CPython reads the rebound value).
#[test]
fn review_unrecorded_binders_keep_the_fallback() {
    for (name, source) in [
        (
            "with-tuple",
            "def f(a):\n    with g() as (a, b): return a\n",
        ),
        ("with-list", "def f(a):\n    with g() as [a, b]: return a\n"),
        (
            "with-second-item",
            "def f(a):\n    with x() as x, h() as (a, b): return a\n",
        ),
        (
            "with-parenthesized",
            "def f(a):\n    with (g() as (a, b)): return a\n",
        ),
        (
            "async-with",
            "async def f(a):\n    async with g() as (a, b): return a\n",
        ),
        (
            "with-nested",
            "def f(a):\n    with g() as (b, (a, c)): return a\n",
        ),
        (
            "with-star",
            "def f(a):\n    with g() as (b, *a): return a\n",
        ),
        (
            "with-two-reads",
            "def f(a):\n    with g() as (a, b): return a, b\n",
        ),
        ("type-semicolon", "def f(a):\n    type a = int; return a\n"),
        (
            "type-own-line",
            "def f(v):\n    type v = int\n    return v\n",
        ),
        (
            "match-capture",
            "def f(v):\n    match g():\n        case v if v: pass\n",
        ),
        ("nfkc", "def f(v):\n    \u{ff56} = 0; return v\n"),
        (
            "mangled",
            "class C:\n    def m(self, __v):\n        _C__v = 0; return __v\n",
        ),
    ] {
        let owner = if name == "mangled" { "m" } else { "f" };
        assert_refused(name, source, owner);
    }
}

/// Review round 1 of #1105, finding class 2: an identifier spelled like a formal that never loads
/// it (a keyword-argument name, an attribute name, an annotation). Wrong `exact` on 6a75982fe.
#[test]
fn review_non_read_spellings_keep_the_fallback() {
    // A keyword name and the attribute after `.` are no reads (#1085 S1): no edge is left.
    assert_no_edge("keyword-name", "def f(v):\n    return g(v=0)\n", "f");
    assert_no_edge(
        "attribute-name",
        "def f(v):\n    return g(v=0,\n             o.v)\n",
        "f",
    );
    assert_refused("annotation", "def f(v):\n    x: v\n", "f");
    assert_refused("annotated-value", "def f(v):\n    x: v = 1\n", "f");
}

/// Review round 1 of #1105, finding class 3: code after `return` or `raise` on the line never runs.
/// Wrong `exact` on 6a75982fe.
#[test]
fn review_dead_code_on_the_line_keeps_the_fallback() {
    assert_refused("after-return", "def f(v):\n    return; g(v)\n", "f");
    assert_refused("after-raise", "def f(v):\n    raise E; g(v)\n", "f");
}

/// Refusals the certificate makes although the base edge is right: the recall cost of a closed
/// certificate (#1105 fold 1). `exact` on 6a75982fe, `cfg_incomplete` on the base and here.
#[test]
fn conservative_refusals_keep_the_fallback() {
    for (name, source) in [
        // Rule a: a compound statement, although the bound names are other names or no names.
        (
            "with-other-names",
            "def f(a):\n    with g() as (x, y): return a\n",
        ),
        (
            "with-attribute",
            "def f(a):\n    with g() as a.b: return a\n",
        ),
        // Rule b: an annotated assignment.
        ("annotated-int", "def f(v):\n    x: int = g(v)\n"),
        // Rule d: a value spelling that also has a non-read occurrence.
        ("keyword-same-name", "def f(v):\n    return g(v=v)\n"),
        (
            "attribute-same-name",
            "def f(self, client):\n    self.client = client\n",
        ),
        (
            "annotation-read",
            "def f(v: int) -> int:\n    return int(v)\n",
        ),
        ("default-reads-outer", "def f(v, w=v):\n    return w\n"),
        (
            "default-other-line",
            "def f(v,\n      w=v):\n    return w\n",
        ),
    ] {
        assert_refused(name, source, "f");
    }
    // The recursive call's argument -> formal edge is the call graph's (`exact` on the base); only
    // the owner's own formal edge keeps the fallback (the function name is a non-read spelling).
    let (rows, without_cfg) = py("def f(v):\n    return f(v)\n");
    assert!(rows.contains(&cfg_incomplete("f:v@1->v@2")), "{rows:?}");
    assert_eq!(without_cfg, 1);
}

/// The ordinary shapes the corpora's promotions are made of stay `exact` (#1105 fold 1 controls).
#[test]
fn ordinary_single_statements_are_exact() {
    for (source, row) in [
        ("def f(v):\n    g(v)\n", "f:v@1->v@2"),
        ("def f(v):\n    y = g(v)\n", "f:v@1->v@2"),
        ("def f(self, v):\n    self.x = v\n", "f:v@1->v@2"),
        ("def f(self, k, v):\n    self.d[k] = v\n", "f:v@1->v@2"),
        ("def f(v):\n    raise E(v)\n", "f:v@1->v@2"),
        ("def f(v):\n    raise E() from v\n", "f:v@1->v@2"),
        ("def f(v):\n    assert v, \"m\"\n", "f:v@1->v@2"),
        ("async def f(v):\n    return await g(v)\n", "f:v@1->v@2"),
        ("def f(v):\n    yield v\n", "f:v@1->v@2"),
        ("def f(v, w=1):\n    return g(v, w)\n", "f:v@1->v@2"),
        (
            "def f(v: int, *a: str, k=None, **kw) -> str:\n    return g(v, *a, key=k, **kw)\n",
            "f:v@1->v@2",
        ),
        ("def f(v):\n    return g(x=v)\n", "f:v@1->v@2"),
        ("def f(v):\n    return f\"{v!r}\" \"s\"\n", "f:v@1->v@2"),
        (
            "def f(v, d):\n    return {v: d[1:2], 'k': [v, (v,)], **d}\n",
            "f:v@1->v@2",
        ),
        (
            "def f(v):\n    return -v if not v else v ** 2\n",
            "f:v@1->v@2",
        ),
        // Path-insensitive inside an expression, as in a multi-statement owner (base `exact` there):
        // a read in a short-circuit operand, a conditional arm, a chained comparison or an assert
        // message.
        ("def f(v):\n    return False and g(v)\n", "f:v@1->v@2"),
        ("def f(v):\n    assert True, g(v)\n", "f:v@1->v@2"),
        ("def f(v):\n    return 1 < 0 < g(v)\n", "f:v@1->v@2"),
        (
            "def f(v):  # c\n    return g(  # c\n        v)\n",
            "f:v@1->v@3",
        ),
    ] {
        let (rows, without_cfg) = py(source);
        assert!(rows.contains(&exact(row)), "{source}: {rows:?}");
        assert_eq!(without_cfg, 0, "{source}");
    }
}
