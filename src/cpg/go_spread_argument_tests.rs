//! Each proof and each refusal of a spread Go argument (#1223), `f(a, xs...)`, alone.

use super::go_argument_values_tests::{bound_in, Bound};
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;

/// The edges out of `run` of a full load of `files`.
fn bound(files: &[(&str, &str)]) -> Vec<Bound> {
    let dir = tempfile::tempdir().unwrap();
    for (path, source) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let repo = load_repo(dir.path()).unwrap();
    bound_in(NavigationIndex::build(&repo).cpg())
}

const GO_MOD: (&str, &str) = ("go.mod", "module example.com/a\n\ngo 1.22\n");
const KINDS: (&str, &str) = (
    "kinds/k.go",
    "package kinds\n\ntype List []string\n\nvar V []string\n\nfunc All(a int, p ...string) {\n\tprintln(p)\n}\n",
);
const TYPES: &str = "type T struct{}\n\ntype Names []string\n\ntype O struct{ l []string }\n\nfunc mk(l []string) []string {\n\treturn l\n}\n";

/// `run` has the parameters `params` and calls `call`; `callee` declares what it calls.
fn program(callee: &str, params: &str, call: &str) -> String {
    format!(
        "package a\n\nimport \"example.com/a/kinds\"\n\n{TYPES}\n{callee}\n\nfunc run({params}) {{\n\tprintln(kinds.V)\n\t{call}\n}}\n"
    )
}

fn run(callee: &str, params: &str, call: &str) -> Vec<Bound> {
    let source = program(callee, params, call);
    bound(&[GO_MOD, KINDS, ("a.go", &source)])
}

/// The edges into the callee, as (read, parameter).
fn into<'a>(edges: &'a [Bound], callee: &str) -> Vec<(&'a str, &'a str)> {
    edges
        .iter()
        .filter(|edge| edge.1 == callee)
        .map(|edge| (edge.0.as_str(), edge.2.as_str()))
        .collect()
}

const TO: &str = "func to(a int, opts ...string) {\n\tprintln(a, opts)\n}";

