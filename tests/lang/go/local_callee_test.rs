//! A written Go call on a local never names the package function that the local hides (#1088).

use super::call_answers::{program, vetted};

/// The hidden function, in a file beside the caller.
const HIDDEN: &str = "func helper(a, b int) int { return a + b }\n\nfunc other() {}\n\n\
    func T(a int) int { return a }\n\nfunc G[E any]() {}\n";

/// One form of a local each: the text before the call, then the call.
const LOCALS: &[(&str, &str)] = &[
    ("func param(helper func()) { ", "helper()"),
    ("func deferred(helper func()) { defer ", "helper()"),
    ("func started(helper func()) { go ", "helper()"),
    ("func captured(helper func()) { func() { ", "helper()"),
    ("func inner() { func(helper func()) { ", "helper()"),
    (
        "func result() (helper func()) { helper = other; ",
        "helper()",
    ),
    (
        "func literal() { helper := func(s string) {}; ",
        "helper(\"a\")",
    ),
    (
        "func variable() { var helper func(int); helper = func(n int) { ",
        "helper(n - 1)",
    ),
    (
        "func ranged(fs []func()) { for _, helper := range fs { ",
        "helper()",
    ),
    (
        "func tested() { if helper := mk(); helper != nil { ",
        "helper()",
    ),
    (
        "func switched() { switch helper := mk(); { default: ",
        "helper()",
    ),
    ("func looped() { for helper := mk(); ; { ", "helper()"),
    (
        "func typed(x any) { switch helper := x.(type) { case func(): ",
        "helper()",
    ),
    (
        "func received(ch chan func()) { select { case helper := <-ch: ",
        "helper()",
    ),
    ("func (helper Fn) Run() { ", "helper()"),
    (
        "func converted() int { type helper int; return int(",
        "helper(3)",
    ),
    ("func generic[T ~int](a int) T { return ", "T(a)"),
    ("func copied() { helper := other; ", "helper()"),
    ("func method(f Fn) { helper := f.Run; ", "helper()"),
    ("func block() { { helper := other; ", "helper()"),
    ("func after() { helper(1, 2); helper := other; ", "helper()"),
];

/// What closes the function of each form after its call.
const CLOSE: &[&str] = &[
    "",
    "",
    "",
    " }()",
    " }(other)",
    "; return",
    "",
    " }; helper(1)",
    " }",
    " }",
    " }",
    " }",
    " }",
    " }",
    "",
    ")",
    "",
    "",
    "",
    " }",
    "",
];

/// Calls of the function itself, each beside a local, or a label, of its name.
const VISIBLE: &[(&str, &str, &str)] = &[
    ("func plain() { ", "helper(1, 2)", " }"),
    (
        "func left() { { helper := other; helper() }; ",
        "helper(1, 2)",
        " }",
    ),
    (
        "func right() { helper := ",
        "helper(1, 2)",
        "; _ = helper }",
    ),
    (
        "func before() { ",
        "helper(1, 2)",
        "; helper := other; helper() }",
    ),
    (
        "func closed() { func(helper func()) {}(other); ",
        "helper(1, 2)",
        " }",
    ),
    (
        "func label() {\nhelper:\n\tfor { ",
        "helper(1, 2)",
        "; break helper }\n}",
    ),
];

fn caller() -> String {
    let mut out = String::from("type Fn func()\n\nfunc mk() func() { return other }\n\n");
    assert_eq!(LOCALS.len(), CLOSE.len());
    for ((before, call), close) in LOCALS.iter().zip(CLOSE) {
        out += &format!("{before}{call}{close} }}\n\n");
    }
    for (before, call, close) in VISIBLE {
        out += &format!("{before}{call}{close}\n\n");
    }
    out + "func instantiated() { G[int]() }\n\nfunc field(helper struct{ f func() }) { helper.f() }\n"
}

#[test]
fn a_local_hides_the_function_of_its_package() {
    let (a, b) = (caller(), format!("package a\n\n{HIDDEN}"));
    let both = format!("package a\n\n{a}\n{HIDDEN}");
    let a = format!("package a\n\n{a}");
    let line = 1 + both[..both.find("func helper(").unwrap()]
        .matches('\n')
        .count();
    // `G` stands this many lines below `helper`.
    let g = HIDDEN[..HIDDEN.find("func G").unwrap()]
        .matches('\n')
        .count();
    for (files, at, kind) in [
        (
            vec![("a/a.go", &a), ("a/b.go", &b)],
            "a/b.go:3".into(),
            "SamePackage",
        ),
        (
            vec![("a/a.go", &both)],
            format!("a/a.go:{line}"),
            "LocalDef",
        ),
    ] {
        let files: Vec<_> = files.iter().map(|(p, s)| (*p, s.as_str())).collect();
        let p = vetted(&files, &[""]);
        for (before, call) in LOCALS {
            let callee = &call[..call.find('(').unwrap()];
            let expected = format!("Source {callee} | drop UnknownName");
            assert_eq!(p.records("a/a.go", before, call), [expected], "{before}");
        }
        for (before, call, _) in VISIBLE {
            let expected = format!("Source helper | {at} {kind} Exact");
            assert_eq!(p.records("a/a.go", before, call), [expected], "{before}");
        }
        let generic = p.records("a/a.go", "func instantiated() { ", "G[int]()");
        let line = g + at.rsplit(':').next().unwrap().parse::<usize>().unwrap();
        let declared = format!("{}:{line}", at.split(':').next().unwrap());
        assert_eq!(generic, [format!("Source G | {declared} {kind} Exact")]);
        let field = p.records(
            "a/a.go",
            "func field(helper struct{ f func() }) { ",
            "helper.f()",
        );
        assert_eq!(field, ["Source f | drop ExternalReceiver"]);
    }
}

