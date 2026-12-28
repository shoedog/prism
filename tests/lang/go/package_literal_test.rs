//! A call inside a function literal in the value of a package-level `var` has a record. Its
//! caller is the outermost literal, and its target follows the rules of a declared function.

use super::call_answers::{vetted, Files, Program, LINUX, OTHER};
use std::collections::BTreeSet;

/// The callees, beside the file with the `var`.
const LIB: &str = "package p\n\ntype H func()\n\ntype T struct{}\n\nfunc (*T) Go() {}\n\n\
    type C struct{ Run H }\n\nfunc serve() int { return 1 }\n\nfunc newT() *T { return &T{} }\n\n\
    func describe(name string, body func()) bool { body(); return name != \"\" }\n";

/// One place of a literal each: the text before the literal, then the text after it.
const PLACES: &[(&str, &str)] = &[
    ("var f = ", ""),
    ("var f H = ", ""),
    ("var c = &C{Run: ", "}"),
    ("var c = C{", "}"),
    ("var m = map[string]H{\"a\": ", "}"),
    ("var s = []H{", "}"),
    ("var s = []C{{Run: ", "}}"),
    ("var h = H(", ")"),
    ("var h = (", ")"),
    ("var _ = describe(\"a\", ", ")"),
    ("var a, b = 1, ", ""),
    ("var (\n\ta = 1\n\tf = ", "\n)"),
];

/// The one literal of `source`, as its caller is named: `<anon@line:column>`.
fn literal(source: &str) -> String {
    let at = source.find("func()").expect("a literal");
    let before = &source[..at];
    let line = before.matches('\n').count() + 1;
    let column = at - before.rfind('\n').map_or(0, |n| n + 1) + 1;
    format!("<anon@{line}:{column}>")
}

/// The callers of the records of `callee` in `file`, one entry per record.
fn callers(program: &Program, file: &str, callee: &str) -> Vec<String> {
    let sites = program.graph.calls.values().flatten();
    let mut callers: Vec<_> = sites
        .filter(|site| site.caller.file == file && site.callee_name == callee)
        .map(|site| site.caller.name.clone())
        .collect();
    callers.sort();
    callers
}

const SERVE: &[&str] = &["Source serve | lib.go:11 SamePackage Exact"];

#[test]
fn a_literal_is_the_caller_in_every_place_of_a_value() {
    for (before, after) in PLACES {
        let source = format!("package p\n\n{before}func() {{ serve() }}{after}\n");
        let p = vetted(&[("lib.go", LIB), ("use.go", &source)], &[""]);
        assert_eq!(p.records("use.go", "", "serve()"), SERVE, "{source}");
        assert_eq!(
            callers(&p, "use.go", "serve"),
            [literal(&source)],
            "{source}"
        );
    }
}

/// A Ginkgo file is one tree of literals: all its calls belong to the outermost one.
#[test]
fn a_nested_literal_belongs_to_the_outermost_one() {
    let source = "package p\n\nvar _ = describe(\"a\", func() {\n\tvar t *T\n\
        \tdescribe(\"b\", func() { t = newT() })\n\
        \tdescribe(\"c\", func() {\n\t\tgo func() { t.Go() }()\n\t\tdefer serve()\n\t})\n})\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let owner = "<anon@3:23>".to_string();
    let describe = [owner.as_str(), &owner, "<var _>"];
    assert_eq!(callers(&p, "use.go", "describe"), describe);
    for callee in ["newT", "Go", "serve"] {
        assert_eq!(callers(&p, "use.go", callee), [owner.as_str()], "{callee}");
    }
    p.direct("use.go", "t.Go()", "T lib.go");
    assert_eq!(p.records("use.go", "defer ", "serve()"), SERVE);
    let id = p.graph.functions[&owner].clone();
    let [id] = id.as_slice() else {
        panic!("{id:?}")
    };
    let place = (id.file.as_str(), id.start_line, id.end_line);
    assert_eq!(place, ("use.go", 3, 10));
}

