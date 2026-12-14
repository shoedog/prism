//! Rule `return_input`, lane 8 "4b leftovers": the no-write rule names the statement kinds the
//! grammars really emit (Go `inc_statement`/`dec_statement`, Python `for_in_clause`), and the
//! depth-zero return-line gate refuses a `ReturnValue` the file's own return list does not hold
//! (a foreign function identity, a missing view) instead of falling back to the component's line.

use std::collections::BTreeSet;

use petgraph::graph::NodeIndex;

use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::walk_proofs::return_statement_line;
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_return_input_r2_tests::{assert_cut, assert_none_cut, PY};
use super::walk_proofs_return_input_tests::walk_on;
use super::walk_proofs_slot_tests::{at, files_case, var_span};
use super::VarAccess::{Def, Use};
use super::{CodePropertyGraph, CpgNode};
use crate::languages::Language;

const GO_ALIAS: &str = "package main\n\nfunc f(v int) []any {\n\talias := &v\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(1)\n\tsink(r)\n}\n";

// ---- fix 1: Go `inc_statement` / `dec_statement` are writes -----------------------------------

/// Fails on main: the write list names `inc_dec_statement`, a kind the vendored Go grammar never
/// emits, so `(*p)++` / `(*p)--` inside the boolean operand is no write and `v` is cut (Refused).
#[test]
fn go_func_literal_with_an_increment_or_decrement_in_a_boolean_operand_is_unknown() {
    for (name, expr) in [
        (
            "increment",
            "[]any{!func(p *int) bool { (*p)++; return true }(&v), *alias}",
        ),
        (
            "decrement",
            "[]any{!func(p *int) bool { (*p)--; return true }(&v), *alias}",
        ),
    ] {
        assert_none_cut(name, Language::Go, "go", GO_ALIAS, expr);
    }
}

/// Control (passes on main): the same literal without an update is still a cut.
#[test]
fn go_func_literal_without_an_update_in_a_boolean_operand_is_still_cut() {
    assert_cut(
        "go literal without ++",
        Language::Go,
        "go",
        GO_ALIAS,
        (
            "[]any{!func(p *int) bool { return *p > 0 }(&v)}",
            ("v)}", 0, 1),
            "boolean_operand",
        ),
    );
}

// ---- fix 3: a Python comprehension target writes -------------------------------------------

/// Fails on main: `for o.p in xs` is a `for_in_clause` that stores into `o.p`; it is not on the
/// write list, so the boolean operand holding it is cut.
#[test]
fn python_comprehension_with_an_attribute_target_in_a_boolean_operand_is_unknown() {
    for (name, expr) in [
        ("not over a comprehension", "not [1 for o.p in xs]"),
        (
            "in over a comprehension",
            "[len([0 for o.p in [v]]) in (1,), o.p]",
        ),
    ] {
        assert_none_cut(name, Language::Python, "py", PY, expr);
    }
}

/// Control (passes on main): an identifier target writes no attribute and the hop stays cut.
#[test]
fn python_comprehension_with_an_identifier_target_in_a_boolean_operand_is_still_cut() {
    assert_cut(
        "identifier target",
        Language::Python,
        "py",
        PY,
        ("not [1 for x in xs]", ("xs]", 0, 2), "boolean_operand"),
    );
}

// ---- fix 2: the return lookup checks the function identity; the gate refuses without it -----

const GO_TWO: &str = "package main\n\nfunc f(v string) string {\n\treturn v + \"!\"\n}\n\nfunc g(v string) string {\n\treturn v\n}\n\nfunc main() {\n\tr := f(\"a\")\n\tsink(r)\n}\n";

fn the_return(case: &Case) -> NodeIndex {
    let found: Vec<_> = case
        .cpg
        .graph
        .node_indices()
        .filter(
            |&id| matches!(case.cpg.node(id), CpgNode::ReturnValue { file, .. } if file == "a.go"),
        )
        .collect();
    assert_eq!(found.len(), 1, "one ReturnValue in f");
    found[0]
}

/// The real node of `f`, and a clone that claims to belong to `g` (line 7) while its return and
/// component bytes still lie in `f`: a stale or foreign node whose spans coincide with a return of
/// a function other than the one that owns the bytes.
fn real_and_foreign(case: &Case) -> (CpgNode, CpgNode) {
    let real = case.cpg.node(the_return(case)).clone();
    let mut foreign = real.clone();
    let CpgNode::ReturnValue {
        function,
        function_start_line,
        ..
    } = &mut foreign
    else {
        unreachable!()
    };
    assert_eq!((function.as_str(), *function_start_line), ("f", 3));
    *function = "g".to_string();
    *function_start_line = 7;
    (real, foreign)
}