#[test]
fn a_spread_reaches_the_variadic_parameter() {
    let mut wrong = Vec::new();
    for (params, call, expected) in [
        ("l []string", "to(0, l...)", &[("l", "opts")][..]),
        ("l []string", "to(0, (l)...)", &[("l", "opts")]),
        ("o O", "to(0, o.l...)", &[("o", "opts"), ("o.l", "opts")]),
        ("l []string", "to(0, []string(l)...)", &[("l", "opts")]),
        ("l []string", "to(0, ([]string)(l)...)", &[("l", "opts")]),
        ("l []string", "to(0, Names(l)...)", &[("l", "opts")]),
        (
            "l []string",
            "to(0, []string(Names(l))...)",
            &[("l", "opts")],
        ),
        ("l []string", "to(0, kinds.List(l)...)", &[("l", "opts")]),
        (
            "o O",
            "to(0, Names(o.l)...)",
            &[("o", "opts"), ("o.l", "opts")],
        ),
    ] {
        let got = run(TO, params, call);
        if into(&got, "to") != expected {
            wrong.push(format!("{call}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_spread_that_is_no_value_or_not_at_the_variadic_slot_has_no_edge() {
    let mut wrong = Vec::new();
    for (params, call) in [
        ("l []string", "to(0, mk(l)...)"),
        ("l []string", "to(0, append(l, \"x\")...)"),
        ("l []string", "to(0, l[1:]...)"),
        ("l [][]string", "to(0, l[0]...)"),
        ("s string", "to(0, []string{s}...)"),
        ("p *[]string", "to(0, *p...)"),
        ("s string", "to(0, kinds.V...)"),
        ("l []string", "f := mk\n\tto(0, (f)(l)...)"),
        ("l []string", "to(0, Missing(l)...)"),
        // The spread is written one slot early, and one slot late.
        ("l []string", "to(l...)"),
        ("l []string", "to(0, 1, l...)"),
    ] {
        let got = run(TO, params, call);
        // `to(l...)` binds `a` without this rule too: only the variadic parameter is asked.
        if into(&got, "to").iter().any(|edge| edge.1 == "opts") {
            wrong.push(format!("{call}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_slot_counts_the_names_of_the_declaration() {
    for (callee, call, expected) in [
        (
            "func to(a, b int, opts ...string) {\n\tprintln(a, b, opts)\n}",
            "to(0, 1, l...)",
            &[("l", "opts")][..],
        ),
        (
            "func to(_, _ int, opts ...string) {\n\tprintln(opts)\n}",
            "to(0, 1, l...)",
            &[("l", "opts")],
        ),
        (
            "func to(opts ...string) {\n\tprintln(opts)\n}",
            "to(l...)",
            &[("l", "opts")],
        ),
        // The parameter is on another line than the function.
        (
            "func to(a int,\n\topts ...string) {\n\tprintln(a, opts)\n}",
            "to(0, l...)",
            &[("l", "opts")],
        ),
        // No name, or no definition: no parameter to reach.
        ("func to(int, ...string) {\n}", "to(0, l...)", &[]),
        ("func to(a int, _ ...string) {\n}", "to(0, l...)", &[]),
    ] {
        let got = run(callee, "l []string", call);
        assert_eq!(into(&got, "to"), expected, "{callee}: {got:?}");
    }
}

#[test]
fn a_method_takes_a_spread_only_when_its_receiver_is_a_value() {
    const BY: &str = "func (t T) by(a int, opts ...string) {\n\tprintln(a, opts)\n}";
    for call in ["t.by(0, l...)", "(&t).by(0, l...)"] {
        let got = run(BY, "t T, l []string", call);
        assert_eq!(into(&got, "by"), [("l", "opts")], "{call}: {got:?}");
    }
    // `T.by(t, l...)` writes the receiver first: the written slot 1 is no slot of `opts`.
    for call in ["T.by(t, l...)", "(*T).by(&t, l...)"] {
        let got = run(BY, "t T, l []string", call);
        assert!(!got.iter().any(|edge| edge.0 == "l"), "{call}: {got:?}");
    }
    let got = run(TO, "l []string", "kinds.All(0, l...)");
    assert_eq!(into(&got, "All"), [("l", "p")], "{got:?}");
}

#[test]
fn an_interface_method_gives_a_spread_edge_for_each_variadic_implementer() {
    let callee = "type I interface{ to(p ...string) }\n\ntype A struct{}\n\nfunc (A) to(p ...string) {\n\tprintln(p)\n}\n\ntype B struct{}\n\nfunc (B) to(q ...string) {\n\tprintln(q)\n}";
    let got = run(callee, "i I, l []string", "i.to(l...)");
    assert_eq!(into(&got, "to"), [("l", "p"), ("l", "q")], "{got:?}");
}

/// The line has the name twice: the second read feeds the variadic parameter alone.
#[test]
fn a_second_read_that_is_spread_has_one_edge() {
    let got = run(TO, "l []string", "to(len(l), l...)");
    assert_eq!(into(&got, "to"), [("l", "opts")], "{got:?}");
}

/// Go does not compile a spread to a fixed parameter; a method of the same name can be resolved
/// to one. Its second read on the line must not start to bind it.
/// Known limit, for a plain argument as for a spread one: the second read of a field path on a
/// line has no node of its own.
#[test]
fn a_field_read_twice_reaches_the_first_parameter_only() {
    let fixed = "func to(a []string, opts []string) {\n\tprintln(a, opts)\n}";
    let variadic = "func to(a []string, opts ...string) {\n\tprintln(a, opts)\n}";
    for (callee, call) in [(fixed, "to(o.l, o.l)"), (variadic, "to(o.l, o.l...)")] {
        let got = run(callee, "o O", call);
        let paths = into(&got, "to");
        assert!(paths.contains(&("o.l", "a")), "{call}: {got:?}");
        assert!(!paths.contains(&("o.l", "opts")), "{call}: {got:?}");
    }
}

#[test]
fn a_second_read_that_is_spread_does_not_reach_a_fixed_parameter() {
    let callee = "func to(a int, b []string) {\n\tprintln(a, b)\n}";
    for call in ["to(len(l), l...)", "to(len(l), []string(l)...)"] {
        let got = run(callee, "l []string", call);
        assert!(
            !got.iter().any(|edge| edge.1 == "to" && edge.2 == "b"),
            "{call}: {got:?}"
        );
    }
}

#[test]
fn a_package_variable_that_is_spread_is_read() {
    let got = run(
        &format!("var names []string\n\n{TO}"),
        "",
        "to(0, names...)",
    );
    assert_eq!(into(&got, "to"), [("names", "opts")], "{got:?}");
}