#[test]
fn two_literals_on_one_line_are_two_callers() {
    let source = "package p\n\nvar s = []H{func() { serve() }, func() { serve(); newT() }}\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let both = ["<anon@3:13>", "<anon@3:33>"];
    assert_eq!(callers(&p, "use.go", "serve"), both);
    assert_eq!(callers(&p, "use.go", "newT"), both[1..]);
}

/// The caller of each record is in the inventory, so an edge has both ends.
#[test]
fn every_caller_is_a_function_of_the_graph() {
    let source = "package p\n\nvar c = &C{Run: func() { serve() }}\n\nvar empty = func() {}\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let known: BTreeSet<_> = p.graph.functions.values().flatten().collect();
    assert!(p.graph.calls.keys().all(|caller| known.contains(caller)));
    assert_eq!(p.graph.functions["<anon@5:13>"].len(), 1);
}

#[test]
fn a_receiver_is_typed_as_in_a_function() {
    let q = "package q\n\ntype T struct{}\n\nfunc (*T) Go() {}\n\n\
        func New() *T { return nil }\n\nfunc Do() {}\n";
    let q: (&str, &str) = ("q/q.go", q);
    for (signature, body, target) in [
        ("(t *T)", "t.Go()", "T lib.go"),
        ("(t *q.T)", "t.Go()", "T q/q.go"),
        ("()", "var t T; t.Go()", "T lib.go"),
        ("()", "t := newT(); t.Go()", "T lib.go"),
        ("()", "t := q.New(); t.Go()", "T q/q.go"),
        ("() (t *T)", "t.Go(); return nil", "T lib.go"),
        ("()", "pkg.Go()", "T lib.go"),
        ("(t *q.T)", "func(t *T) { t.Go() }(nil)", "T lib.go"),
        ("(t *q.T)", "{ t := newT(); t.Go() }", "T lib.go"),
    ] {
        let source = format!(
            "package p\n\nimport \"example/q\"\n\nvar _ = q.Do\n\nvar pkg T\n\n\
             var f = func{signature} {{ {body} }}\n"
        );
        let p = vetted(&[("lib.go", LIB), q, ("use.go", &source)], &[""]);
        let at = body.find(".Go()").unwrap();
        let from = body[..at].rfind([' ', '{', ';']).map_or(0, |n| n + 1);
        let to = body[at..].find(')').unwrap() + at + 1;
        p.direct("use.go", &body[from..to], target);
    }
    let source = "package p\n\nimport \"example/q\"\n\nvar f = func() { q.Do() }\n";
    let p = vetted(&[q, ("use.go", source)], &[""]);
    let imported = ["Source Do | q/q.go:9 ImportQualified Exact"];
    assert_eq!(p.records("use.go", "", "q.Do()"), imported);
}

/// A name that is bound inside the literal is not the function of the package.
#[test]
fn a_name_of_the_literal_hides_the_function() {
    for (signature, before, after) in [
        ("(serve func() int)", "", ""),
        ("() (serve func() int)", "", "; return"),
        ("()", "serve := func() int { return 2 }; ", ""),
        ("()", "var serve func() int; ", ""),
        ("(fs []func() int)", "for _, serve := range fs { ", " }"),
        ("()", "func(serve func() int) { ", " }(nil)"),
    ] {
        let source = format!("package p\n\nvar f = func{signature} {{ {before}serve(){after} }}\n");
        let p = vetted(&[("lib.go", LIB), ("use.go", &source)], &[""]);
        let hidden = ["Source serve | drop UnknownName"];
        assert_eq!(p.records("use.go", before, "serve()"), hidden, "{source}");
    }
}

