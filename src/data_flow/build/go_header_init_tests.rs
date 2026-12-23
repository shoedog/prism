//! Go header-initializer write (#1089 slice A2). Every row is checked on the base producer (the
//! rule switched off through `with_rule_disabled`) and on the head, so a drop row fails on base
//! and a keep row is not vacuous.
use super::go_header_init::{captured_trace, with_rule_disabled};
use super::{FileRefs, Producer};
use crate::ast::ParsedFile;
use crate::languages::Language;

fn refs(src: &str) -> (FileRefs, FileRefs) {
    let parsed = ParsedFile::parse("t.go", src, Language::Go).unwrap();
    let path = "t.go".to_string();
    let base = with_rule_disabled(|| Producer::file_refs(&path, &parsed));
    let head = Producer::file_refs(&path, &parsed);
    (base, head)
}

fn has(refs: &FileRefs, path: &str, def_line: usize, use_line: usize) -> bool {
    refs.edges.iter().any(|e| {
        e.from.path.to_string() == path && e.from.line == def_line && e.to.line == use_line
    })
}

fn src(body: &str) -> String {
    format!("package p\nfunc get() int {{ return 0 }}\nfunc use(...interface{{}}) {{}}\n{body}")
}

/// (path, def line, use line, kept). Returns the head minus base `dfg_pruned_dominated`.
fn check(name: &str, body: &str, rows: &[(&str, usize, usize, bool)]) -> usize {
    let (base, head) = refs(&src(body));
    let mut failures = Vec::new();
    for (path, d, u, keep) in rows {
        if !has(&base, path, *d, *u) {
            failures.push(format!(
                "{name}: inadmissible: no base edge {path} {d}->{u}"
            ));
        }
        if has(&head, path, *d, *u) != *keep {
            failures.push(format!("{name}: {path} {d}->{u} expected kept={keep}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    head.rd_function_stats.dfg_pruned_dominated - base.rd_function_stats.dfg_pruned_dominated
}

fn dropped(name: &str, body: &str, rows: &[(&str, usize, usize)]) -> usize {
    let rows: Vec<_> = rows.iter().map(|(p, d, u)| (*p, *d, *u, false)).collect();
    let delta = check(name, body, &rows);
    assert!(delta > 0, "{name}: dfg_pruned_dominated did not rise");
    delta
}

fn kept(name: &str, body: &str, rows: &[(&str, usize, usize)]) {
    let rows: Vec<_> = rows.iter().map(|(p, d, u)| (*p, *d, *u, true)).collect();
    assert_eq!(check(name, body, &rows), 0, "{name}: a pair was counted");
}

// Line numbers: `src` puts the body at line 4.

#[test]
fn plain_header_drops_the_outer_def_and_keeps_the_header_use_and_def() {
    let body = "func f() {\n\tx := 1\n\tif x = get(); x > 0 {\n\t\tuse(x)\n\t}\n\tuse(x)\n}\n";
    let counted = dropped("plain", body, &[("x", 5, 6)]);
    let (base, head) = refs(&src(body));
    // Each counted raw drop is one raw edge fewer (the producer visits `x := 1` twice).
    assert_eq!(counted, base.edges.len() - head.edges.len());
    // The header row keeps its Use, and the initializer's def keeps its outgoing edges.
    assert!(head
        .uses
        .values()
        .flatten()
        .any(|u| u.path.to_string() == "x" && u.line == 6));
    assert!(has(&head, "x", 6, 7) && has(&head, "x", 6, 9));
    // The same-line pair from the initializer's def to the condition is never emitted.
    assert!(!has(&head, "x", 6, 6));
}

#[test]
fn else_if_parallel_comma_ok_and_formal_headers_drop() {
    dropped(
        "else-if",
        "func f(c bool) {\n\tx := 1\n\tif c {\n\t\tuse(x)\n\t} else if x = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 8)],
    );
    dropped(
        "parallel",
        "func pair() (int, int) { return 1, 1 }\nfunc f() {\n\ta, x := 1, 1\n\tif a, x = pair(); x > 0 {\n\t\tuse(a, x)\n\t}\n}\n",
        &[("x", 6, 7)],
    );
    dropped(
        "comma-ok",
        "func f(m map[int]int) {\n\tv, ok := 0, false\n\tif v, ok = m[1]; ok {\n\t\tuse(v, ok)\n\t}\n}\n",
        &[("ok", 5, 6)],
    );
    dropped(
        "formal",
        "func f(x int) {\n\tif x = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 4, 5)],
    );
}

#[test]
fn defs_below_the_header_in_a_loop_drop() {
    let body = "func f(n int) {\n\tx := 1\n\tfor i := 0; i < n; i++ {\n\t\tif x = get(); x > 0 {\n\t\t\tuse(x)\n\t\t\tx = 4\n\t\t}\n\t\tx = 3\n\t}\n}\n";
    dropped("loop", body, &[("x", 5, 7), ("x", 9, 7), ("x", 11, 7)]);
}

#[test]
fn two_raw_spans_on_one_row_count_twice_and_remove_one_edge() {
    let body = "func f(n int) {\n\tx := 0\n\tfor i := 0; i < n; i++ {\n\t\tif x = get(); x > 0 {\n\t\t\tx = 1; x = 2\n\t\t}\n\t\tuse(x)\n\t}\n}\n";
    let counted = dropped("two-to-one", body, &[("x", 5, 7), ("x", 8, 7)]);
    let (base, head) = refs(&src(body));
    assert_eq!(counted, base.edges.len() - head.edges.len());
    let into = |r: &FileRefs| {
        r.edges
            .iter()
            .filter(|e| e.from.line == 8 && e.to.line == 7)
            .count()
    };
    assert_eq!(into(&base), 2, "two raw edges before coalescing");
    assert_eq!(into(&head), 0);
}

// ---- refusals: the pair is kept ----

#[test]
fn g1_split_or_shared_headers_keep() {
    kept(
        "split-cond",
        "func f() {\n\tx := 1\n\tif x = get();\n\tx > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 7)],
    );
    kept(
        "split-keyword",
        "func f() {\n\tx := 1\n\tif\n\tx = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 7)],
    );
    kept(
        "two-headers",
        "func f() {\n\tx := 1\n\tif x = get(); x > 0 { use(1) }; if x = get(); x > 1 { use(2) }\n\tuse(x)\n}\n",
        &[("x", 5, 6)],
    );
}

#[test]
fn g2_g3_initializer_shapes_keep() {
    kept(
        "compound",
        "func f() {\n\tx := 1\n\tif x += 1; x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 6)],
    );
    kept(
        "paren-target",
        "func f() {\n\tx := 1\n\tif (x) = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 6)],
    );
    kept(
        "rhs-read",
        "func inc(v int) int { return v + 1 }\nfunc f() {\n\tx := 1\n\tif x = inc(x); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 6, 7)],
    );
    // `f` is spelled twice in the initializer (a field name): kept; `ok` passes and drops.
    check(
        "field-name-spelling",
        "type T struct{ f int }\nfunc g(t *T) {\n\tf, ok := 1, false\n\tif f, ok = t.f, true; ok && f > 0 {\n\t\tuse(f)\n\t}\n}\n",
        &[("f", 6, 7, true), ("ok", 6, 7, false)],
    );
}

#[test]
fn g4_other_occurrences_on_the_row_keep() {
    kept(
        "sibling-before",
        "func f() {\n\tx := 1\n\tuse(x); if x = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 6)],
    );
    kept(
        "inline-loop",
        "func f() {\n\tx := 1\n\tif x = get(); x >= 0 { for x < 3 {\n\t\tx = 3\n\t} }\n}\n",
        &[("x", 5, 6)],
    );
    kept(
        "storage-read",
        "type T struct{ f int }\nfunc mk() *T { return &T{} }\nfunc f() {\n\tp := mk()\n\tif p = mk(); p.f > 0 {\n\t\tuse(p)\n\t}\n}\n",
        &[("p", 7, 8)],
    );
}

#[test]
fn g5_jumps_keep() {
    kept(
        "label",
        "func f() {\n\tx := 1\n\tn := 0\nagain:\n\tif x = get(); x > 0 {\n\t\tuse(x)\n\t}\n\tif n < 2 {\n\t\tn++\n\t\tgoto again\n\t}\n}\n",
        &[("x", 5, 8)],
    );
}

#[test]
fn b1_package_level_name_keeps() {
    kept(
        "pkg",
        "var g int\nfunc f() {\n\tg = 1\n\tif g = get(); g > 0 {\n\t\tuse(g)\n\t}\n}\n",
        &[("g", 6, 7)],
    );
}

#[test]
fn b2_b3_capture_and_address_keep() {
    kept(
        "deferred-read",
        "func f() {\n\tx := 1\n\tdefer func() { use(x) }()\n\tif x = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 7)],
    );
    kept(
        "address",
        "func f() {\n\tx := 1\n\tp := &x\n\tuse(p)\n\tif x = get(); x > 0 {\n\t\tuse(x)\n\t}\n}\n",
        &[("x", 5, 8)],
    );
}

#[test]
fn b4_pointer_receiver_call_and_method_value_keep() {
    // Section 8: `x.ptr()` passes `&x`; the initializer reads 7 through `*p`.
    kept(
        "ptr-call",
        "type N int\nfunc (n *N) ptr() *N { return n }\nfunc f() bool {\n\tx := N(7)\n\tp := x.ptr()\n\tif x = *p + 1; x == 8 {\n\t\treturn true\n\t}\n\treturn false\n}\n",
        &[("x", 7, 9)],
    );
    kept(
        "method-value",
        "type N int\nfunc (n *N) ptr() *N { return n }\nfunc f() bool {\n\tx := N(7)\n\tg := x.ptr\n\tif x = *g() + 1; x == 8 {\n\t\treturn true\n\t}\n\treturn false\n}\n",
        &[("x", 7, 9)],
    );
}

/// The original def's line, the header's line and whether the pair is kept, for a body whose
/// line 5 is the def of `name`, line 6 `middle` and line 7 `if name = next; test {`.
fn hidden(name: &str, first: &str, middle: &str, next: &str, test: &str, keep: bool) {
    let body = format!(
        "func f() bool {{\n\t{name} := {first}\n\t{middle}\n\tif {name} = {next}; {test} {{\n\t\treturn true\n\t}}\n\treturn false\n}}\nfunc v(i int) int {{ return i }}\n"
    );
    check(middle, &body, &[(name, 5, 7, keep)]);
}

#[test]
fn b3_an_address_behind_a_comment_keeps() {
    for take in [
        "p := &(/*c*/ x)",
        "p := &/*c*/x",
        "p := &(/*a*/ (/*b*/ x))",
        "p := &(/*c*/ x).f",
        "p := &(/*c*/ x)[0]",
        "p := &(/*c*/ x).a[1].f",
        "p := (/*c*/ x)[:]",
        "p := (/*c*/ x)[0:1]",
        "p := (/*c*/ x)[0:1:1]",
        "p := (/*c*/ x).a[:]",
        "p := x /*c*/ [:]",
    ] {
        hidden("x", "get()", take, "next(p)", "v(x) == 8", true);
    }
}

#[test]
fn b3_an_operand_that_is_no_variable_stays_eligible_and_an_unknown_one_keeps() {
    for take in [
        "p := &T{1}",
        "p := gen()[:]",
        "p := (*q)[:]",
        "p := \"abc\"[:1]",
        "p := (\"a\" + \"b\")[1:]",
        "p := q.([]int)[:]",
        "p := []byte(q)[:]",
        "p := &y",
    ] {
        hidden("x", "get()", take, "next(p)", "v(x) == 8", false);
    }
    // Not Go, but it parses: the operand has no listed shape, so every name of the owner keeps.
    hidden("x", "get()", "p := &nil", "next(p)", "v(x) == 8", true);
}

#[test]
fn b4_any_selector_rooted_at_the_name_keeps() {
    for take in [
        "g := x.ptr",
        "g := x.a.ptr",
        "g := (/*c*/ x).ptr",
        "g := x[0].ptr",
        "g := x.a().b",
        "use(x.f)",
        "x.ptr()",
        "(x.ptr)()",
    ] {
        hidden("x", "get()", take, "next()", "v(x) == 8", true);
    }
    // Another name's selector does not refuse.
    hidden("x", "get()", "g := y.ptr", "next(g)", "v(x) == 8", false);
}

#[test]
fn b4_a_name_read_as_a_package_qualifier_keeps() {
    // tree-sitter-go reads these operands as types: the root of `x.f` is then a
    // `package_identifier`, and there is no `selector_expression`.
    hidden("s", "get()", "i := 0", "s.steps[i](1)", "s != nil", true);
    hidden("s", "get()", "use()", "table[s.kind](1)", "s != nil", true);
    hidden("s", "get()", "use()", "v(new(s.f))", "s != nil", true);
    hidden("s", "get()", "g := new(s.ptr)", "(*g)()", "s != nil", true);
    let literal = "g := func() *int { return new(s.f) }";
    hidden("s", "get()", literal, "v(g())", "s != nil", true);
    // The same shapes rooted at another name say nothing about `s`.
    hidden("s", "get()", "use()", "table[t.kind](1)", "s != nil", false);
    hidden("s", "get()", "g := new(t.ptr)", "(*g)()", "s != nil", false);
}

#[test]
fn named_results_keep() {
    // Section 8: the bare `return` on the row reads 7 without running the initializer.
    kept(
        "bare-return",
        "func f(stop bool) (x int) {\n\tx = 7\n\tif stop { return } else if x = 0; x > 0 {\n\t}\n\treturn\n}\n",
        &[("x", 5, 6)],
    );
    kept(
        "named-result",
        "func f() (x int) {\n\tx = get()\n\tif x = get(); x > 0 {\n\t\treturn x\n\t}\n\treturn\n}\n",
        &[("x", 5, 6)],
    );
}

#[test]
fn def_with_storage_access_on_its_row_keeps() {
    kept(
        "def-row-storage",
        "type T struct{ f int }\nfunc mk() *T { return &T{} }\nfunc f() {\n\tp := mk(); use(p.f)\n\tif p = mk(); p != nil {\n\t\tuse(p)\n\t}\n}\n",
        &[("p", 7, 8)],
    );
}

#[test]
fn a_split_spec_keeps() {
    kept(
        "split-spec",
        "func f() {\n\tvar x,\n\t\ty = get(),\n\t\t2\n\tif x = get(); x > 0 {\n\t\tuse(x, y)\n\t}\n}\n",
        &[("x", 5, 8)],
    );
}

#[test]
fn the_trace_names_rows_defs_raw_drops_and_coalesced_candidates() {
    let body = "func f(z int, n int) {\n\tx := 0\n\tfor i := 0; i < n; i++ {\n\t\tif x = get(); x > 0 {\n\t\t\tx = 1; x = 2\n\t\t}\n\t\tuse(x)\n\t}\n\tif z = get(); z > 0 {\n\t}\n\tp := &n\n\tif n = get(); n > 0 {\n\t\tuse(p)\n\t}\n}\n";
    let parsed = ParsedFile::parse("t.go", &src(body), Language::Go).unwrap();
    let path = "t.go".to_string();
    let base = with_rule_disabled(|| Producer::file_refs(&path, &parsed));
    let (head, trace) = captured_trace(|| Producer::file_refs(&path, &parsed));
    let of = |kind: &str| -> Vec<Vec<String>> {
        let prefix = format!("{kind}\t");
        trace
            .iter()
            .filter_map(|r| r.strip_prefix(&prefix))
            .map(|r| r.split('\t').map(str::to_owned).collect())
            .collect()
    };
    // Raw records add up to the rise of the counter, once per dropped raw pair.
    let rise =
        head.rd_function_stats.dfg_pruned_dominated - base.rd_function_stats.dfg_pruned_dominated;
    assert_eq!(of("drop-raw").len(), rise);
    // (name, def line, row): the two spans of line 8 are one candidate; a formal is its own def.
    let mut candidates: Vec<(String, String, String)> = of("drop-candidate")
        .into_iter()
        .map(|r| (r[1].clone(), r[2].clone(), r[4].clone()))
        .collect();
    candidates.sort();
    let want = [("x", "5", "7"), ("x", "8", "7"), ("z", "4", "12")];
    let want = want.map(|(n, d, u)| (n.to_owned(), d.to_owned(), u.to_owned()));
    assert_eq!(candidates, want);
    // Rows without an `if` initializer have no record; a refused row names its condition.
    let rows = of("row");
    assert!(rows
        .iter()
        .all(|r| ["7", "12", "15"].contains(&r[3].as_str())));
    assert!(rows.iter().any(|r| r[2] == "n" && r[4] == "B3"));
    assert!(of("def").iter().all(|r| r.len() == 6));
}

/// Owner-accepted policy (#634), the same as for rules U, S, O and D: the cap counts survivors, so
/// an RD-unavailable owner that A2 brings under it regains its candidates, FALSE ONES INCLUDED.
/// The pair `x := 1` -> `use(x)` after the `if` is dead (the initializer overwrites `x`), the
/// capped base publishes no edge for the owner, and the head publishes that one.
#[test]
fn an_owner_brought_under_the_fallback_cap_regains_its_candidates_false_ones_included() {
    let body = format!(
        "func f() {{\n\tx := 1\n\tif x = get(); x > 0 {{\n\t\tuse(x)\n\t}}\n\tuse(x)\n{}}}\n",
        "\tget()\n".repeat(4100)
    );
    let parsed = ParsedFile::parse("t.go", &src(&body), Language::Go).unwrap();
    let path = "t.go".to_string();
    let run = |cap| Producer::file_refs_with_cap(&path, &parsed, cap);
    let (base, head) = (with_rule_disabled(|| run(None)), run(None));
    assert_eq!(head.rd_function_stats.functions_over_cap, 1);
    let cap = head.edges.len();
    assert!(cap > 0 && cap < base.edges.len());
    let capped_base = with_rule_disabled(|| run(Some(cap)));
    assert!(capped_base.edges.is_empty());
    assert_eq!(capped_base.rd_function_stats.fallback_functions_capped, 1);
    let crossed = run(Some(cap));
    assert_eq!(crossed.edges, head.edges);
    // Every regained edge is a candidate of the uncapped base; this one is false.
    assert!(crossed.edges.iter().all(|e| base.edges.contains(e)));
    assert!(has(&crossed, "x", 5, 9), "the dead pair 5->9 is regained");
    assert!(!has(&crossed, "x", 5, 6), "the pair A2 drops is not");
    assert_eq!(crossed.rd_function_stats, head.rd_function_stats);
    // One below the survivors the owner stays capped, and the drops are still counted once.
    let still = run(Some(cap - 1));
    assert!(still.edges.is_empty());
    assert_eq!(
        still.rd_function_stats.dfg_pruned_dominated,
        head.rd_function_stats.dfg_pruned_dominated
    );
}
