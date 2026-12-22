//! Go A1 (#1089), review round 2 fold (`in_place`): a write in a literal that runs in place
//! (immediately invoked outside `go`/`defer`, not in a case header or a short-circuit operand), run
//! on every run of its creation statement, alone of its spelling in the literal and on an interior
//! line keeps the base's kill and labels; every other run-site mode and every other such write keep
//! A1's doubt. The rows of `a_write_that_runs_in_place_keeps_the_base_kill_and_exact` fail on the
//! A1 head before the fold; the other rows are their controls, each differing in one spelling.
//! The programs are parsed, never executed.
use super::tests::go;
use super::*;
use crate::cpg::CodePropertyGraph;

const HEADER: &str = "package pkg\n\nvar pkgCb func()\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\nfunc id(f func()) func() { return f }\nfunc c() bool { return true }\n\n";

/// The labels of `x@<x := 1> -> use(x)` and `x@<x = 2> -> use(x)` in `func f(ch chan int) { x := 1;
/// <body>; use(x) }`, `<body>` holding the one write `x = 2` on its own line.
fn labels(body: &str) -> (Option<FlowConfidence>, Option<FlowConfidence>) {
    let source = format!("{HEADER}func f(ch chan int) {{\n\tx := 1\n{body}\n\tuse(x)\n}}\n");
    let line = |marker: &str| source.lines().position(|l| l.contains(marker)).unwrap() + 1;
    let (d1, d2, u) = (line("x := 1"), line("x = 2"), line("use(x)"));
    let files = BTreeMap::from([("pkg/a.go".to_owned(), go(&source))]);
    let graph = CodePropertyGraph::build(&files);
    let label = |from: usize| {
        graph
            .dfg
            .edges()
            .iter()
            .find(|e| e.from.path.to_string() == "x" && e.from.line == from && e.to.line == u)
            .and_then(|e| graph.dfg.label(e.from, e.to))
    };
    (label(d1), label(d2))
}

const EXACT: Option<FlowConfidence> = Some(FlowConfidence::Exact);
const CI: Option<FlowConfidence> = Some(CFG_INCOMPLETE);

fn is_killed(label: Option<FlowConfidence>) -> bool {
    matches!(
        label,
        Some(FlowConfidence::NameOnly(FlowDoubt::Killed { .. }))
    )
}

#[test]
fn a_write_that_runs_in_place_keeps_the_base_kill_and_exact() {
    for body in [
        // `lit2IIFEUnconditional` and `lit2IIFEParenthesized`.
        "\tfunc() {\n\t\tx = 2\n\t}()",
        "\t(func() {\n\t\tx = 2\n\t})()",
        "\t((func() {\n\t\tx = 2\n\t}))()",
        // Nested: both literals run in place.
        "\tfunc() {\n\t\tfunc() {\n\t\t\tx = 2\n\t\t}()\n\t}()",
        // An immediately invoked argument of a deferred call runs at the `defer` statement.
        "\tdefer run(func() {\n\t\tx = 2\n\t}())",
        // Statements before the write that cannot skip it.
        "\tfunc() {\n\t\tuse(1)\n\t\tif c() {\n\t\t\tuse(2)\n\t\t}\n\t\tx = 2\n\t}()",
    ] {
        let (outer, literal) = labels(body);
        assert!(is_killed(outer), "{body}: {outer:?}");
        assert_eq!(literal, EXACT, "{body}");
    }
}

#[test]
fn every_other_run_site_keeps_the_a1_doubt() {
    for body in [
        // Under `go` or `defer`.
        "\tgo func() {\n\t\tx = 2\n\t}()",
        "\tdefer func() {\n\t\tx = 2\n\t}()",
        "\tdefer (func() {\n\t\tx = 2\n\t})()",
        // Passed as an argument (a synchronous callback is not modelled here).
        "\trun(func() {\n\t\tx = 2\n\t})",
        // Bound and called.
        "\tg := func() {\n\t\tx = 2\n\t}\n\tg()",
        // Stored, then called through a call result.
        "\tid(func() {\n\t\tx = 2\n\t})()",
        // Runs in place inside a literal that does not.
        "\tpkgCb = func() {\n\t\tfunc() {\n\t\t\tx = 2\n\t\t}()\n\t}\n\tpkgCb()",
        // A case header: run on entry to the `select`, placed on the case line.
        "\tselect {\n\tcase ch <- func() int {\n\t\tx = 2\n\t\treturn 0\n\t}():\n\tdefault:\n\t}",
    ] {
        assert_eq!(labels(body), (CI, CI), "{body}");
    }
}

/// A literal that runs in place, but whose write the one owner node it is placed on does not order:
/// the base's label is wrong (in brackets) and A1's doubt stays.
#[test]
fn a_write_in_place_that_the_placement_does_not_order_keeps_the_a1_doubt() {
    for (body, outer) in [
        // Conditional in the body (base: `killed`, but the write may not run).
        ("\tfunc() {\n\t\tif c() {\n\t\t\tx = 2\n\t\t}\n\t}()", true),
        // A `return` before the write (base: `killed`).
        (
            "\tfunc() {\n\t\tif c() {\n\t\t\treturn\n\t\t}\n\t\tx = 2\n\t}()",
            true,
        ),
        // The right operand of `&&` (base: `killed`).
        (
            "\tif c() && func() bool {\n\t\tx = 2\n\t\treturn true\n\t}() {\n\t}",
            true,
        ),
        // The literal's first and only line (placement may pick a statement sharing it).
        ("\tfunc() { x = 2 }()", true),
        // Two writes of the spelling in the literal, on one node (base: `exact` from `x = 2`).
        ("\tfunc() {\n\t\tx = 2\n\t\tx = 3\n\t}()", false),
        // The creation statement overwrites the literal's write (base: `exact` from `x = 2`).
        ("\tx = func() int {\n\t\tx = 2\n\t\treturn 3\n\t}()", false),
    ] {
        let (d1, d2) = labels(body);
        assert_eq!(if outer { d1 } else { d2 }, CI, "{body}");
    }
}

#[test]
fn a_never_called_literal_keeps_the_a1_doubt() {
    // Not modelled: a literal that is never called cannot write, but it is not proved here.
    assert_eq!(
        labels("\t_ = func() {\n\t\tx = 2\n\t}"),
        (CI, CI),
        "never called"
    );
}

/// The run-site test reads the literal node itself, so a parenthesized callee, a call under
/// `go`/`defer`, a case header and a short-circuit operand are told apart however they are spelled.
#[test]
fn runs_in_place_reads_the_call_around_the_literal() {
    let source = "package pkg\n\nfunc f(ch chan int) {\n\tfunc() {}()\n\t(func() {})()\n\tgo func() {}()\n\tdefer func() {}()\n\t_ = func() {}\n\tselect {\n\tcase ch <- func() int { return 0 }():\n\t}\n\t_ = c() || func() bool { return true }()\n\t_ = func() bool { return true }() || c()\n}\n";
    let parsed = go(source);
    let mut found = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "func_literal" {
            found.push((node.start_position().row + 1, in_place::runs_in_place(node)));
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    found.sort_unstable();
    assert_eq!(
        found,
        vec![
            (4, true),
            (5, true),
            (6, false),
            (7, false),
            (8, false),
            (10, false),
            (12, false),
            (13, true)
        ]
    );
}
