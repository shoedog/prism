//! Bodies of C++ operators and of destructors outside of their class (#529) in the graph.

use super::cpp_member_call_tests::{change, facts, reached, session};
use crate::api::{nav_session, NavOptions};
use crate::reasoning::types::Reachability;

const CALLS: &str = "int f(int a) { return a; }\nstruct X {\n  X();\n  ~X();\n  int operator()(int k) { return f(k); }\n};\nX::~X() { f(1); }\n";

/// The certain targets of the two calls: with a rival in another file there are none.
#[test]
fn operator_bodies_match_cold_after_a_change() {
    for (path, without, with) in [
        ("b.cc", "", "int f(double a) { return 2; }\n"),
        ("h.h", "", "int f(double a);\n"),
        ("h.h", "", "#define f g\n"),
    ] {
        let files = |text| [("a.cc", CALLS), (path, text)];
        let (before, after) = change(&files(without), path, with);
        assert_eq!((before.len(), after.len()), (2, 0), "{with}: {before:?}");
        assert!(
            before.iter().all(|t| t.starts_with("\"a.cc\", 1)")),
            "{before:?}"
        );
        assert_eq!(
            change(&files(with), path, without),
            (after, before),
            "{with}"
        );
    }
}

/// The value goes through the call in `body` into `m`.
fn walk(body: &str) -> Reachability {
    let text = format!("void sink(int v) {{}}\nvoid m(int x) {{\n  sink(x);  // to\n}}\nstruct X {{\n  ~X();\n  void f();\n}};\n{body} {{\n  int input = 1;\n  int y = input;  // from\n  m(y);\n}}\n");
    reached(&session(&text, None).1, &text)
}

#[test]
fn operator_body_taint_witness() {
    for body in ["void X::f()", "X::~X()", "bool operator<(X a, X b)"] {
        assert_eq!(walk(body), Reachability::Reached, "{body}");
    }
}

#[test]
fn operator_bodies_survive_the_navigation_cache() {
    let cache = tempfile::tempdir().unwrap();
    let text = format!("{CALLS}int f(double a) {{ return 2; }}\n");
    let (dir, first) = session(&text, Some(cache.path()));
    let options = NavOptions {
        cache_dir: Some(cache.path().into()),
        ..Default::default()
    };
    let second = nav_session(&dir.path().join("w/r"), &options).unwrap();
    let found = facts(&second.index.cpg);
    assert_eq!(facts(&first.index.cpg), found);
    let calls = |end: &str| {
        found
            .iter()
            .filter(|f| f.starts_with("call") && f.ends_with(end))
            .count()
    };
    // Two calls with two possible targets each.
    assert_eq!((calls("NameOnly"), calls("Exact")), (4, 0));
}
