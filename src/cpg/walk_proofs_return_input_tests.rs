//! Rule `return_input` (lane 8 I-walk PR 4b): the walk cuts a hop into a returned component only
//! when the returned content provably does not hold the selected occurrence's data (boolean
//! results, test-only positions, non-data names, each by a closed positive AST form); every other
//! hop is admitted, and cut only by `return_input+unknown`. The depth-zero CFG test maps a
//! `ReturnValue` target to its return line, only under the rule.
//!
//! Each Exclude row is one change away from a control that stays admitted.

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::walk_proofs::{prove_return_input, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_tests::{at, files_case, var_span};
use super::VarAccess::{Def, Use};
use super::{CodePropertyGraph, CpgNode, LossReason, Relation};
use crate::languages::Language;

const REFUSED: LossReason = LossReason::UnprovenReturnInput;

fn return_node(cpg: &CodePropertyGraph, file: &str) -> NodeIndex {
    let mut nodes = cpg
        .graph
        .node_indices()
        .filter(|&id| matches!(cpg.node(id), CpgNode::ReturnValue { file: f, .. } if f == file));
    let node = nodes.next().expect("no ReturnValue");
    assert!(
        nodes.next().is_none(),
        "several ReturnValue nodes in {file}"
    );
    node
}

/// The verdict for the Use spelled `text` at `needle` + `delta` of `src`.
fn verdict(
    case: &Case,
    file: &str,
    src: &str,
    (needle, delta, len): (&str, usize, usize),
) -> Verdict {
    let start = at(src, needle, delta);
    let from = var_span(&case.cpg, file, (start, start + len), Use);
    prove_return_input(
        &case.cpg,
        &case.view(),
        from,
        return_node(&case.cpg, file),
        parent_of(&case.cpg, from),
    )
}

/// The node that feeds `from` by data flow: what the walk's parent entry is for a Use.
fn parent_of(cpg: &CodePropertyGraph, from: NodeIndex) -> Option<NodeIndex> {
    cpg.graph
        .edges_directed(from, petgraph::Direction::Incoming)
        .find(|edge| edge.weight().is_data_flow())
        .map(|edge| edge.source())
}

fn assert_verdict(name: &str, got: Verdict, family: Option<&str>) {
    match (family, &got) {
        (Some(family), Verdict::Refused(REFUSED, got)) => assert_eq!(*got, family, "{name}"),
        (None, Verdict::Unknown(_)) => {}
        _ => panic!("{name}: expected {family:?}, got {got:?}"),
    }
}

/// `(name, expression, (needle, delta, len) of the Use, expected family)`; `None` = Unknown.
type Row = (
    &'static str,
    &'static str,
    (&'static str, usize, usize),
    Option<&'static str>,
);

fn check_rows(language: Language, ext: &str, template: &str, rows: &[Row]) {
    for (name, expr, use_at, family) in rows {
        let src = template.replace("EXPR", expr);
        let case = files_case(language, ext, &[("a", &src)]);
        let file = format!("a.{ext}");
        assert_verdict(name, verdict(&case, &file, &src, *use_at), *family);
    }
}

const JS: &str = "function f(v, c) {\n  return EXPR;\n}\nfunction main() {\n  const r = f(1, 2);\n  sink(r);\n}\n";

#[test]
fn js_boolean_results_and_tests_are_excluded() {
    let v = |needle: &'static str, delta| (needle, delta, 1);
    check_rows(
        Language::JavaScript,
        "js",
        JS,
        &[
            (
                "strict equal",
                "v === 'x'",
                v("v ===", 0),
                Some("boolean_operand"),
            ),
            (
                "strict not equal",
                "v !== 'x'",
                v("v !==", 0),
                Some("boolean_operand"),
            ),
            ("equal", "v == 1", v("v ==", 0), Some("boolean_operand")),
            ("not equal", "v != 1", v("v !=", 0), Some("boolean_operand")),
            ("less", "v < 2", v("v <", 0), Some("boolean_operand")),
            (
                "greater equal",
                "v >= 2",
                v("v >=", 0),
                Some("boolean_operand"),
            ),
            (
                "in right operand",
                "'k' in v",
                v("in v", 3),
                Some("boolean_operand"),
            ),
            (
                "instanceof",
                "v instanceof Date",
                v("v inst", 0),
                Some("boolean_operand"),
            ),
            ("not", "!v", v("!v", 1), Some("boolean_operand")),
            ("double not", "!!v", v("!!v", 2), Some("boolean_operand")),
            (
                "comparison nested in a call",
                "g(v === 1)",
                v("v ===", 0),
                Some("boolean_operand"),
            ),
            (
                "comparison under or, first operand",
                "v === '' || c",
                v("v ===", 0),
                Some("boolean_operand"),
            ),
            (
                "ternary test",
                "v ? 'a' : 'b'",
                v("v ?", 0),
                Some("conditional_test"),
            ),
            (
                "ternary test is a comparison",
                "v === 1 ? c : 'b'",
                v("v ===", 0),
                Some("boolean_operand"),
            ),
        ],
    );
}

#[test]
fn js_every_other_role_stays_unknown() {
    let v = |needle: &'static str, delta| (needle, delta, 1);
    check_rows(
        Language::JavaScript,
        "js",
        JS,
        &[
            ("call argument", "g(v)", v("g(v", 2), None),
            ("array element", "[v]", v("[v", 1), None),
            ("object value", "({k: v})", v("k: v", 3), None),
            ("concatenation", "v + '!'", v("v +", 0), None),
            ("or is not boolean", "v || c", v("v ||", 0), None),
            ("and is not boolean", "v && c", v("v &&", 0), None),
            ("nullish", "v ?? c", v("v ??", 0), None),
            ("ternary value arm", "c ? v : 'b'", v("? v", 2), None),
            ("ternary else arm", "c ? 'a' : v", v(": v", 2), None),
            ("bitwise and", "v & 0", v("v &", 0), None),
            ("negation", "-v", v("-v", 1), None),
            ("typeof is not listed", "typeof v", v("typeof v", 7), None),
            ("template", "`x${v}`", v("${v", 2), None),
            ("comma", "(c, v)", v(", v", 2), None),
            (
                "second operand after a comparison",
                "v === '' || g(v)",
                v("g(v", 2),
                None,
            ),
            (
                "ternary value arm of a comparison test",
                "v === 1 ? v : c",
                v("? v", 2),
                None,
            ),
        ],
    );
}

#[test]
fn js_callee_path_with_no_second_carrier_of_the_receiver_stays_unknown() {
    let src = JS.replace("EXPR", "v.run(1)");
    let case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let path = verdict(&case, "a.js", &src, ("v.run", 0, 5));
    // The formal's Def feeds only the path Use, so the path Use carries the receiver's data.
    assert_verdict("callee path", path, None);
    let receiver = verdict(&case, "a.js", &src, ("v.run", 0, 1));
    assert_verdict("receiver", receiver, None);
}

#[test]
fn python_only_always_boolean_operators_are_excluded() {
    let v = |needle: &'static str, delta| (needle, delta, 1);
    check_rows(
        Language::Python,
        "py",
        "def f(v, c):\n    return EXPR\n\ndef main():\n    r = f(1, 2)\n    sink(r)\n",
        &[
            ("not", "not v", v("not v", 4), Some("boolean_operand")),
            (
                "in",
                "v in ('y', 'n')",
                v("v in", 0),
                Some("boolean_operand"),
            ),
            (
                "not in",
                "v not in c",
                v("v not", 0),
                Some("boolean_operand"),
            ),
            ("is", "v is None", v("v is", 0), Some("boolean_operand")),
            (
                "is not",
                "v is not None",
                v("v is", 0),
                Some("boolean_operand"),
            ),
            (
                "test of a conditional",
                "1 if v else 2",
                v("v else", 0),
                Some("conditional_test"),
            ),
            ("equality may be overloaded", "v == 'x'", v("v ==", 0), None),
            ("less may be overloaded", "v < 3", v("v <", 0), None),
            (
                "chain with an overloadable operator",
                "1 < v in c",
                v("v in", 0),
                None,
            ),
            ("or is not boolean", "v or c", v("v or", 0), None),
            ("and is not boolean", "v and c", v("v and", 0), None),
            (
                "conditional value arm",
                "1 if c else v",
                v("else v", 5),
                None,
            ),
            ("call argument", "g(v)", v("g(v", 2), None),
            ("concatenation", "v + 'x'", v("v +", 0), None),
        ],
    );
}

const GO: &str = "package main\n\nimport \"strings\"\n\ntype Form struct {\n\tName string\n}\n\nfunc f(v string, ok bool) Form {\n\treturn EXPR\n}\n\nfunc main() {\n\tr := f(\"a\", true)\n\tsink(r)\n}\n";

#[test]
fn go_booleans_package_qualifier_struct_key_and_callee_are_excluded() {
    let call = "Form{Name: strings.TrimSpace(v)}";
    let spans = |needle: &'static str, delta, len| (needle, delta, len);
    check_rows(
        Language::Go,
        "go",
        GO,
        &[
            ("struct key", call, spans("Name:", 0, 4), Some("struct_key")),
            (
                "package qualifier",
                call,
                spans("strings.Trim", 0, 7),
                Some("package_qualifier"),
            ),
            (
                "callee path",
                call,
                spans("strings.Trim", 0, 17),
                Some("callee_path"),
            ),
            ("argument of the callee", call, spans("(v)", 1, 1), None),
        ],
    );
}

#[test]
fn go_bool_shapes() {
    check_rows(
        Language::Go,
        "go",
        &GO.replace("Form {", "bool {"),
        &[
            (
                "comparison",
                "v == \"x\"",
                ("v ==", 0, 1),
                Some("boolean_operand"),
            ),
            (
                "and of a comparison",
                "ok && v != \"\"",
                ("v !=", 0, 1),
                Some("boolean_operand"),
            ),
            (
                "not of a call",
                "!strings.HasPrefix(v, \"a\")",
                ("(v,", 1, 1),
                Some("boolean_operand"),
            ),
            (
                "or of calls",
                "strings.HasPrefix(v, \"a\") || ok",
                ("(v,", 1, 1),
                Some("boolean_operand"),
            ),
            (
                "call argument alone",
                "strings.HasPrefix(v, \"a\")",
                ("(v,", 1, 1),
                None,
            ),
        ],
    );
}

#[test]
fn go_names_that_are_not_proved_stay_unknown() {
    // A map literal key is a value, and an undeclared or twice-declared type proves no field.
    let map = GO.replace("Form {", "map[string]string {");
    check_rows(
        Language::Go,
        "go",
        &map,
        &[(
            "map literal key",
            "map[string]string{v: \"x\"}",
            ("{v:", 1, 1),
            None,
        )],
    );
    check_rows(
        Language::Go,
        "go",
        GO,
        &[(
            "unknown struct type",
            "Other{Name: v}",
            ("Name:", 0, 4),
            None,
        )],
    );
    let twice = format!("{GO}\nfunc g() {{\n\ttype Form struct {{ Name int }}\n}}\n");
    let src = twice.replace("EXPR", "Form{Name: v}");
    let case = files_case(Language::Go, "go", &[("a", &src)]);
    assert_verdict(
        "two declarations of the type",
        verdict(&case, "a.go", &src, ("Name:", 0, 4)),
        None,
    );
    // A parameter spelled like the import makes the qualifier a value.
    let shadow = GO.replace("v string", "strings string");
    check_rows(
        Language::Go,
        "go",
        &shadow,
        &[(
            "shadowed package name",
            "strings.ToUpper(\"x\")",
            ("strings.To", 0, 7),
            None,
        )],
    );
    // A package that is not imported is no qualifier.
    let bare = GO.replace("import \"strings\"\n\n", "");
    check_rows(
        Language::Go,
        "go",
        &bare,
        &[(
            "not imported",
            "strings.ToUpper(\"x\")",
            ("strings.To", 0, 7),
            None,
        )],
    );
}

#[test]
fn a_pair_that_is_not_a_use_in_its_own_return_is_unknown() {
    let src = "function f(v, c) {\n  return v === 1;\n}\nfunction h(w) {\n  return w + 1;\n}\nfunction main() {\n  const a = f(1, 2);\n  const b = h(3);\n  sink(a, b);\n}\n";
    let case = files_case(Language::JavaScript, "js", &[("a", src)]);
    let cpg = &case.cpg;
    let rets: Vec<NodeIndex> = cpg
        .graph
        .node_indices()
        .filter(|&id| matches!(cpg.node(id), CpgNode::ReturnValue { .. }))
        .collect();
    assert_eq!(rets.len(), 2);
    let w = at(src, "w + 1", 0);
    let from = var_span(cpg, "a.js", (w, w + 1), Use);
    let first_return = rets
        .iter()
        .copied()
        .find(
            |&id| matches!(cpg.node(id), CpgNode::ReturnValue { function, .. } if function == "f"),
        )
        .unwrap();
    // A Use of `h` against the return of `f`: outside its component.
    assert!(matches!(
        prove_return_input(cpg, &case.view(), from, first_return, None),
        Verdict::Unknown("use_outside_component")
    ));
    // A Def is no Use, and a Use is no return.
    let def = var_span(cpg, "a.js", (at(src, "v, c", 0), at(src, "v, c", 1)), Def);
    assert!(matches!(
        prove_return_input(cpg, &case.view(), def, first_return, None),
        Verdict::Unknown("not_use_to_return")
    ));
    assert!(matches!(
        prove_return_input(cpg, &case.view(), from, from, None),
        Verdict::Unknown("not_use_to_return")
    ));
}

#[test]
fn a_return_node_the_file_does_not_hold_is_unknown() {
    let src = JS.replace("EXPR", "v === 1");
    let mut case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let real = return_node(&case.cpg, "a.js");
    let CpgNode::ReturnValue { .. } = case.cpg.node(real).clone() else {
        unreachable!()
    };
    let mut forged = case.cpg.node(real).clone();
    if let CpgNode::ReturnValue { child_slot, .. } = &mut forged {
        *child_slot += 3;
    }
    let forged = case.cpg.graph.add_node(forged);
    let start = at(&src, "v ===", 0);
    let from = var_span(&case.cpg, "a.js", (start, start + 1), Use);
    assert!(matches!(
        prove_return_input(&case.cpg, &case.view(), from, forged, None),
        Verdict::Unknown("no_return_component")
    ));
}

/// The walk with return flow on (the mode the CLI's trace uses), under `rule`.
fn walk_on(case: &Case, rule: Option<&str>, root: NodeIndex) -> super::Trace {
    let proofs = rule.map(|rule| {
        super::trace_proofs::WalkProofs::from_parts_real(None, None, Some(rule), false)
            .unwrap()
            .unwrap()
    });
    super::trace_proofs::with_walk_proofs(proofs, || {
        case.cpg
            .taint_trace_nodes_with_mode(&[root], Some(&case.view()), super::ReturnFlowMode::On)
    })
}

// ---- the walk ---------------------------------------------------------------------------

const CALLER: &str = "function f(p) {\n  const v = p;\n  return EXPR;\n}\nfunction main() {\n  const t = acquire();\n  const r = f(t);\n  sink(r);\n}\n";

/// Reached under the walk with no rule, `return_input` and `return_input+unknown`.
fn arms(case: &Case, root: NodeIndex, sink: NodeIndex) -> [bool; 3] {
    [None, Some("return_input"), Some("return_input+unknown")]
        .map(|rule| walk_on(case, rule, root).frontier_by_root[&root].contains(&sink))
}

fn caller_walk(expr: &str) -> [bool; 3] {
    let src = CALLER.replace("EXPR", expr);
    let case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let root = var_span(
        &case.cpg,
        "a.js",
        (at(&src, "t = ", 0), at(&src, "t = ", 1)),
        Def,
    );
    let sink_at = at(&src, "sink(r", 5);
    let sink = var_span(&case.cpg, "a.js", (sink_at, sink_at + 1), Use);
    arms(&case, root, sink)
}

#[test]
fn caller_seeded_walk_cuts_only_the_excluded_roles() {
    // [off, return_input, return_input+unknown]
    for (expr, expected) in [
        ("v === 'x'", [true, false, false]),
        ("!v", [true, false, false]),
        ("v ? 'a' : 'b'", [true, false, false]),
        ("g(v)", [true, true, false]),
        ("v + '!'", [true, true, false]),
        ("[v]", [true, true, false]),
        ("c ? v : 'b'", [true, true, false]),
        // One excluded and one unknown occurrence: the unknown one keeps the flow.
        ("v === '' || g(v)", [true, true, false]),
        ("v === 1 ? 'a' : v === 2", [true, false, false]),
    ] {
        assert_eq!(caller_walk(expr), expected, "{expr}");
    }
}

const SEEDED: &str = "function f(p) {\n  const v = p;\n  return EXPR;\n}\nfunction main(y) {\n  const r = f(y);\n  sink(r);\n}\n";

fn seeded(expr: &str, rule: Option<&str>) -> (bool, Vec<(LossReason, Relation)>) {
    let src = SEEDED.replace("EXPR", expr);
    let case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let root = var_span(
        &case.cpg,
        "a.js",
        (at(&src, "v = p", 0), at(&src, "v = p", 1)),
        Def,
    );
    let sink_at = at(&src, "sink(r", 5);
    let sink = var_span(&case.cpg, "a.js", (sink_at, sink_at + 1), Use);
    let trace = walk_on(&case, rule, root);
    let cuts = trace
        .cuts
        .iter()
        .filter(|cut| cut.root == root)
        .map(|cut| (cut.reason, cut.relation))
        .collect();
    (trace.frontier_by_root[&root].contains(&sink), cuts)
}

#[test]
fn depth_zero_return_value_is_mapped_only_under_the_rule() {
    // w05: main's depth-zero test cuts the ReturnValue `cfg_pruned`; the rule maps it to its line.
    let (off, cuts) = seeded("v + '!'", None);
    assert!(!off);
    assert!(
        cuts.contains(&(LossReason::CfgPruned, Relation::ReturnInput)),
        "{cuts:?}"
    );
    let (on, _) = seeded("v + '!'", Some("return_input"));
    assert!(on, "an Unknown role is admitted at depth zero once mapped");
    let (strict, cuts) = seeded("v + '!'", Some("return_input+unknown"));
    assert!(!strict);
    assert!(cuts.contains(&(REFUSED, Relation::ReturnInput)), "{cuts:?}");
    // Another rule does not map it.
    let (other, cuts) = seeded("v + '!'", Some("iv"));
    assert!(!other);
    assert!(
        cuts.contains(&(LossReason::CfgPruned, Relation::ReturnInput)),
        "{cuts:?}"
    );
}

#[test]
fn depth_zero_excluded_role_is_cut_with_its_own_reason() {
    let (on, cuts) = seeded("v === 'x'", Some("return_input"));
    assert!(!on);
    assert!(cuts.contains(&(REFUSED, Relation::ReturnInput)), "{cuts:?}");
    assert!(
        !cuts.contains(&(LossReason::CfgPruned, Relation::ReturnInput)),
        "{cuts:?}"
    );
}

#[test]
fn a_graph_only_walk_admits_every_return_hop_and_cuts_them_with_unknown() {
    let src = SEEDED.replace("EXPR", "v === 'x' || g(v)");
    let case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let root = var_span(
        &case.cpg,
        "a.js",
        (at(&src, "v = p", 0), at(&src, "v = p", 1)),
        Def,
    );
    let sink_at = at(&src, "sink(r", 5);
    let sink = var_span(&case.cpg, "a.js", (sink_at, sink_at + 1), Use);
    let reached = |rule: &str| {
        let proofs =
            super::trace_proofs::WalkProofs::from_parts_real(None, None, Some(rule), false)
                .unwrap()
                .unwrap();
        super::trace_proofs::with_walk_proofs(Some(proofs), || {
            case.cpg
                .taint_trace_nodes_with_mode(&[root], None, super::ReturnFlowMode::On)
                .frontier_by_root[&root]
                .contains(&sink)
        })
    };
    // No view: the proof knows nothing, so the plain arm admits and the strict arm cuts.
    assert!(reached("return_input"));
    assert!(!reached("return_input+unknown"));
}

#[test]
fn a_callee_path_that_is_the_only_carrier_of_the_receiver_is_not_cut() {
    // d-return-ts-trim: the receiver `v` has no ReturnInput edge of its own, so the path Use `v.trim`
    // is how the receiver's data reaches the return: Unknown, never excluded.
    let src = include_str!("../../tests/taint_parity/d-return-ts-trim/a.ts");
    let case = files_case(Language::TypeScript, "ts", &[("a", src)]);
    let got = verdict(&case, "a.ts", src, ("v.trim", 0, 6));
    assert!(matches!(got, Verdict::Unknown(_)), "{got:?}");
}

#[test]
fn return_input_alone_does_not_fence_a_recursive_binding() {
    // b04: the self-call fence belongs to rule (i); under `return_input` alone the walk is main's.
    let src = include_str!("../../tests/taint_parity/b04/a.js");
    let case = files_case(Language::JavaScript, "js", &[("a", src)]);
    let root = var_span(&case.cpg, "a.js", (30, 31), Def);
    let sink = var_span(&case.cpg, "a.js", (92, 95), Use);
    let reached = |rule| walk_on(&case, rule, root).frontier_by_root[&root].contains(&sink);
    assert!(reached(None), "the premise: main reaches the sink");
    assert_eq!(reached(Some("return_input")), reached(None));
}