/// Every record of `use.go`: its text, then its targets or the reason why it has none.
fn all(source: &str) -> Vec<String> {
    let q = "package q\n\ntype T struct{}\n\nfunc (*T) Go() {}\n\nfunc (*T) Other() {}\n\n\
        func New() (*T, error) { return nil, nil }\n\nfunc Do() {}\n";
    let p = vetted(&[("lib.go", LIB), ("q/q.go", q), ("use.go", source)], &[""]);
    let sites = p.graph.calls.values().flatten();
    let mut said: Vec<_> = sites
        .filter(|site| site.caller.file == "use.go")
        .map(|site| {
            let outcome = p.graph.resolve_call_site_full(site);
            let targets: Vec<_> = (outcome.resolved.iter())
                .map(|hit| {
                    let (id, kind, grade) = (hit.target, hit.kind, hit.confidence);
                    format!("{}:{} {kind:?} {grade:?}", id.file, id.start_line)
                })
                .collect();
            let text = &source[site.start_byte..site.end_byte];
            format!("{text} {targets:?} {:?}", outcome.drop)
        })
        .collect();
    said.sort();
    said
}

/// The same body in a literal and in a declared function: the records are the same.
#[test]
fn a_literal_and_a_function_give_the_same_records() {
    for (signature, body) in [
        ("()", "type T = q.T; var t T; t.Other()"),
        ("()", "type T struct{ q.T }; var t T; t.Go()"),
        ("()", "t, err := q.New(); if err == nil { t.Other() }"),
        ("(x any)", "if t, ok := x.(*T); ok { t.Go() }"),
        (
            "(x any)",
            "switch t := x.(type) { case *T: t.Go(); case *q.T: t.Other() }",
        ),
        ("(ts []*T)", "for _, t := range ts { t.Go() }; ts[0].Go()"),
        ("(ts ...*T)", "for _, t := range ts { t.Go() }"),
        ("(c C)", "c.Run(); newT().Go(); println(len(\"a\"))"),
        ("(i interface{ Go() })", "i.Go()"),
        ("(q *T)", "q.Go()"),
        (
            "(n int) (m int)",
            "m = serve() + n; defer func() { m = serve() }(); return",
        ),
        (
            "()",
            "describe(\"a\", func() { describe(\"b\", func() { serve() }) })",
        ),
    ] {
        let of = |head: &str| {
            all(&format!(
                "package p\n\nimport \"example/q\"\n\nvar _ = q.Do\n\n{head}{signature} {{ {body} }}\n"
            ))
        };
        let declared = of("func f");
        assert!(!declared.is_empty(), "{body}");
        assert_eq!(of("var f = func"), declared, "{signature} {body}");
    }
}

/// The literal of one variable binds nothing in the literal of the next one.
#[test]
fn a_name_of_another_literal_hides_nothing() {
    let source = "package p\n\nvar a = func(serve func()) { serve() }\n\n\
        var b = func(t int) { if t > 0 { serve() } }\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    assert_eq!(p.records("use.go", "if t > 0 { ", "serve()"), SERVE);
    let hidden = ["Source serve | drop UnknownName"];
    assert_eq!(p.records("use.go", "func()) { ", "serve()"), hidden);
}

/// Go does not say which of two builds holds: the target is certain only in the file that
/// shares the caller's build.
#[test]
fn builds_are_kept_apart() {
    let one = |tag: &str| format!("{tag}package p\n\nfunc serve() {{}}\n");
    let value = "package p\n\nvar f = func() { serve() }\n";
    let (linux, other) = (one(LINUX), one(OTHER));
    let tagged = format!("{LINUX}{value}");
    let files: Files = &[("a.go", &linux), ("b.go", &other), ("use.go", &tagged)];
    let p = vetted(files, &[""]);
    let certain = ["Source serve | a.go:5 SamePackage Exact"];
    assert_eq!(p.records("use.go", "", "serve()"), certain);
    let files: Files = &[("a.go", &linux), ("b.go", &other), ("use.go", value)];
    let p = vetted(files, &[""]);
    let possible = ["Source serve | a.go:5 SamePackage NameOnly | b.go:5 SamePackage NameOnly"];
    assert_eq!(p.records("use.go", "", "serve()"), possible);
}

/// A literal inside a function has no owner of its own, also in a function of the same file.
#[test]
fn control_a_literal_inside_a_function_belongs_to_the_function() {
    let source = "package p\n\nfunc f() { g := func() { serve() }; g() }\n\n\
        func (*T) M() { describe(\"a\", func() { newT() }) }\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    assert_eq!(callers(&p, "use.go", "serve"), ["f"]);
    assert_eq!(callers(&p, "use.go", "newT"), ["M"]);
    let anonymous = |name: &&String| name.starts_with('<');
    assert_eq!(p.graph.functions.keys().filter(anonymous).count(), 0);
}

/// The literals are callers only: `nav functions` and the review's parent functions read the
/// function table, and stay as they are.
#[test]
fn control_the_function_table_has_declared_functions_only() {
    let source = "package p\n\nvar f = func() { serve() }\n\nfunc serve() {}\n";
    let parsed =
        prism::ast::ParsedFile::parse("p.go", source, prism::languages::Language::Go).unwrap();
    let names: Vec<_> = parsed.functions().iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, [Some("serve".to_string())]);
    assert!(parsed.enclosing_function(3).is_none());
}

