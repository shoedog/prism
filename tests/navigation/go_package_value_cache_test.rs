//! The calls in the value of a package-level Go `var`, outside every literal, have the same caller
//! and the same targets without a cache, with a new one, from the CPG cache, from the call-edge
//! sidecar and after a partial rebuild.

use super::go_package_literal_cache_test::{
    navigation, review, said, sequence, Step, DO, GO, LIB, SERVE, T,
};

const USE: &str = "package p\n\nimport \"example/q\"\n\nvar t *T\n\n\
    var sum, rest = serve() + t.Go(), q.Do()\n";
const VALUE: &str = "<var sum, rest>";

fn steps() -> Vec<Step> {
    let step = |name, path, text: String, said| Step {
        name,
        edit: (path, text),
        said,
    };
    let use_go = |from: &str, to: &str| {
        assert!(USE.contains(from), "{from}");
        USE.replace(from, to)
    };
    let mut two = said("<var more>", &[SERVE]);
    two.extend(said(VALUE, &[DO, GO, SERVE]));
    vec![
        step(
            "the callee has another name",
            "lib.go",
            LIB.replace("serve", "other"),
            said(VALUE, &[DO, GO]),
        ),
        step(
            "the callee moves",
            "lib.go",
            LIB.replace("func serve", "\n\nfunc serve"),
            said(VALUE, &[DO, GO, "serve lib.go:7"]),
        ),
        step(
            "the method has another name",
            "t.go",
            T.replace("Go", "Went"),
            said(VALUE, &[DO, SERVE]),
        ),
        step(
            "the receiver has another type",
            "use.go",
            use_go("t *T", "t *q.T"),
            said(VALUE, &[DO, "Go q/q.go:5", SERVE]),
        ),
        step(
            "the variable has another name",
            "use.go",
            use_go("sum, rest", "total, rest"),
            said("<var total, rest>", &[DO, GO, SERVE]),
        ),
        step(
            "the variable moves",
            "use.go",
            use_go("var sum", "var first int\n\nvar sum"),
            said(VALUE, &[DO, GO, SERVE]),
        ),
        step(
            "a variable is added",
            "use.go",
            format!("{USE}\nvar more = serve()\n"),
            two,
        ),
        step(
            "one call goes",
            "use.go",
            use_go("serve() + t.Go()", "1"),
            said(VALUE, &[DO]),
        ),
        step(
            "all calls go",
            "use.go",
            "package p\n\nvar sum, rest = 1, 2\n".into(),
            vec![],
        ),
        step(
            "the value becomes a literal",
            "use.go",
            use_go(
                "sum, rest = serve() + t.Go(), q.Do()",
                "sum = func() int { return serve() + t.Go() + q.Do() }",
            ),
            said("<anon@7:11>", &[DO, GO, SERVE]),
        ),
        step(
            "the variable moves into a function",
            "use.go",
            format!(
                "{}\n\t_, _ = sum, rest\n}}\n",
                use_go("var sum", "func run() {\n\tvar sum")
            ),
            said("run", &[DO, GO, SERVE]),
        ),
        step(
            "the variable is gone",
            "use.go",
            "package p\n".into(),
            vec![],
        ),
    ]
}

fn value() -> Vec<Step> {
    sequence(USE, &said(VALUE, &[DO, GO, SERVE]), steps())
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    review(USE, &value());
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    navigation(USE, &value());
}
