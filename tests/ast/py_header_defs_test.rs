//! Python binding forms with no Assignments-query node (Refs #1085, design D2a, narrowed S1):
//! `for` targets (`async for` too) and `import`/`from .. import` names get a Def at their
//! identifier; `def`/`class` names and match captures do not (controls); a bare annotation
//! `x: int` binds nothing and is no Def. A `for` target gens without killing: the header also
//! exits on exhaustion.
//! Rows marked `control` pass on the base too; `known_limit` rows pin behaviour this slice keeps.
use crate::common::*;

/// (def line, use line, label) of every labelled pair whose def is `name` (fields included).
fn labels_any(src: &str, name: &str) -> Vec<(usize, usize, &'static str)> {
    labels_with(src, name, true)
}

/// (def line, use line, label) of every labelled pair whose def is the plain name `name`.
fn labels(src: &str, name: &str) -> Vec<(usize, usize, &'static str)> {
    labels_with(src, name, false)
}

fn labels_with(src: &str, name: &str, fields: bool) -> Vec<(usize, usize, &'static str)> {
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{src}");
    labels_of(parsed, name, fields)
}

/// As `labels`, for a source the pinned grammar recovers with an ERROR (a PEP 695 default).
fn labels_recovered(src: &str, name: &str) -> Vec<(usize, usize, &'static str)> {
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    assert!(parsed.tree.root_node().has_error(), "{src}");
    labels_of(parsed, name, false)
}