fn go_two() -> Case {
    files_case(Language::Go, "go", &[("a", GO_TWO)])
}

/// Fails on main: `return_component` compares spans and slot only, so the foreign node (function
/// `g`, bytes of `f`'s return) maps to `f`'s return line.
#[test]
fn a_foreign_function_identity_maps_to_no_return_statement_line() {
    let case = go_two();
    let (real, foreign) = real_and_foreign(&case);
    let parsed = &case.files["a.go"];
    assert_eq!(return_statement_line(parsed, &real), Some(4));
    assert_eq!(return_statement_line(parsed, &foreign), None);
}

fn with_return_input<T>(run: impl FnOnce() -> T) -> T {
    let proofs = WalkProofs::from_parts_real(None, None, Some("return_input"), false)
        .unwrap()
        .unwrap();
    with_walk_proofs(Some(proofs), run)
}

fn gate(
    cpg: &CodePropertyGraph,
    case: &Case,
    target: NodeIndex,
    lines: &[usize],
    with_view: bool,
) -> bool {
    let set: BTreeSet<(String, usize)> = lines.iter().map(|l| ("a.go".to_string(), *l)).collect();
    let view = case.view();
    with_return_input(|| {
        cpg.cfg_valid(
            "a.go",
            1,
            Some(&set),
            true,
            target,
            with_view.then_some(&view as &dyn super::SameLineOrderView),
        )
    })
}

/// Fails on main: with no view (`None`) the gate falls back to the component's line (4, in the
/// reachable set), where main's pre-4b behaviour for a `ReturnValue` is to refuse.
#[test]
fn the_return_gate_refuses_without_a_view() {
    let case = go_two();
    let target = the_return(&case);
    assert!(!gate(&case.cpg, &case, target, &[4], false));
}

/// Fails on main: a view is present, but the node is foreign, so the lookup fails (`None`) and
/// the gate again falls back to the component's line instead of refusing.
#[test]
fn the_return_gate_refuses_a_foreign_node_even_with_a_view() {
    let mut case = go_two();
    let (_, foreign) = real_and_foreign(&case);
    let target = the_return(&case);
    *case.cpg.graph.node_weight_mut(target).unwrap() = foreign;
    assert!(!gate(&case.cpg, &case, target, &[4], true));
}

/// Control (passes on main): the real in-function node with its view maps to its return
/// statement's line: reachable line in the set admits, a set without it refuses.
#[test]
fn the_return_gate_still_maps_the_real_node_to_its_return_statement_line() {
    let case = go_two();
    let target = the_return(&case);
    assert!(gate(&case.cpg, &case, target, &[4], true));
    assert!(!gate(&case.cpg, &case, target, &[6], true));
}

// ---- review round 1: the identity check uses the producer's own function key ---------------

/// The Def of `file` that overlaps `(lo, hi)` (a C declarator's span can include its `*`).
fn def_at(case: &Case, file: &str, (lo, hi): (usize, usize)) -> NodeIndex {
    let found: Vec<_> = case
        .cpg
        .graph
        .node_indices()
        .filter(|&id| matches!(case.cpg.node(id), CpgNode::Variable { file: f, start_byte, end_byte, access: Def, .. }
            if f == file && *start_byte < hi && lo < *end_byte))
        .collect();
    assert_eq!(found.len(), 1, "Defs near {lo}..{hi}: {found:?}");
    found[0]
}

/// Does the walk from the Def at `seed` (needle, length) reach the `sink(r)` Use under
/// `return_input`, with the return hop at depth zero?
fn reached(language: Language, ext: &str, src: &str, seed: (&str, usize)) -> bool {
    let case = files_case(language, ext, &[("a", src)]);
    let file = format!("a.{ext}");
    let start = at(src, seed.0, 0);
    let root = def_at(&case, &file, (start, start + seed.1));
    let sink_at = at(src, "sink(r", 5);
    let sink = var_span(&case.cpg, &file, (sink_at, sink_at + 1), Use);
    walk_on(&case, Some("return_input"), root).frontier_by_root[&root].contains(&sink)
}

/// Fails on 37424e505: a C function's name is declarator-nested, so `owned_by` never matches it,
/// the real node fails the identity check and the depth-zero gate refuses it.
#[test]
fn a_real_c_function_return_keeps_the_depth_zero_hop() {
    let src = "char *next(char *p, int *len) {\n    char *q = p;\n    return q + 2 + (*len);\n}\n\nvoid run(char *t) {\n    char *r;\n    r = next(t, 0);\n    sink(r);\n}\n";
    assert!(reached(Language::C, "c", src, ("q = p", 1)));
}

