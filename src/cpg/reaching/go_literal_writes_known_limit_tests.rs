//! Go A1 (#1089), review round 3 of #1099: the writes of an immediately invoked literal (and of a
//! literal that is never called) are treated like any other literal write. That is a disclosed cost:
//! a correct `exact` or `killed` label of such a write is weakened to `cfg_incomplete` (2 such labels
//! on the six pinned corpora). The `known_limit_in_place_*` rows pin today's weakened labels and turn
//! red when a certificate restores them. The `no_wrong_exact` rows are the shapes on which a
//! restoring rule gave a wrong `exact` or `killed` label: the unevaluated operand of `unsafe.Sizeof`,
//! a `recover` that skips the write, a `for` post clause that never runs, a `for` initializer that
//! runs before the condition reads, and a read inside a second writing literal. Here none of them
//! gets a wrong label. The programs are parsed, never executed.
use super::tests::go;
use super::*;
use crate::cpg::CodePropertyGraph;

const HEADER: &str = "package pkg\n\nimport \"unsafe\"\n\nvar pkgCb func()\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\nfunc c() bool { return true }\n\n";

const EXACT: Option<FlowConfidence> = Some(FlowConfidence::Exact);
const CI: Option<FlowConfidence> = Some(CFG_INCOMPLETE);

fn is_killed(label: Option<FlowConfidence>) -> bool {
    matches!(
        label,
        Some(FlowConfidence::NameOnly(FlowDoubt::Killed { .. }))
    )
}

/// The labels of the `x` edges from the first line holding `from` to the first line holding `to` in
/// `func f(ch chan int) { x := 1; <body> }`, for each of the `froms`.
fn labels_at(body: &str, froms: &[&str], to: &str) -> Vec<Option<FlowConfidence>> {
    let source = format!("{HEADER}func f(ch chan int) {{\n\tx := 1\n{body}\n}}\n");
    let line = |marker: &str| {
        source
            .lines()
            .position(|l| l.contains(marker))
            .unwrap_or_else(|| panic!("{marker} not in\n{source}"))
            + 1
    };
    let u = line(to);
    let files = BTreeMap::from([("pkg/a.go".to_owned(), go(&source))]);
    let graph = CodePropertyGraph::build(&files);
    froms
        .iter()
        .map(|from| {
            let d = line(from);
            graph
                .dfg
                .edges()
                .iter()
                .find(|e| e.from.path.to_string() == "x" && e.from.line == d && e.to.line == u)
                .and_then(|e| graph.dfg.label(e.from, e.to))
        })
        .collect()
}

/// An immediately invoked literal, unconditional and on interior lines, is a plain literal write:
/// the correct `killed` of `x := 1` and `exact` of `x = 2` are weakened (the truth matrix rows
/// `lit2IIFEUnconditional`, `lit2IIFEParenthesized`, `lit2AssignParenCommentInLiteral`).
#[test]
fn known_limit_in_place_immediately_invoked_literal_is_weakened() {
    for body in [
        "\tfunc() {\n\t\tx = 2\n\t}()\n\tuse(x)",
        "\t(func() {\n\t\tx = 2\n\t})()\n\tuse(x)",
        "\tfunc() {\n\t\tfunc() {\n\t\t\tx = 2\n\t\t}()\n\t}()\n\tuse(x)",
    ] {
        let got = labels_at(body, &["x := 1", "x = 2"], "use(x)");
        assert_eq!(got, vec![CI, CI], "{body}");
    }
}

/// A literal that is never called cannot write, and is not proved so: A1's label.
#[test]
fn known_limit_in_place_never_called_literal_is_weakened() {
    let got = labels_at(
        "\t_ = func() {\n\t\tx = 2\n\t}\n\tuse(x)",
        &["x := 1", "x = 2"],
        "use(x)",
    );
    assert_eq!(got, vec![CI, CI]);
}

/// Review round 3 of #1099, finding 1: shapes where a literal that is invoked in place does not
/// write where the CFG places the write. The reverted rule restored wrong labels on these.
#[test]
fn no_wrong_exact_on_an_in_place_literal_that_does_not_write_where_it_is_placed() {
    // (body, from the write, to the read): `x = 2` never reaches the read, `x := 1` always does.
    for (name, body, to) in [
        (
            "unsafe.Sizeof operand is not evaluated",
            "\t_ = unsafe.Sizeof(func() int {\n\t\tx = 2\n\t\treturn 0\n\t}())\n\tuse(x)",
            "use(x)",
        ),
        (
            "unsafe.Alignof operand is not evaluated",
            "\t_ = unsafe.Alignof(func() int {\n\t\tx = 2\n\t\treturn 0\n\t}())\n\tuse(x)",
            "use(x)",
        ),
        (
            "recover resumes the caller before the write",
            "\tfunc() {\n\t\tdefer func() { recover() }()\n\t\tpanic(1)\n\t\tx = 2\n\t}()\n\tuse(x)",
            "use(x)",
        ),
        (
            "for post clause that never runs",
            "\tfor i := 0; i < 3; func() {\n\t\tx = 2\n\t}() {\n\t\tuse(x)\n\t\tbreak\n\t}",
            "use(x)",
        ),
    ] {
        let got = labels_at(body, &["x := 1", "x = 2"], to);
        assert!(!is_killed(got[0]), "{name}: x := 1 killed: {got:?}");
        assert_ne!(got[1], EXACT, "{name}: x = 2 exact: {got:?}");
        assert_eq!(got, vec![CI, CI], "{name}: both edges present and weakened");
    }
}

/// A `for` initializer runs before the condition reads `x`: `x := 1` does not reach that read as
/// `exact`.
#[test]
fn no_wrong_exact_from_a_def_overwritten_by_a_for_initializer_literal() {
    let body =
        "\tfor i := func() int {\n\t\tx = 2\n\t\treturn 0\n\t}(); x < 3; i++ {\n\t\tbreak\n\t}";
    let got = labels_at(body, &["x := 1"], "x < 3");
    assert_ne!(got[0], EXACT, "{got:?}");
    assert_eq!(got, vec![CI], "the edge is present and weakened");
}

/// Review round 3 of #1099, finding 2: two writing literals in sequence, the second one reading `x`
/// after its own write. Neither `x := 1` nor the first literal's write reaches that read as `exact`
/// (the second literal's `x = 3` runs first).
#[test]
fn no_wrong_exact_at_a_read_inside_a_second_writing_literal() {
    let body = "\tfunc() {\n\t\tx = 2\n\t}()\n\tfunc() {\n\t\tx = 3\n\t\tuse(x)\n\t}()";
    let got = labels_at(body, &["x := 1", "x = 2"], "use(x)");
    assert!(
        got.iter().all(|l| *l != EXACT) && got.iter().all(Option::is_some),
        "no wrong exact at the read inside the second literal: {got:?}"
    );
}