#[test]
fn one_declaration_per_build_is_hidden_too() {
    let p = vetted(
        &[
            (
                "a/a.go",
                "package a\n\nfunc f(helper func()) { helper() }\n\nfunc g() { helper() }\n",
            ),
            (
                "a/x.go",
                "//go:build special\n\npackage a\n\nfunc helper() {}\n",
            ),
            (
                "a/y.go",
                "//go:build !special\n\npackage a\n\nfunc helper() {}\n",
            ),
        ],
        &["", "special"],
    );
    let hidden = p.records("a/a.go", "func f(helper func()) { ", "helper()");
    assert_eq!(hidden, ["Source helper | drop UnknownName"]);
    let both = "Source helper | a/x.go:5 SamePackage NameOnly | a/y.go:5 SamePackage NameOnly";
    assert_eq!(p.records("a/a.go", "func g() { ", "helper()"), [both]);
}

/// The record of an indirect call has the span of the written one and names the value.
#[test]
fn the_record_of_the_value_stays() {
    let p = vetted(
        &[
            ("a/a.go", "package a\n\nfunc hof(helper func()) { helper() }\n\nfunc user() { hof(other) }\n\n\
                func alias() { run := other; run() }\n"),
            ("a/b.go", "package a\n\nfunc helper() {}\n\nfunc other() {}\n"),
        ],
        &[""],
    );
    assert_eq!(
        p.records("a/a.go", "func hof(helper func()) { ", "helper()"),
        [
            "IndirectResolution other | a/b.go:5 ParameterCallback Exact",
            "Source helper | drop UnknownName",
        ]
    );
    assert_eq!(
        p.records("a/a.go", "run := other; ", "run()"),
        [
            "IndirectResolution other | a/b.go:5 SamePackage Exact",
            "Source run | drop UnknownName",
        ]
    );
}

/// Known limits. Each is a wrong or a missing answer, pinned so that a change is seen.
#[test]
fn known_limits() {
    let b = (
        "a/b.go",
        "package a\n\nfunc helper() {}\n\nfunc other() {}\n",
    );
    // The value of the local is `other`. The scan for aliases skips a name that some function
    // has, so there is no record for it; before #1088 the call named `helper`, which is wrong.
    let p = vetted(
        &[
            (
                "a/a.go",
                "package a\n\nfunc f() { helper := other; helper() }\n",
            ),
            b,
        ],
        &[""],
    );
    let said = p.records("a/a.go", "helper := other; ", "helper()");
    assert_eq!(said, ["Source helper | drop UnknownName"]);
    // Go ends the field at the line end inside the comment, the parser does not. Such a file
    // has no answer about its locals, and the wrong function stays.
    let source = "package a\n\ntype S struct { f func() /*\n*/ T }\n\ntype T struct{}\n\n\
        func f(helper func()) { helper() }\n";
    let p = vetted(&[("a/a.go", source), b], &[""]);
    let wrong = ["Source helper | a/b.go:3 SamePackage Exact"];
    assert_eq!(
        p.records("a/a.go", "func f(helper func()) { ", "helper()"),
        wrong
    );
    // The same for a file that does not parse. Go refuses it, so no `go vet`.
    let source = "package a\n\nfunc f(helper func()) { helper() }\n\nfunc broken( {\n";
    let p = program(&[("a/a.go", source), b]);
    assert_eq!(
        p.records("a/a.go", "func f(helper func()) { ", "helper()"),
        wrong
    );
}

/// The value of a local is not looked up. A certain target needs a proof that the value is that
/// function, and the same name is none: `task(write).run()` calls `write` and `task(other).run()`
/// calls `other`, from the one line `write(x)`.
#[test]
fn a_local_that_holds_the_function_of_its_own_name_has_no_target() {
    let source = "package a\n\ntype task func(string)\n\n\
        func (write task) run() { write(\"x\") }\n\n\
        func use() { task(write).run(); task(other).run() }\n\n\
        func same() { write := write; write(\"y\") }\n";
    let b = "package a\n\nfunc write(s string) {}\n\nfunc other(s string) {}\n";
    let p = vetted(&[("a/a.go", source), ("a/b.go", b)], &[""]);
    let none = ["Source write | drop UnknownName"];
    let receiver = p.records("a/a.go", "func (write task) run() { ", "write(\"x\")");
    assert_eq!(receiver, none);
    let copy = p.records("a/a.go", "write := write; ", "write(\"y\")");
    assert_eq!(copy, none);
}
