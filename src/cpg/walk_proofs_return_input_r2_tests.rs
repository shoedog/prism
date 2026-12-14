//! Rule `return_input`, round-1 folds (lane 8 I-walk PR 4b): the boolean-position Exclude holds only
//! when every token spelled like the occurrence's root sits in an excluded position (F4) and no
//! excluded operand or test writes (F5); the Go non-data-name roles are gone (F3); the depth-zero
//! CFG mapping of a `ReturnValue` uses the OWNING return statement's line (F2).

use petgraph::graph::NodeIndex;

use super::walk_proofs::{prove_return_input, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_return_input_tests::walk_on;
use super::walk_proofs_slot_tests::{at, files_case, var_span};
use super::VarAccess::{Def, Use};
use super::{CodePropertyGraph, CpgNode, LossReason};
use crate::languages::Language;

const REFUSED: LossReason = LossReason::UnprovenReturnInput;

fn returns_of(cpg: &CodePropertyGraph, file: &str) -> Vec<NodeIndex> {
    cpg.graph
        .node_indices()
        .filter(|&id| matches!(cpg.node(id), CpgNode::ReturnValue { file: f, .. } if f == file))
        .collect()
}

/// Every Use of `file` that lies inside the bytes `bounds`.
fn uses_in(cpg: &CodePropertyGraph, file: &str, (lo, hi): (usize, usize)) -> Vec<NodeIndex> {
    cpg.graph
        .node_indices()
        .filter(|&id| {
            matches!(cpg.node(id), CpgNode::Variable { file: f, start_byte, end_byte, access: Use, .. }
                if f == file && lo <= *start_byte && *end_byte <= hi)
        })
        .collect()
}

/// The verdicts of the Use `from` against every return of `file` whose component holds it.
fn verdicts(case: &Case, file: &str, from: NodeIndex) -> Vec<Verdict> {
    returns_of(&case.cpg, file)
        .into_iter()
        .map(|to| prove_return_input(&case.cpg, &case.view(), from, to))
        .filter(|verdict| !matches!(verdict, Verdict::Unknown("use_outside_component")))
        .collect()
}

/// No Use inside `expr` is cut: every (Use, return) pair that holds it is Unknown.
pub(super) fn assert_none_cut(
    name: &str,
    language: Language,
    ext: &str,
    template: &str,
    expr: &str,
) {
    let src = template.replace("EXPR", expr);
    let case = files_case(language, ext, &[("a", &src)]);
    let file = format!("a.{ext}");
    let lo = src.find(expr).unwrap();
    let uses = uses_in(&case.cpg, &file, (lo, lo + expr.len()));
    assert!(!uses.is_empty(), "{name}: no Use in the component");
    let mut seen = 0;
    for from in uses {
        for verdict in verdicts(&case, &file, from) {
            seen += 1;
            assert!(
                matches!(verdict, Verdict::Unknown(_)),
                "{name}: {:?} got {verdict:?}",
                case.cpg.node(from)
            );
        }
    }
    assert!(seen > 0, "{name}: no Use was judged");
}

/// The Use at `(needle, delta, len)` is cut with `family` by every return that holds it.
pub(super) fn assert_cut(name: &str, language: Language, ext: &str, template: &str, row: Row) {
    let (expr, (needle, delta, len), family) = row;
    let src = template.replace("EXPR", expr);
    let case = files_case(language, ext, &[("a", &src)]);
    let file = format!("a.{ext}");
    let start = at(&src, needle, delta);
    let from = var_span(&case.cpg, &file, (start, start + len), Use);
    let got = verdicts(&case, &file, from);
    assert!(!got.is_empty(), "{name}: not judged");
    for verdict in got {
        assert_eq!(
            verdict,
            Verdict::Refused(REFUSED, family),
            "{name}: expected a cut"
        );
    }
}

/// `(expression, (needle, delta, len) of the Use, family)`.
pub(super) type Row = (&'static str, (&'static str, usize, usize), &'static str);

pub(super) const JS: &str = "function f(p, v, c) {\n  let out;\n  return EXPR;\n}\nfunction main() {\n  const r = f(1, 2, 3);\n  sink(r);\n}\n";
pub(super) const PY: &str =
    "def f(v, c, xs):\n    out = None\n    return EXPR\n\ndef main():\n    r = f(1, 2, 3)\n    sink(r)\n";
pub(super) const GO: &str = "package main\n\nfunc f(v string, c string) []any {\n\tvar out string\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(\"a\", \"b\")\n\tsink(r)\n}\n";

// ---- F4: the root token rule --------------------------------------------------------------

#[test]
fn f4_another_spelling_of_the_root_outside_a_boolean_position_is_unknown() {
    for (name, expr) in [
        ("spaced member", "[p.x === 0, p . x]"),
        ("optional chain", "[p.b === 0, p?.b]"),
        ("subscript", "[p.b === 0, p[\"b\"]]"),
        ("bare root", "[p.x === 0, p]"),
        ("root as a call argument", "[p.x === 0, g(p)]"),
    ] {
        assert_none_cut(name, Language::JavaScript, "js", JS, expr);
    }
}

/// The escaped spelling cannot be built into a graph (the producer refuses a file holding one), so
/// the graph comes from `clean` and the proof reads `escaped`, a same-length source whose
/// component holds the escaped token at the same bytes.
fn assert_escape_unknown(name: &str, clean: &str, escaped: &str) {
    assert_eq!(clean.len(), escaped.len(), "{name}: the sources must align");
    let src = JS.replace("EXPR", clean);
    let case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let forged = JS.replace("EXPR", escaped);
    let files =
        super::object_literal_arg_tests::parse_files(Language::JavaScript, &[("a", &forged)], "js");
    let view = crate::reasoning::order::AstOrderView::new(&case.cpg, &files);
    let start = at(&src, "v ===", 0);
    let from = var_span(&case.cpg, "a.js", (start, start + 1), Use);
    let mut seen = 0;
    for to in returns_of(&case.cpg, "a.js") {
        seen += 1;
        let got = prove_return_input(&case.cpg, &view, from, to);
        assert!(matches!(got, Verdict::Unknown(_)), "{name}: {got:?}");
    }
    assert!(seen > 0, "{name}: no return");
}

#[test]
fn f4_an_escaped_identifier_anywhere_in_the_component_is_unknown() {
    assert_escape_unknown(
        "escaped spelling of the root",
        "[v === 0, v     ]",
        "[v === 0, \\u0076]",
    );
    assert_escape_unknown(
        "escaped other identifier",
        "[v === 0, c     ]",
        "[v === 0, \\u0063]",
    );
}

#[test]
fn f4_python_attribute_spelled_like_the_root_only_makes_the_proof_unknown() {
    // Counting more tokens than needed is fine: it can only keep the hop.
    assert_none_cut(
        "second spelling outside",
        Language::Python,
        "py",
        PY,
        "(v in c, v + c)",
    );
}

#[test]
fn f4_every_root_token_in_a_boolean_position_is_still_cut() {
    let js =
        |expr, at, family| assert_cut("js", Language::JavaScript, "js", JS, (expr, at, family));
    js("v == 1 || v.length > 2", ("v ==", 0, 1), "boolean_operand");
    js("p.x === 0", ("p.x ===", 0, 3), "boolean_operand");
    js("g(v) > 0", ("g(v", 2, 1), "boolean_operand");
    assert_cut(
        "python tuple",
        Language::Python,
        "py",
        PY,
        ("(v in xs, v is None)", ("v in", 0, 1), "boolean_operand"),
    );
}

// ---- F5: an excluded operand or test that writes -------------------------------------------

#[test]
fn f5_a_boolean_operand_or_test_with_a_write_is_unknown() {
    for (name, expr) in [
        ("js assignment in an operand", "[(out = v) === null, out]"),
        ("js assignment in a test", "(out = v) ? out : null"),
        ("js augmented assignment", "[(out += v) === null, out]"),
        ("js update expression", "(v++) === 1"),
    ] {
        assert_none_cut(name, Language::JavaScript, "js", JS, expr);
    }
    for (name, expr) in [
        ("python walrus in not", "(not (out := v), out)"),
        ("python walrus in a test", "out if (out := v) else None"),
    ] {
        assert_none_cut(name, Language::Python, "py", PY, expr);
    }
}

#[test]
fn f5_a_go_operand_with_a_func_literal_that_assigns_is_unknown() {
    assert_none_cut(
        "go func literal",
        Language::Go,
        "go",
        GO,
        "[]any{!func() bool { out = v; return true }(), out}",
    );
}

#[test]
fn f5_a_pure_predicate_with_a_call_is_still_cut() {
    assert_cut(
        "js call",
        Language::JavaScript,
        "js",
        JS,
        ("g(v) > 0", ("g(v", 2, 1), "boolean_operand"),
    );
    assert_cut(
        "go call",
        Language::Go,
        "go",
        GO,
        ("[]any{len(v) > 0}", ("(v)", 1, 1), "boolean_operand"),
    );
}

// ---- F3: the removed Go non-data-name roles stay Unknown ----------------------------------

#[test]
fn f3_import_path_basename_is_no_package_name() {
    // `example.test/v2` may declare package `actual`; `v2` can be a package-level value.
    let template = "package main\n\nimport \"example.test/v2\"\n\nfunc f(v string) []string {\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(\"a\")\n\tsink(r)\n}\n";
    assert_none_cut(
        "basename collision",
        Language::Go,
        "go",
        template,
        "[]string{v2.Payload}",
    );
}

#[test]
fn f3_a_function_valued_package_variable_is_no_function_name() {
    let template = "package main\n\nimport \"example.test/hooks\"\n\nfunc f(v string) string {\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(\"a\")\n\tsink(r)\n}\n";
    assert_none_cut("hooks.Read()", Language::Go, "go", template, "hooks.Read()");
}

#[test]
fn f3_a_competing_type_alias_makes_a_struct_key_a_value() {
    let template = "package main\n\ntype T struct{ Key string }\n\nfunc f(v string) map[string]string {\n\ttype T = map[string]string\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(\"a\")\n\tsink(r)\n}\n";
    assert_none_cut(
        "alias shadows the struct",
        Language::Go,
        "go",
        template,
        "T{Key: \"fixed\"}",
    );
}

// ---- F2: the depth-zero mapping uses the owning return statement's line --------------------

fn reached_under_return_input(language: Language, ext: &str, src: &str) -> bool {
    let case = files_case(language, ext, &[("a", src)]);
    let file = format!("a.{ext}");
    let seed = src.find("x = v").or_else(|| src.find("x := v")).unwrap();
    let root = var_span(&case.cpg, &file, (seed, seed + 1), Def);
    let sink_at = at(src, "sink(", 5);
    let sink = var_span(&case.cpg, &file, (sink_at, sink_at + 1), Use);
    walk_on(&case, Some("return_input"), root).frontier_by_root[&root].contains(&sink)
}

#[test]
fn f2_go_unreachable_multiline_return_is_not_admitted_through_an_earlier_statement() {
    let head = "package main\n\nfunc f(v string) (string, string) {\n\tx := v\n";
    let tail = "}\n\nfunc main() {\n\t_, r := f(\"a\")\n\tsink(r)\n}\n";
    let reachable = format!("{head}\treturn \"\",\n\t\tx + \"!\"\n{tail}");
    let dead = format!("{head}\treturn \"\", \"\"\n\treturn \"\",\n\t\tx + \"!\"\n{tail}");
    let dead_one_line = format!("{head}\treturn \"\", \"\"\n\treturn \"\", x + \"!\"\n{tail}");
    let one_line = format!("{head}\treturn \"\", x + \"!\"\n{tail}");
    assert!(reached_under_return_input(Language::Go, "go", &one_line));
    assert!(reached_under_return_input(Language::Go, "go", &reachable));
    assert!(!reached_under_return_input(
        Language::Go,
        "go",
        &dead_one_line
    ));
    assert!(
        !reached_under_return_input(Language::Go, "go", &dead),
        "an unreachable owning return statement must be pruned"
    );
}

#[test]
fn f2_go_third_slot_on_a_later_line_uses_the_return_statement_line() {
    // Python and JS cannot start a component on a later line than `return` (ASI; the grammar's
    // line-continuation token), so Go's expression-list slots are the only multi-line shape.
    let head = "package main\n\nfunc f(v string) (string, string, string) {\n\tx := v\n";
    let tail = "}\n\nfunc main() {\n\t_, _, r := f(\"a\")\n\tsink(r)\n}\n";
    let reachable = format!("{head}\treturn \"\",\n\t\t\"\",\n\t\tx + \"!\"\n{tail}");
    let dead = format!(
        "{head}\treturn \"\", \"\", \"\"\n\treturn \"\",\n\t\t\"\",\n\t\tx + \"!\"\n{tail}"
    );
    assert!(reached_under_return_input(Language::Go, "go", &reachable));
    assert!(!reached_under_return_input(Language::Go, "go", &dead));
}