/// A JS class-field arrow has an inferred name `owned_by` cannot read. If this passes on
/// 37424e505 it is a control (the name is read from the field), not a RED test.
#[test]
fn a_real_js_class_field_arrow_return_keeps_the_depth_zero_hop() {
    let src = "class C {\n  static f = (v) => {\n    const w = v;\n    return w + \"!\";\n  };\n}\nfunction main() {\n  const r = C.f(\"a\");\n  sink(r);\n}\n";
    assert!(reached(Language::JavaScript, "js", src, ("w = v", 1)));
}

/// A foreign node that changes only the name (same line), or only the line (same name), fails
/// the identity check. Fails on main-of-this-branch only if `owned_by` is too loose; pins both.
#[test]
fn a_foreign_node_that_changes_only_the_name_or_only_the_line_maps_to_none() {
    let case = go_two();
    let parsed = &case.files["a.go"];
    let (real, _) = real_and_foreign(&case);
    for (name, line) in [("g", 3), ("f", 7)] {
        let mut node = real.clone();
        let CpgNode::ReturnValue {
            function,
            function_start_line,
            ..
        } = &mut node
        else {
            unreachable!()
        };
        *function = name.to_string();
        *function_start_line = line;
        assert_eq!(return_statement_line(parsed, &node), None, "{name}@{line}");
    }
}

/// A destructured attribute target and a subscript target of a comprehension store too.
#[test]
fn python_comprehension_with_a_tuple_or_subscript_target_is_unknown() {
    for (name, expr) in [
        ("tuple target", "not [1 for (o.p, q) in xs]"),
        ("subscript target", "not [1 for o[0] in xs]"),
    ] {
        assert_none_cut(name, Language::Python, "py", PY, expr);
    }
}

// ---- review round 2: a decorated Python function is keyed by its decorator's line ----------

const PY_DECORATED: &str = "DECORATOR\ndef f(v):\n    w = v\n    return w + \"!\"\n\ndef main():\n    r = f(\"a\")\n    sink(r)\n";

/// Fails on 36fe7ef25: the producer keys a decorated function by the decorator line, the new
/// identity check read only the `def` line, so the real node was refused at the depth-zero gate.
#[test]
fn a_real_decorated_python_return_keeps_the_depth_zero_hop() {
    let src = PY_DECORATED.replace("DECORATOR", "@deco");
    assert!(reached(Language::Python, "py", &src, ("w = v", 1)));
}

/// Control (passes on 36fe7ef25): the same function without a decorator.
#[test]
fn a_real_undecorated_python_return_keeps_the_depth_zero_hop() {
    let src = PY_DECORATED.replace("DECORATOR\n", "");
    assert!(reached(Language::Python, "py", &src, ("w = v", 1)));
}

// ---- review round 2: other languages' function nodes keep the hop (controls) ---------------

#[test]
fn a_real_ts_decorated_method_return_keeps_the_depth_zero_hop() {
    let src = "class C {\n  @dec\n  f(v: string) {\n    const w = v;\n    return w + \"!\";\n  }\n}\nfunction main() {\n  const c = new C();\n  const r = c.f(\"a\");\n  sink(r);\n}\n";
    assert!(reached(Language::TypeScript, "ts", src, ("w = v", 1)));
}

#[test]
fn a_real_js_export_function_return_keeps_the_depth_zero_hop() {
    let src = "export function f(v) {\n  const w = v;\n  return w + \"!\";\n}\nfunction main() {\n  const r = f(\"a\");\n  sink(r);\n}\n";
    assert!(reached(Language::JavaScript, "js", src, ("w = v", 1)));
}

#[test]
fn a_real_java_annotated_method_return_keeps_the_depth_zero_hop() {
    let src = "class C {\n  @Override\n  public String f(String v) {\n    String w = v;\n    return w + \"!\";\n  }\n  void run() {\n    String r = f(\"a\");\n    sink(r);\n  }\n}\n";
    assert!(reached(Language::Java, "java", src, ("w = v", 1)));
}

#[test]
fn a_real_go_method_return_keeps_the_depth_zero_hop() {
    let src = "package main\n\ntype T struct{}\n\nfunc (t T) f(v string) string {\n\tw := v\n\treturn w + \"!\"\n}\n\nfunc main() {\n\tvar t T\n\tr := t.f(\"a\")\n\tsink(r)\n}\n";
    assert!(reached(Language::Go, "go", src, ("w := v", 1)));
}