/// A call that stands in the value itself belongs to the variable (`package_value_test.rs`).
#[test]
fn a_call_outside_a_literal_belongs_to_the_variable() {
    let source = "package p\n\nvar a = serve()\n\nvar _ = describe(\"a\", func() { newT() })\n\n\
        var t = func() *T { return newT() }()\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    assert_eq!(callers(&p, "use.go", "serve"), ["<var a>"]);
    assert_eq!(callers(&p, "use.go", "describe"), ["<var _>"]);
    let literals = ["<anon@5:23>", "<anon@7:9>"];
    assert_eq!(callers(&p, "use.go", "newT"), literals);
}

/// Known limit: a local that holds a function is followed in a declared function only.
#[test]
fn known_limit_a_copy_of_a_function_is_not_followed() {
    let certain = "lib.go:11 SamePackage Exact";
    let of = |head: &str| {
        let body = "{ run := serve; run() }";
        let said = all(&format!(
            "package p\n\nimport \"example/q\"\n\nvar _ = q.Do\n\n{head} {body}\n"
        ));
        said.iter()
            .filter(|record| record.contains(certain))
            .count()
    };
    assert_eq!((of("func f()"), of("var f = func()")), (1, 0));
}

/// A literal in a type never runs: the length of an array is a constant.
#[test]
fn a_literal_in_a_type_is_no_caller() {
    let source = "package p\n\nvar x [len([1]struct{ f func() }{{f: func() { serve() }}})]byte\n\n\
        var y = [1]H{func() { newT() }}\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    assert_eq!(callers(&p, "use.go", "serve"), [""; 0]);
    assert_eq!(callers(&p, "use.go", "newT"), ["<anon@5:14>"]);
}

/// Known limit: a function that is put into a field inside a literal is no possible target of a
/// call of that field. A declared function's is.
#[test]
fn known_limit_a_function_registered_in_a_literal_is_not_read() {
    let of = |head: &str| {
        let source = format!(
            "package p\n\ntype D struct{{ Run func() }}\n\nfunc a() {{}}\n\n\
             {head} {{\n\td := D{{Run: a}}\n\td.Run()\n}}\n"
        );
        vetted(&[("lib.go", LIB), ("use.go", &source)], &[""]).records("use.go", "", "d.Run()")
    };
    let read = |records: Vec<String>| records.iter().any(|r| r.contains("use.go:5"));
    assert!(read(of("func f()")));
    assert!(!read(of("var f = func()")));
}

/// Known limit, the same for a declared function: in a file whose list boundaries are not proven
/// (#1088), here by a comment over two lines between two fields, a parameter does not hide the
/// function of the package.
#[test]
fn known_limit_a_file_without_proven_boundaries_hides_nothing() {
    let of = |head: &str, fields: &str| {
        let source = format!(
            "package p\n\ntype D struct {{\n\tf func() {fields} T\n}}\n\n\
             {head}(serve func()) {{ serve() }}\n"
        );
        vetted(&[("lib.go", LIB), ("use.go", &source)], &[""]).records("use.go", "", "serve()")
    };
    for head in ["func f", "var f = func"] {
        assert_eq!(of(head, "/*\n*/"), SERVE, "{head}");
        assert_ne!(of(head, ";"), SERVE, "{head}");
    }
}
