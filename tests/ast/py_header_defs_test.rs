//! Python binding forms with no Assignments-query node (Refs #1085, design D2a): `for` targets
//! (`async for` too), `import`/`from .. import` names, `def`/`class` names and match captures get
//! a Def at their identifier; a bare annotation `x: int` binds nothing and is no Def.
//! A `for` target (and a match capture) gens without killing: the header also exits on exhaustion.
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
    use prism::cpg::{FlowConfidence, FlowDoubt};
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{src}");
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
fn mi14_nested_def_name_is_a_def() {
    let src = "def mi14(a):\n    x = a\n    def x():\n        return 1\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 5).is_some(), "{l:?}");
}

#[test]
fn control_mi14_known_limit_header_defs_do_not_kill() {
    // A header def gens without killing, and a `def` line is no statement of the generic Python
    // CFG: the old def stays `exact` past the rebinding, as on the base (W2).
    let src = "def mi14(a):\n    x = a\n    def x():\n        return 1\n    return x\n";
    assert_eq!(label(&labels(src, "x"), 2, 5), Some("exact"));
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
fn mi15_nested_class_name_is_a_def() {
    let src = "def mi15(a):\n    x = a\n    class x:\n        pass\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 3, 5).is_some(), "{l:?}");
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
fn ma02_match_capture_is_a_def_without_kill() {
    let src = "def ma02(v):\n    x = 0\n    match v:\n        case [x, y]:\n            z = x\n        case _:\n            z = x\n    return x\n";
    let l = labels(src, "x");
    assert!(label(&l, 4, 5).is_some(), "{l:?}");
    assert_ne!(
        label(&l, 2, 7),
        Some("killed"),
        "a failed match leaves x: {l:?}"
    );
}

#[test]
fn ma04_class_pattern_capture_and_case_as_name() {
    let src = "def ma04(v):\n    match v:\n        case int(n) if n > 5:\n            r = n\n        case [1, *rest] as whole:\n            r = (rest, whole)\n        case {\"k\": w, **more}:\n            r = (w, more)\n    return r\n";
    assert!(label(&labels(src, "n"), 3, 4).is_some());
    assert!(label(&labels(src, "rest"), 5, 6).is_some());
    assert!(label(&labels(src, "whole"), 5, 6).is_some());
    assert!(label(&labels(src, "w"), 7, 8).is_some());
    assert!(label(&labels(src, "more"), 7, 8).is_some());
    assert!(
        labels(src, "int").is_empty(),
        "a class pattern's class is no capture"
    );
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
fn control_fr01_known_limit_d2b_old_def_stays_exact_into_the_body() {
    // D2b (iteration-entry kill) is a later slice: the old def keeps `exact` into the body.
    let src = "def fr01(a, xs):\n    x = a\n    for x in xs:\n        y = x\n    return x\n";
    let l = labels(src, "x");
    assert_eq!(label(&l, 2, 4), Some("exact"), "{l:?}");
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