fn labels_of(parsed: ParsedFile, name: &str, fields: bool) -> Vec<(usize, usize, &'static str)> {
    use prism::cpg::{FlowConfidence, FlowDoubt};
    let graph = CodePropertyGraph::build(&BTreeMap::from([("t.py".to_owned(), parsed)]));
    let mut out: Vec<_> = graph
        .dfg
        .labels()
        .filter(|(e, _)| e.from.path.base == name && (fields || !e.from.path.has_fields()))
        .map(|(e, l)| {
            let label = match l {
                FlowConfidence::Exact => "exact",
                FlowConfidence::NameOnly(FlowDoubt::Killed { .. }) => "killed",
                FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete) => "incomplete",
                FlowConfidence::NameOnly(FlowDoubt::SameLine) => "sameline",
                FlowConfidence::NameOnly(_) => "other",
            };
            (e.from.line, e.to.line, label)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn label(l: &[(usize, usize, &'static str)], d: usize, u: usize) -> Option<&'static str> {
    l.iter().find(|x| x.0 == d && x.1 == u).map(|x| x.2)
}

fn has_def_at(l: &[(usize, usize, &'static str)], d: usize) -> bool {
    l.iter().any(|x| x.0 == d)
}

// --- truth matrix rows (fixtures/matrix/cf_loops.py, st_misc.py; M1, M3, W6) ---

#[test]
fn lp01_for_target_reaches_the_body_read() {
    let src = "def lp01(xs):\n    t = 0\n    for x in xs:\n        t = t + x\n    return t\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 3, 4), Some("exact"), "{l:?}");
}

#[test]
fn lp03_for_target_reaches_the_if_test() {
    let src = "def lp03(xs):\n    r = 0\n    for x in xs:\n        if x:\n            r = 1\n            break\n    else:\n        r = 2\n    return r\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 4).is_some(), "{l:?}");
}

#[test]
fn lp06_for_target_reaches_reads_around_continue() {
    let src = "def lp06(xs):\n    r = 0\n    for x in xs:\n        if x:\n            continue\n        r = x\n    return r\n";
    let l = labels(src, "x");
    assert!(
        label(&l, 3, 4).is_some() && label(&l, 3, 6).is_some(),
        "{l:?}"
    );
}

#[test]
fn lp07_for_target_reaches_a_later_body_read() {
    let src = "def lp07(xs):\n    last = None\n    for x in xs:\n        y = last\n        last = x\n    return last\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 5).is_some(), "{l:?}");
}

#[test]
fn lp13_tuple_target_reaches_body_and_after_loop() {
    let src = "def lp13(xs):\n    for i, x in enumerate(xs):\n        y = i\n    return i\n";
    let l = labels(src, "i");
    assert!(
        label(&l, 2, 3).is_some() && label(&l, 2, 4).is_some(),
        "{l:?}"
    );
}

#[test]
fn mi11_bare_annotation_is_no_def() {
    let src = "def mi11(a):\n    x = a\n    x: int = 2\n    x: int\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 4, 5).is_none(), "`x: int` binds nothing: {l:?}");
    assert_eq!(label(&l, 3, 5), Some("exact"), "{l:?}");
}

#[test]
fn control_mi14_nested_def_name_is_no_def() {
    // Narrowed S1: a nested `def` name gets no def, as on the base, so the old def keeps its pair.
    // Known limit: that `exact` is wrong here. `py_unrecorded` leaves `def` and `class` names out
    // (#1118): of the 39 such pairs a bytecode oracle graded on seven corpora, 0 were wrong.
    let src = "def mi14(a):\n    x = a\n    def x():\n        return 1\n    return x\n";
    let l = labels(src, "x");
    assert!(!has_def_at(&l, 3), "{l:?}");
    assert_eq!(label(&l, 2, 5), Some("exact"), "{l:?}");
}

#[test]
fn control_import_in_a_try_or_if_arm_does_not_kill_the_old_def() {
    // The import line maps onto the `try`/`if` header's node; a kill there would precede the
    // other arm and make a feasible flow `killed`.
    let src = "def f(a, c):\n    x = a\n    try:\n        import os as x\n    except ImportError:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert_ne!(label(&l, 2, 7), Some("killed"), "{l:?}");
    let src = "def f(a, c):\n    x = a\n    if c:\n        import os as x\n    return x\n";
    let l = labels(src, "x");
    assert_ne!(label(&l, 2, 5), Some("killed"), "{l:?}");
}

#[test]
fn control_mi15_nested_class_name_is_no_def() {
    // Narrowed S1: a nested `class` name gets no def, as on the base. The same known limit as a
    // nested `def` name (0 of 39 observed wrong, #1118).
    let src = "def mi15(a):\n    x = a\n    class x:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert!(!has_def_at(&l, 3), "{l:?}");
    assert_eq!(label(&l, 2, 5), Some("exact"), "{l:?}");
}

#[test]
fn mi22_import_as_name_is_a_def() {
    let src = "def mi22(a):\n    x = a\n    try:\n        import os as x\n    except ImportError:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 4, 7).is_some(), "{l:?}");
}

#[test]
fn import_forms_bind_their_names() {
    let src = "def f():\n    import os.path, sys as s\n    from m import a as b, c\n    from . import e\n    return os, s, b, c, e\n";
    for (name, line) in [("os", 2), ("s", 2), ("b", 3), ("c", 3), ("e", 4)] {
        let l = labels(src, name);
        assert!(label(&l, line, 5).is_some(), "{name}: {l:?}");
    }
    for name in ["path", "sys", "a", "m"] {
        assert!(labels(src, name).is_empty(), "{name} is not bound");
    }
}

#[test]
fn control_ma02_match_capture_is_no_def() {
    // Narrowed S1: match captures get no def, as on the base; the old def reaches every read.
    let src = "def ma02(v):\n    x = 0\n    match v:\n        case [x, y]:\n            z = x\n        case _:\n            z = x\n    return x\n";
    let l = labels(src, "x");
    assert!(!has_def_at(&l, 4), "{l:?}");
    assert!(label(&l, 2, 7).is_some_and(|x| x != "killed"), "{l:?}");
}

#[test]
fn control_ma04_class_pattern_and_case_as_captures_are_no_def() {
    let src = "def ma04(v):\n    match v:\n        case int(n) if n > 5:\n            r = n\n        case [1, *rest] as whole:\n            r = (rest, whole)\n        case {\"k\": w, **more}:\n            r = (w, more)\n    return r\n";
    for name in ["n", "rest", "whole", "w", "more", "int"] {
        assert!(labels(src, name).is_empty(), "{name}");
    }
}

// --- fixtures/for-rebind (W2) ---

#[test]
fn fr01_for_target_reaches_body_and_after_loop() {
    let src = "def fr01(a, xs):\n    x = a\n    for x in xs:\n        y = x\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 3, 4), Some("exact"), "{l:?}");
    assert_eq!(label(&l, 3, 5), Some("exact"), "{l:?}");
}

#[test]
fn fr01_outer_def_does_not_reach_the_loop_body() {
    // Rule D's loop-body window: the header assigns `x` before every run of the body.
    let src = "def fr01(a, xs):\n    x = a\n    for x in xs:\n        y = x\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
    assert_eq!(label(&l, 2, 5), Some("exact"), "after the loop: {l:?}");
}

#[test]
fn fr02_for_target_reaches_the_body_rewrite() {
    let src = "def fr02(a, xs):\n    x = a\n    for x in xs:\n        x = x + 1\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 4).is_some(), "{l:?}");
}

// --- gen without kill (the header exits on exhaustion) ---

#[test]
fn control_lp02_old_def_survives_a_zero_iteration_loop() {
    let src = "def lp02(xs):\n    x = None\n    for x in xs:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), Some("exact"), "{l:?}");
}

#[test]
fn lp02_for_target_reaches_the_read_after_the_loop() {
    let src = "def lp02(xs):\n    x = None\n    for x in xs:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 5).is_some(), "{l:?}");
}

// --- target shapes ---

#[test]
fn tuple_starred_and_nested_targets_each_get_a_def() {
    let src = "def f(v):\n    for a, (b, *c), [d] in v:\n        g(a, b, c, d)\n";
    for name in ["a", "b", "c", "d"] {
        let l = labels(src, name);
        assert_eq!(label(&l, 2, 3), Some("exact"), "{name}: {l:?}");
    }
}

#[test]
fn control_attribute_and_subscript_targets_are_no_name_def() {
    let src = "def f(o, v):\n    for o.x, o[0] in v:\n        g(o)\n";
    let l = labels(src, "o");
    assert!(!has_def_at(&l, 2), "a store is no def of `o`: {l:?}");
}

#[test]
fn async_for_target_is_a_def() {
    let src = "async def f(xs):\n    async for x in xs:\n        g(x)\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 3), Some("exact"), "{l:?}");
    assert!(label(&l, 2, 4).is_some(), "{l:?}");
}

#[test]
fn for_target_does_not_kill_an_earlier_def_read_after_the_loop() {
    let src = "def f(a, xs):\n    x = a\n    for x in xs:\n        g(x)\n    return x\n";
    let l = labels(src, "x");
    assert_ne!(label(&l, 2, 5), Some("killed"), "{l:?}");
    assert!(label(&l, 3, 5).is_some(), "{l:?}");
}

// --- headers split over lines ---

#[test]
fn multi_line_header_target_reaches_the_body() {
    let src = "def f(a, b):\n    for x in wrap(\n        a,\n        b\n    ):\n        g(x)\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 6), Some("exact"), "{l:?}");
}

#[test]
fn split_tuple_target_defs_sit_on_their_own_lines() {
    let src = "def f(xs):\n    for (a,\n         b) in xs:\n        g(a, b)\n";
    assert_eq!(label(&labels(src, "a"), 2, 4), Some("exact"));
    assert_eq!(label(&labels(src, "b"), 3, 4), Some("exact"));
}

#[test]
fn for_target_mints_no_alias_twin_of_an_earlier_alias_target() {
    // `x = y` makes `x` an alias of `y` flow-insensitively; rebinding `x` as a loop target does
    // not write `y`, so no twin def of `y` sits on the header.
    for target in ["y", "y.f"] {
        let src = format!(
            "def f(y, xs):\n    x = {target}\n    for x in xs:\n        g(x)\n    return {target}\n"
        );
        let l = labels_any(&src, "y");
        assert!(!has_def_at(&l, 3), "{target}: {l:?}");
        assert!(label(&labels(&src, "x"), 3, 4).is_some());
    }
}

// --- loop-body window (rule D extended, cause (a)) ---

#[test]
fn a01_later_sibling_loop_def_does_not_reach_an_earlier_loop_body() {
    let src = "def f(xs, ys):\n    for a in xs:\n        use(a)\n    for a in ys:\n        g(a)\n";
    let l = labels(src, "a");
    assert_eq!(label(&l, 4, 3), None, "{l:?}");
    assert_eq!(label(&l, 2, 5), None, "{l:?}");
    assert_eq!(label(&l, 2, 3), Some("exact"), "{l:?}");
    assert_eq!(label(&l, 4, 5), Some("exact"), "{l:?}");
}

#[test]
fn a02_async_for_body_is_reached_only_from_its_header() {
    let src =
        "async def f(a, xs):\n    x = a\n    async for x in xs:\n        g(x)\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
    assert_eq!(label(&l, 3, 4), Some("exact"), "{l:?}");
}

#[test]
fn a03_decorated_owner_gets_the_loop_body_window() {
    let src =
        "@d\ndef f(xs, ys):\n    for a in xs:\n        use(a)\n    for a in ys:\n        g(a)\n";
    let l = labels(src, "a");
    assert_eq!(label(&l, 5, 4), None, "{l:?}");
    assert_eq!(label(&l, 3, 6), None, "{l:?}");
}

#[test]
fn a04_tuple_and_starred_targets_bind_for_the_window() {
    let src = "def f(a, xs):\n    k = a\n    v = a\n    for k, *v in xs:\n        g(k, v)\n";
    assert_eq!(label(&labels(src, "k"), 2, 5), None);
    assert_eq!(label(&labels(src, "v"), 3, 5), None);
}

#[test]
fn control_a05_a_body_def_inside_a_nested_loop_reaches_back() {
    // The inner `while` carries `x = 2` back to the read without passing the header.
    let src =
        "def f(xs, c):\n    for x in xs:\n        while c:\n            g(x)\n            x = 2\n";
    let l = labels(src, "x");
    assert!(label(&l, 5, 4).is_some(), "{l:?}");
    assert_eq!(label(&l, 2, 4), Some("exact"), "{l:?}");
}

#[test]
fn control_a06_the_else_clause_is_not_the_body() {
    let src = "def f(a, xs):\n    x = a\n    for x in xs:\n        pass\n    else:\n        g(x)\n";
    let l = labels(src, "x");
    assert!(label(&l, 2, 6).is_some(), "{l:?}");
    assert!(label(&l, 3, 6).is_some(), "{l:?}");
}

#[test]
fn control_a07_attribute_target_rebinds_no_name() {
    let src = "def f(o, xs):\n    o = g()\n    for o.k in xs:\n        h(o)\n";
    assert!(label(&labels(src, "o"), 2, 4).is_some());
}

#[test]
fn control_a08_a_name_the_target_does_not_bind_keeps_its_outer_def() {
    let src = "def f(a, xs):\n    y = a\n    for x in xs:\n        g(y)\n";
    assert_eq!(label(&labels(src, "y"), 2, 4), Some("exact"));
}

// --- inner rebinding (cause (c)) ---

#[test]
fn c01_inner_for_rebinding_stops_the_outer_defs() {
    let src =
        "def f(a, xs, ys):\n    x = a\n    for x in xs:\n        for x in ys:\n            g(x)\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), None, "{l:?}");
    assert_eq!(label(&l, 3, 5), None, "{l:?}");
    assert_eq!(label(&l, 4, 5), Some("exact"), "{l:?}");
}

#[test]
fn c02_comprehension_binding_the_name_is_not_reached_by_an_outer_def() {
    let src = "def f(a, xs):\n    x = a\n    return [x\n            for x in xs]\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 3), None, "{l:?}");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
}

#[test]
fn control_c03_comprehension_first_iterable_reads_the_outer_def() {
    let src = "def f(a):\n    x = a\n    return [y\n            for y in x]\n";
    assert!(label(&labels(src, "x"), 2, 4).is_some());
}

#[test]
fn control_c04_comprehension_not_binding_the_name_keeps_the_outer_def() {
    let src = "def f(a, ys):\n    x = a\n    return [x + y for y in ys]\n";
    assert!(label(&labels(src, "x"), 2, 3).is_some());
}

// --- comprehension scope reaches every emitting owner (blind read A015, A048) ---

#[test]
fn c05_nested_callable_def_never_feeds_an_outer_comprehension_variable() {
    // A015: the enclosing owner emits the nested callable's def; the comprehension binds `v`.
    let src = "def f(keys):\n    def g(xs):\n        for v in xs:\n            h(v)\n    return [v\n            for v, _ in keys]\n";
    let l = labels(src, "v");
    assert_eq!(label(&l, 3, 5), None, "{l:?}");
    assert_eq!(label(&l, 3, 4), Some("exact"), "{l:?}");
}

#[test]
fn c06_later_for_target_never_feeds_a_comprehension_variable_in_a_nested_owner() {
    // A048: the loop's later `for k` reaches the earlier comprehension's `k` only by name.
    let src = "def outer():\n    def inner(hs):\n        while hs:\n            hs = [k\n                  for k in hs if k]\n            for k in hs:\n                g(k)\n    return inner\n";
    let l = labels(src, "k");
    assert_eq!(label(&l, 6, 4), None, "{l:?}");
    assert_eq!(label(&l, 6, 5), None, "{l:?}");
    assert!(label(&l, 6, 7).is_some(), "{l:?}");
}

#[test]
fn c07_comprehension_scope_keeps_main_in_a_file_with_a_hidden_reader() {
    // Review 1 finding 1: a hidden reader can read the outer name on the line, so in a file with
    // the U/D hazard the comprehension scope removes nothing (main's edges stand).
    let src =
        "def f(a, xs):\n    x = a\n    r = [x\n         for x in xs]\n    return eval(\"r\")\n";
    assert!(label(&labels(src, "x"), 2, 3).is_some());
}

#[test]
fn control_c08_later_clause_iterable_and_inner_comprehension_read_the_clause_variable() {
    // Only the FIRST clause's iterable is in the enclosing scope; a later clause's iterable and
    // a nested comprehension's element read the outer clause's variable.
    let src = "def f(a, xs):\n    x = a\n    def g():\n        return [y for x in xs\n                for y in x]\n    def h():\n        return [[x\n                 for z in x] for x in xs]\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), None, "{l:?}");
    assert_eq!(label(&l, 2, 7), None, "{l:?}");
    assert!(label(&l, 2, 9).is_some(), "{l:?}");
}

#[test]
fn control_c09_first_iterable_of_a_comprehension_in_a_nested_callable_keeps_the_def() {
    let src = "def f(a):\n    def g(xs):\n        for x in xs:\n            pass\n        return [x for x in\n                x]\n    return g\n";
    assert!(label(&labels(src, "x"), 3, 6).is_some());
}

// --- use-collector role check (cause (b)) ---

#[test]
fn b01_attribute_name_is_no_read() {
    let src = "def f(o):\n    name = 1\n    return o.name\n";
    assert_eq!(label(&labels(src, "name"), 2, 3), None);
}

#[test]
fn b02_keyword_argument_name_is_no_read() {
    let src = "def f(g):\n    name = 1\n    return g(name=2)\n";
    assert_eq!(label(&labels(src, "name"), 2, 3), None);
}

#[test]
fn b03_nested_def_and_class_names_are_no_read() {
    for kw in ["def name():", "class name:"] {
        let src = format!("def f():\n    name = 1\n    {kw}\n        pass\n    return name\n");
        let l = labels(&src, "name");
        assert_eq!(label(&l, 2, 3), None, "{kw}: {l:?}");
        assert!(label(&l, 2, 5).is_some(), "{kw}: {l:?}");
    }
}

#[test]
fn b04_for_target_is_no_read() {
    let src = "def f(xs, ys):\n    a = 1\n    for a in xs:\n        pass\n";
    assert_eq!(label(&labels(src, "a"), 2, 3), None);
}

#[test]
fn b05_with_as_target_and_bare_annotation_are_no_read() {
    let src = "def f(g):\n    m = 1\n    m: int\n    with g() as m:\n        h(m)\n";
    let l = labels(src, "m");
    assert_eq!(label(&l, 2, 3), None, "{l:?}");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
    assert_eq!(label(&l, 4, 3), None, "{l:?}");
}

#[test]
fn control_b06_the_same_names_in_read_positions_are_reads() {
    let src = "def f(g, o, xs):\n    name = 1\n    g(name=name)\n    name.attr\n    o[name]\n    for name in name:\n        pass\n";
    let l = labels(src, "name");
    for line in [3, 4, 5, 6] {
        assert!(label(&l, 2, line).is_some(), "{line}: {l:?}");
    }
}

// --- positive read certificate (fold A): only listed positions read the name ---

/// Whether some labelled pair of `name` ends on `line`.
fn read_at(l: &[(usize, usize, &'static str)], line: usize) -> bool {
    l.iter().any(|x| x.1 == line)
}

#[test]
fn g01_import_alias_name_is_no_read() {
    // Gate row R038 (`from superset.utils import json as utils_json` twice in one function).
    let src = "def f(s, c):\n    utils_json = None\n    from m import json as utils_json\n    a = utils_json.loads(s)\n    if c:\n        from m import json as utils_json\n        return utils_json.loads(a)\n";
    let l = labels(src, "utils_json");
    assert_eq!(label(&l, 2, 3), None, "{l:?}");
    assert_eq!(label(&l, 6, 3), None, "{l:?}");
    assert!(label(&l, 3, 4).is_some(), "{l:?}");
}

#[test]
fn g02_import_module_path_component_is_no_read() {
    // Gate row R101 (`from superset.models.sql_lab import Query` after `from superset import sql_lab`).
    let src = "def f():\n    from superset import sql_lab\n    from superset.models.sql_lab import Query\n    return sql_lab, Query\n";
    let l = labels(src, "sql_lab");
    assert_eq!(label(&l, 2, 3), None, "{l:?}");
    assert!(label(&l, 2, 4).is_some(), "{l:?}");
}

#[test]
fn g03_parameter_list_formal_is_no_read() {
    // Gate row R105 (`def has_changed(self, initial, data)`, then `for field, initial, data in ..`).
    let src = "def has_changed(self, initial, data):\n    for field, initial, data in zip(self.fields, initial, data):\n        g(data)\n";
    for name in ["initial", "data"] {
        let l = labels(src, name);
        assert_eq!(label(&l, 2, 1), None, "{name}: {l:?}");
    }
}

#[test]
fn r01_imported_names_are_no_read() {
    let src =
        "def f():\n    a = 1\n    from m import a\n    b = 2\n    import b.c\n    return a, b\n";
    assert_eq!(label(&labels(src, "a"), 2, 3), None);
    assert_eq!(label(&labels(src, "b"), 4, 5), None);
}

#[test]
fn r02_typed_default_and_star_formals_are_no_read() {
    let src = "def f(b: int, c=1, *args, d: int = 2, **kw):\n    for b, c, args, d, kw in g():\n        h(b, c, args, d, kw)\n";
    for name in ["b", "c", "args", "d", "kw"] {
        let l = labels(src, name);
        assert_eq!(label(&l, 2, 1), None, "{name}: {l:?}");
    }
}

#[test]
fn r03_lambda_formals_are_no_read() {
    let src = "def f(xs):\n    la = 1\n    lb = 2\n    return map(lambda la, lb=3:\n               la + lb, xs)\n";
    assert_eq!(label(&labels(src, "la"), 2, 4), None);
    assert_eq!(label(&labels(src, "lb"), 3, 4), None);
}

#[test]
fn r04_walrus_name_is_no_read() {
    let src = "def f(g):\n    n = 1\n    if (n := g()):\n        return n\n";
    assert_eq!(label(&labels(src, "n"), 2, 3), None);
}

#[test]
fn r05_global_name_is_no_read() {
    let src = "def f(xs):\n    for x in xs:\n        global gg\n        gg = x\n";
    assert_eq!(label(&labels(src, "gg"), 4, 3), None);
}

#[test]
fn r06_del_target_is_no_read() {
    let src = "def f(a):\n    d = a\n    del d\n";
    assert_eq!(label(&labels(src, "d"), 2, 3), None);
}

#[test]
fn r07_comprehension_target_is_no_read() {
    // A later read of `q` keeps rule U off for line 2; the clause target itself is no read.
    let src = "def f(xs):\n    q = 1\n    r = [1\n         for q in xs]\n    return r, q\n";
    let l = labels(src, "q");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
    assert!(label(&l, 2, 5).is_some(), "{l:?}");
}

#[test]
fn r08_match_captures_and_keyword_names_are_no_read() {
    let src = "def f(v):\n    cap = 1\n    kw = 2\n    rest = 3\n    whole = 4\n    match v:\n        case P(kw=cap):\n            pass\n        case [*rest] as whole:\n            pass\n";
    assert_eq!(label(&labels(src, "cap"), 2, 7), None);
    assert_eq!(label(&labels(src, "kw"), 3, 7), None);
    assert_eq!(label(&labels(src, "rest"), 4, 9), None);
    assert_eq!(label(&labels(src, "whole"), 5, 9), None);
}

#[test]
fn control_r09_assignment_targets_stay_rule_u() {
    // An assignment target with a value stays in the reference search: rule U drops the pair
    // where it proves the line write-only and keeps it where a hidden reader may read the name
    // there (`x = eval("x + 1")`). A decorated owner has no rule U, so the pair stays.
    let src = "@d\ndef f(a):\n    x = a\n    x = 2\n    y = a\n    y: int = 3\n    return x, y\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 4).is_some(), "{l:?}");
    assert!(label(&l, 4, 7).is_some(), "{l:?}");
    assert!(label(&labels(src, "y"), 5, 6).is_some());
    let src = "def f(a):\n    x = a\n    x = 2\n    return x\n";
    assert_eq!(label(&labels(src, "x"), 2, 3), None, "rule U");
}

#[test]
fn r10_type_parameter_is_no_read() {
    let src = "def f():\n    T = 1\n    def g[T](h):\n        pass\n";
    assert_eq!(label(&labels(src, "T"), 2, 3), None);
}

#[test]
fn control_r11_read_positions_stay_reads() {
    // Decorator, annotation and default (evaluated where the `def` runs), `del` through an
    // attribute or subscript, an augmented target, an f-string, a `with` and `except` value, and
    // the value and class patterns of `match` all read the name.
    let src = "def f(v):\n    name = g()\n    @name\n    def h(p: name = name):\n        pass\n    del name.attr\n    del name[0]\n    name += 1\n    s = f\"{name}\"\n    with name:\n        pass\n    try:\n        pass\n    except name as err:\n        pass\n    match v:\n        case name.RED:\n            pass\n        case name():\n            pass\n    return h\n";
    let l = labels(src, "name");
    for line in [3, 4, 6, 7, 8, 9, 10, 14, 17, 19] {
        assert!(read_at(&l, line), "{line}: {l:?}");
    }
}

// --- iteration-entry bind point (fold B): the target's kill applies on entry to the body ---

#[test]
fn e01_next_loop_target_kills_an_earlier_loop_def_in_its_body() {
    // Gate row R106 (django `dispatcher.py`: `__self__` switches rule D off for the file).
    let src = "def f(self, rs):\n    for (k, receiver, ref) in self.receivers:\n        rs.append(receiver)\n    for receiver, ref in rs:\n        if isinstance(receiver, int):\n            receiver = receiver()\n        out(receiver)\n    return receiver\nz = y.__self__\n";
    let l = labels(src, "receiver");
    for (d, u) in [(2, 5), (2, 7), (6, 5)] {
        assert_eq!(label(&l, d, u), Some("killed"), "{d}->{u}: {l:?}");
    }
    for (d, u) in [(6, 7), (6, 8)] {
        assert_eq!(label(&l, d, u), Some("exact"), "{d}->{u}: {l:?}");
    }
    // The file has the hidden-reader hazard, so the header defs never take `exact`
    // (PR #1111 Sonnet review 2 F1).
    for (d, u) in [(4, 5), (4, 7), (2, 8), (4, 8)] {
        assert_eq!(label(&l, d, u), Some("incomplete"), "{d}->{u}: {l:?}");
    }
}

#[test]
fn e02_the_else_clause_and_an_inner_loop_keep_their_routes() {
    let src = "def f(a, xs, c):\n    x = a\n    for x in xs:\n        while c:\n            g(x)\n            x = 2\n    else:\n        h(x)\n    return eval(\"x\")\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), Some("killed"), "{l:?}");
    assert_eq!(label(&l, 6, 5), Some("exact"), "{l:?}");
    for d in [2, 6] {
        assert_eq!(label(&l, d, 8), Some("exact"), "{d}->8: {l:?}");
    }
    // `eval` gives the file the hidden-reader hazard: the header def never takes `exact`
    // (PR #1111 Sonnet review 2 F1).
    for u in [5, 8] {
        assert_eq!(label(&l, 3, u), Some("incomplete"), "3->{u}: {l:?}");
    }
}

#[test]
fn known_limit_e03_a_one_line_loop_has_no_bind_point() {
    // The body shares the header's node: no edge enters it, so the target still gens only.
    let src = "def f(a, xs):\n    x = a\n    for x in xs: g(x)\n    return eval(\"x\")\n";
    assert_eq!(label(&labels(src, "x"), 2, 3), Some("exact"));
}

// --- review 1 fold (PR #1111) ---

/// The pair's label is anything but `exact` (an absent pair passes too).
fn not_exact(l: &[(usize, usize, &'static str)], d: usize, u: usize) -> bool {
    label(l, d, u) != Some("exact")
}

#[test]
fn h01_hidden_reader_keeps_the_comprehension_line_edge() {
    // Finding 1: `eval("x")` reads the OUTER `x` on the comprehension's line.
    for reader in [
        "eval(\"x\")",
        "locals()[\"x\"]",
        "vars()[\"x\"]",
        "exec(\"g(x)\")",
    ] {
        let src = format!("def f(a, ys):\n    x = a\n    return [x for x in ys], {reader}\n");
        let l = labels(&src, "x");
        assert!(label(&l, 2, 3).is_some(), "{reader}: {l:?}");
    }
}

#[test]
fn h02_hidden_reader_keeps_the_target_anchor_of_a_header() {
    // Finding 1: the certificate would remove the only anchor of a true hidden read.
    for header in ["for x in eval(\"x\"):", "with eval(\"x\") as x:"] {
        let src = format!("def f(a):\n    x = a\n    {header}\n        pass\n");
        let l = labels(&src, "x");
        assert!(label(&l, 2, 3).is_some(), "{header}: {l:?}");
    }
}

#[test]
fn h03_hidden_reader_keeps_main_names_as_reads() {
    // The certificate is off file-wide: a keyword name and an attribute suffix stay reads, as on
    // main.
    let src = "def f(g, o):\n    name = 1\n    g(name=2)\n    o.name\n    return eval(\"1\")\n";
    let l = labels(src, "name");
    assert!(label(&l, 2, 3).is_some(), "{l:?}");
    assert!(label(&l, 2, 4).is_some(), "{l:?}");
}

#[test]
fn h05_a_header_def_in_a_hidden_reader_file_is_never_exact() {
    // PR #1111 Sonnet review 2 F1: the certificate is off file-wide, so a non-read spelling of
    // the target's name on a later line is an occurrence; the new def must not give it `exact`.
    for line in [
        "r = [x for x in ys]",
        "r = sink([x for x in ys], x=0)",
        "r = sink(o.x)",
        "r = lambda x: 0",
    ] {
        let src = format!(
            "def f(xs, ys, o):\n    for x in xs:\n        {line}\n    return r\n\ndef other():\n    return eval('1')\n"
        );
        let l = labels(&src, "x");
        assert!(not_exact(&l, 2, 3), "{line}: {l:?}");
    }
}

#[test]
fn control_h06_a_header_def_without_the_hazard_stays_exact() {
    let src = "def f(xs):\n    for x in xs:\n        g(x)\n    return x\n\ndef other():\n    return h('1')\n";
    assert_eq!(label(&labels(src, "x"), 2, 3), Some("exact"));
}

#[test]
fn control_h04_without_a_hidden_reader_the_comprehension_scope_applies() {
    let src = "def f(a, ys):\n    x = a\n    return [x for x in ys], g(\"x\")\n";
    assert_eq!(label(&labels(src, "x"), 2, 3), None);
}

#[test]
fn d01_non_read_names_do_not_keep_a_comprehension_line_for_rule_d() {
    // Finding 2: a keyword name, an attribute suffix, a lambda formal and an assignment target
    // read nothing; the line's only reads are the comprehension's own variable.
    for line in [
        "sink([x for x in ys], x=0)",
        "sink([x for x in ys], obj.x)",
        "sink([x for x in ys], lambda x: 0)",
        "x = [x for x in ys]",
    ] {
        let src = format!("def f(xs, ys, obj):\n    for x in xs:\n        {line}\n");
        let l = labels(&src, "x");
        assert_eq!(label(&l, 2, 3), None, "{line}: {l:?}");
    }
}

#[test]
fn d02_non_read_names_do_not_keep_a_comprehension_line_in_another_owner() {
    // Finding 2 with rule D off for the pair: the def sits in a nested callable.
    let src = "def f(keys):\n    def g(xs):\n        for v in xs:\n            h(v)\n    return [v for v, _ in keys], k(v=1)\n";
    let l = labels(src, "v");
    assert_eq!(label(&l, 3, 5), None, "{l:?}");
}

#[test]
fn control_d03_a_genuine_outer_read_keeps_the_comprehension_line() {
    for line in [
        "sink([x for x in ys], x)",
        "sink([y for y in x], x=0)",
        "x = [y for y in x]",
    ] {
        let src = format!("def f(xs, ys, obj):\n    for x in xs:\n        {line}\n");
        let l = labels(&src, "x");
        assert!(label(&l, 2, 3).is_some(), "{line}: {l:?}");
    }
}

#[test]
fn control_d04_a_line_of_assignment_targets_only_keeps_its_judgement() {
    // A chained inner target is no plain write, so rule U keeps the line; with no read left,
    // rule D judges the targets themselves, as before the fold.
    let src = "def f(a, xs):\n    x = a\n    for x in xs:\n        y = x = 1\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 4), None, "{l:?}");
    assert!(label(&l, 3, 4).is_some(), "{l:?}");
}

#[test]
fn t01_type_parameter_bounds_and_constraints_are_reads() {
    // Finding 3: a PEP 695 bound or constraint is evaluated in the enclosing scope.
    let src = "def outer(Bound, A, B):\n    def inner[T: Bound]():\n        pass\n    class C[U: (A, B)]:\n        pass\n    type X[V: Bound] = int\n    return inner, C, X\n";
    assert!(label(&labels(src, "Bound"), 1, 2).is_some());
    assert!(label(&labels(src, "A"), 1, 4).is_some());
    assert!(label(&labels(src, "B"), 1, 4).is_some());
    assert!(label(&labels(src, "Bound"), 1, 6).is_some());
}

#[test]
fn t03_a_continued_type_parameter_default_is_a_read() {
    // PR #1111 review 2 finding 1: `\` + newline between `=` and the default puts a
    // `line_continuation` before the default's type; the default is still evaluated in the
    // enclosing scope (functions, classes, ParamSpecs, TypeVarTuples).
    for header in [
        "def inner[T = \\\n        Default](): pass",
        "class inner[T = \\\n        Default]: pass",
        "def inner[**P = \\\n        Default](): pass",
        "class inner[*Ts = \\\n        Default]: pass",
    ] {
        let src = format!("def outer(Default):\n    {header}\n    return inner\n");
        let l = labels_recovered(&src, "Default");
        assert!(label(&l, 1, 3).is_some(), "{header}: {l:?}");
    }
}

#[test]
fn control_t02_a_type_parameter_name_stays_no_read() {
    let src = "def f(T, U):\n    def g[T: int, *U]():\n        pass\n    return g\n";
    assert_eq!(label(&labels(src, "T"), 1, 2), None);
    assert_eq!(label(&labels(src, "U"), 1, 2), None);
}

#[test]
fn p01_an_import_on_a_compound_header_node_is_never_exact() {
    // Finding 4: the import's def sits on the `if` node, whose false edge skips it.
    for body in [
        "    if c:\n        import math as x\n        return\n",
        "    if c: import math as x; return\n",
        "    try:\n        import math as x\n        return\n    except ImportError:\n        pass\n",
    ] {
        let src = format!("def f(c, x):\n{body}    return x\n");
        let l = labels(&src, "x");
        let def = l.iter().find(|p| p.0 >= 2).map(|p| p.0);
        let last = src.lines().count();
        assert!(def.is_some(), "{body}: {l:?}");
        assert!(not_exact(&l, def.unwrap(), last), "{body}: {l:?}");
    }
}

#[test]
fn p02_a_loop_target_without_a_bind_point_is_never_exact() {
    // Finding 4: no CFG node starts the body, so the target gens on the header, whose
    // zero-iteration exit skips the binding.
    for body in [
        "        import math\n        return\n",
        "        pass\n        return\n",
    ] {
        let src = format!("def f(xs, x):\n    for x in xs:\n{body}    return x\n");
        let l = labels(&src, "x");
        let last = src.lines().count();
        assert!(not_exact(&l, 2, last), "{body}: {l:?}");
    }
    let src = "def f(xs, x):\n    for x in xs: return\n    return x\n";
    assert!(not_exact(&labels(src, "x"), 2, 3));
}

#[test]
fn control_p03_a_bind_point_target_stays_exact() {
    let src = "def f(xs):\n    for x in xs:\n        g(x)\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 3), Some("exact"), "{l:?}");
    assert_eq!(label(&l, 2, 4), Some("exact"), "{l:?}");
}

#[test]
fn n01_a_non_ascii_identifier_withholds_exact_from_header_defs() {
    // Finding 5: Python NFKC-normalizes identifiers (U+212A KELVIN SIGN is `K`), so the
    // comprehension binds the name its element reads.
    let src = "def f(xs, ys):\n    for \u{212A} in xs:\n        return [\u{212A} for K in ys]\n";
    let l = labels(src, "\u{212A}");
    assert!(not_exact(&l, 2, 3), "{l:?}");
}

#[test]
fn known_limit_f1_an_assigning_loop_else_leaves_the_target_exact() {
    // Sonnet review F1: the CFG draws body end -> after loop past the `else`, a base defect.
    let src =
        "def f(xs):\n    for x in xs:\n        g(x)\n    else:\n        x = 5\n    return x\n";
    assert_eq!(label(&labels(src, "x"), 2, 6), Some("exact"));
}

#[test]
fn known_limit_f2_a_with_as_rebinding_in_the_body() {
    // Sonnet review F2: a `with` header and its body are one RD node, so the with-def does not
    // reach its own body read through IN and the target def is not killed there.
    let src = "def c(xs):\n    for x in xs:\n        y = 1\n        with ctx() as x:\n            use(x)\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), Some("exact"), "{l:?}");
    assert_eq!(label(&l, 4, 5), Some("killed"), "{l:?}");
}

#[test]
fn known_limit_f3_a_match_capture_or_import_rebinding_does_not_kill_the_target() {
    // Sonnet review F3: match captures get no def and import defs gen without killing. The capture's
    // pairs are withheld from `exact` by name (`py_unrecorded`, #1118), those of the import are not.
    let src = "def f(xs, z):\n    for x in xs:\n        match z:\n            case x:\n                use(x)\n        use(x)\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 5), Some("incomplete"), "{l:?}");
    assert_eq!(label(&l, 2, 6), Some("incomplete"), "{l:?}");
    let src =
        "def f(xs):\n    for x in xs:\n        y = 1\n        import m as x\n        use(x)\n";
    assert_eq!(label(&labels(src, "x"), 2, 5), Some("exact"));
}

// --- known limits: type-parameter defaults the pinned grammar parses only by error recovery ---
// A backslash line continuation inside a PEP 695/696 `[..]` list makes tree-sitter-python recover
// with an ERROR, so the default is read by spelling and not by the annotation scope CPython uses.
// Measured on the seven Python corpora (flask, click, httpx, saleor, superset, django, mypy;
// 12,107 files): 10 type-parameter lists, 0 defaults, 0 continued defaults
// (`~/prism-evidence/issues-pass-2026-12-18/py-defs/S1-recovery-incidence.txt`). The rows pin
// today's output and turn red when the recovery is handled.

#[test]
fn known_limit_recovered_type_param_default_binds_to_the_outer_name() {
    // CPython resolves the default to the inner type parameter, so the outer formal has no flow
    // to the default's line; the recovered default is read by spelling and draws one.
    for (header, name) in [
        ("def inner[T, U = \\\n        T](): pass", "T"),
        ("class inner[T, U = \\\n        T]: pass", "T"),
        ("type inner[T, U = \\\n        T] = int", "T"),
        ("def inner[T, U = \\\n        list[T]](): pass", "T"),
        ("def inner[T, **P = \\\n        [T]](): pass", "T"),
        ("def inner[**P, **Q = \\\n        P](): pass", "P"),
        // a forward reference to a later parameter of the same list
        ("def inner[U = \\\n        V, V](): pass", "V"),
    ] {
        let src = format!("def outer(T, U, V, P, D):\n    {header}\n    return 0\n");
        let l = labels_recovered(&src, name);
        assert_eq!(label(&l, 1, 3), Some("incomplete"), "{header}: {l:?}");
    }
}

#[test]
fn known_limit_recovered_type_param_default_self_reference() {
    // `U = U` names the type parameter itself (a lookup in the annotation scope, not outer `U`).
    for header in [
        "def inner[U = \\\n        U](): pass",
        "class inner[U = \\\n        list[U]]: pass",
    ] {
        let src = format!("def outer(T, U, V, P, D):\n    {header}\n    return 0\n");
        let l = labels_recovered(&src, "U");
        assert_eq!(label(&l, 1, 3), Some("incomplete"), "{header}: {l:?}");
    }
}

#[test]
fn known_limit_recovered_type_param_default_loses_a_true_outer_read() {
    // The default is evaluated in the enclosing scope, so `D` is read; the recovery absorbs the
    // list or the splat into another node and the reference search drops it.
    for header in [
        "type A[S = \\\n        int, *Ts = \\\n        *D] = tuple[S, *Ts]",
        "def inner[T = \\\n        [D]](): pass",
        "class inner[T = \\\n        [D]]: pass",
        "type A[T = \\\n        [D]] = int",
    ] {
        let src = format!("def outer(T, U, V, P, D):\n    {header}\n    return 0\n");
        let l = labels_recovered(&src, "D");
        assert!(l.is_empty(), "{header}: {l:?}");
    }
}
