//! A call that stands directly in the value of a package-level `var` has a record. Its caller is
//! the variable, `var NAME`, and its target follows the rules of a declared function.

use super::call_answers::{vetted, Files, Program, LINUX, OTHER};
use std::collections::BTreeSet;

/// The callees, beside the file with the `var`.
const LIB: &str = "package p\n\ntype T struct{ N int }\n\nfunc (*T) Go() int { return 1 }\n\n\
    type H func() int\n\nfunc serve() int { return 1 }\n\nfunc newT() *T { return &T{} }\n\n\
    func two() (int, error) { return 1, nil }\n\n\
    func pick(body H, n int) int { return body() + n }\n\nfunc newH(n int) H { return nil }\n";

const SERVE: &[&str] = &["Source serve | lib.go:9 SamePackage Exact"];

/// The callers of the records of `callee` in `use.go`, one entry per record.
fn callers(program: &Program, callee: &str) -> Vec<String> {
    let sites = program.graph.calls.values().flatten();
    let mut callers: Vec<_> = sites
        .filter(|site| site.caller.file == "use.go" && site.callee_name == callee)
        .map(|site| site.caller.name.clone())
        .collect();
    callers.sort();
    callers
}

fn used(source: &str) -> Program {
    vetted(&[("lib.go", LIB), ("use.go", source)], &[""])
}

/// Every place of a call in a value, outside a literal.
#[test]
fn the_variable_is_the_caller_in_every_place_of_a_value() {
    for value in [
        "a = serve()",
        "a int = serve()",
        "a = (serve())",
        "a = -serve() + 1",
        "a = T{serve()}",
        "a = &T{N: serve()}",
        "a = []int{1, serve()}",
        "a = [...]int{3: serve()}",
        "a = map[string]int{\"a\": serve()}",
        "a = map[int]string{serve(): \"a\"}",
        "a = []T{{N: serve()}}",
        "a = map[string][]*T{\"a\": {{N: 1}, {N: serve()}}}",
        "a = newH(serve())",
        "a = newH(1 + newH(serve())())()",
        "a = int64(serve())",
        "a = []int{1, 2}[serve()]",
        "a = \"abc\"[serve():]",
        "a = any(serve()).(int)",
        "a = pick(func() int { return 2 }, serve())",
        "a = []H{func() int { return 2 }, newH(serve())}",
    ] {
        for source in [
            format!("package p\n\nvar {value}\n"),
            format!("package p\n\nvar (\n\t// A group.\n\tb = 1\n\t{value}\n)\n"),
        ] {
            let p = used(&source);
            assert_eq!(p.records("use.go", "", "serve()"), SERVE, "{source}");
            assert_eq!(callers(&p, "serve"), ["var a"], "{source}");
        }
    }
}

/// One declaration is one caller, with all its names. Each line of a group is its own.
#[test]
fn the_caller_is_named_after_its_variables() {
    let source = "package p\n\nvar a, err = two()\n\nvar b, c = serve(), 1\n\nvar (\n\
        \td = serve()\n\t_ = serve()\n\n\t_ = serve()\n\te = 1\n)\n";
    let p = used(source);
    assert_eq!(callers(&p, "two"), ["var a, err"]);
    let names = ["var _", "var _", "var b, c", "var d"];
    assert_eq!(callers(&p, "serve"), names);
    let lines = |name: &str| -> Vec<_> {
        let ids = p.graph.functions[name].iter();
        ids.map(|id| (id.file.as_str(), id.start_line, id.end_line))
            .collect()
    };
    assert_eq!(lines("var _"), [("use.go", 9, 9), ("use.go", 11, 11)]);
    assert_eq!(lines("var a, err"), [("use.go", 3, 3)]);
    assert!(!p.graph.functions.contains_key("var e"));
}

/// The call that takes a literal belongs to the variable, the calls in the literal to the literal.
#[test]
fn a_literal_keeps_its_own_calls() {
    let source = "package p\n\nvar a = pick(func() int {\n\treturn newT().Go()\n}, serve())\n\n\
        var b = func() int { return two2() }()\n\nfunc two2() int { return pick(nil, 2) }\n";
    let p = used(source);
    assert_eq!(callers(&p, "pick"), ["two2", "var a"]);
    assert_eq!(callers(&p, "serve"), ["var a"]);
    assert_eq!(callers(&p, "newT"), ["<anon@3:14>"]);
    assert_eq!(callers(&p, "Go"), ["<anon@3:14>"]);
    assert_eq!(callers(&p, "two2"), ["<anon@7:9>"]);
    let known: BTreeSet<_> = p.graph.functions.values().flatten().collect();
    assert!(p.graph.calls.keys().all(|caller| known.contains(caller)));
}

/// Nothing hides a function of the package here: not the variable itself or its neighbours, and
/// not a name of a literal in the same value.
#[test]
fn a_name_of_a_literal_hides_nothing_outside_it() {
    for (before, after) in [
        (
            "var a = pick(func() int { serve := 1; return serve }, ",
            ")",
        ),
        (
            "var a = pick(nil, ",
            " + pick(func() (serve int) { return }, 1))",
        ),
        (
            "var a = pick(func() int { var serve T; return serve.N }, ",
            ")",
        ),
        (
            "var f = func(serve int) int { return serve }\n\nvar a = ",
            "",
        ),
    ] {
        let source = format!("package p\n\n{before}serve(){after}\n");
        let p = used(&source);
        assert_eq!(p.records("use.go", "", "serve()"), SERVE, "{source}");
    }
    // The receiver is the variable of the package, not the parameter of the literal beside it.
    let source = "package p\n\nvar t *T\n\ntype U struct{}\n\nfunc (U) Go() int { return 2 }\n\n\
        var a = pick(func() int { t := U{}; return t.N() }, t.Go())\n\n\
        func (U) N() int { return 3 }\n";
    used(source).direct("use.go", "t.Go()", "T lib.go");
}

const Q: &str = "package q\n\ntype T struct{}\n\nfunc (*T) Go() int { return 1 }\n\n\
    func New() *T { return nil }\n\nfunc Do() int { return 1 }\n\nvar Pkg T\n";

#[test]
fn package_value_calls_resolve_to_the_expected_declarations() {
    let source = "package p\n\nimport \"example/q\"\n\nvar pkg T\n\nvar a = serve()\n\n\
        var b = q.Do()\n\nvar c = pkg.Go()\n\nvar d, err = two()\n\nvar (\n\tgrouped = newT()\n)\n";
    let p = vetted(&[("lib.go", LIB), ("q/q.go", Q), ("use.go", source)], &[""]);
    for (name, target_file, target_line) in [
        ("var a", "lib.go", 9),
        ("var b", "q/q.go", 9),
        ("var c", "lib.go", 5),
        ("var d, err", "lib.go", 13),
        ("var grouped", "lib.go", 11),
    ] {
        let [owner] = p
            .graph
            .functions
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default()
        else {
            panic!("expected one owner named {name}");
        };
        let sites = &p.graph.calls[owner];
        assert_eq!(sites.len(), 1, "{name}");
        let targets = p.graph.resolve_call_site(sites.first().unwrap());
        let [target] = targets.as_slice() else {
            panic!("expected one target for {name}: {targets:?}");
        };
        assert_eq!(
            (target.target.file.as_str(), target.target.start_line),
            (target_file, target_line),
            "{name}"
        );
        assert_eq!(
            target.confidence,
            prism::resolution::ResolutionConfidence::Exact,
            "{name}"
        );
    }
}

/// Every record of `use.go`: its text, then its targets or the reason why it has none.
fn all(source: &str) -> Vec<String> {
    let p = vetted(&[("lib.go", LIB), ("q/q.go", Q), ("use.go", source)], &[""]);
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

/// The same expression in a variable and in a declared function: the records are the same.
#[test]
fn a_variable_and_a_function_give_the_same_records() {
    let head = "package p\n\nimport \"example/q\"\n\nvar pkg T\n\nvar far q.T\n\nvar ts []*T\n\n\
        type G interface{ Go() int }\n\nvar some G\n\ntype D struct{ Run H; T *T }\n\nvar d D\n\n\
        func gen[V any](v V) V { return v }\n\nvar _ = q.Do\n\n";
    let mut certain = 0;
    for value in [
        "q.Do()",
        "q.New().Go()",
        "newT().Go()",
        "(&T{}).Go()",
        "(&q.T{}).Go()",
        "new(T).Go()",
        "pkg.Go()",
        "far.Go()",
        "q.Pkg.Go()",
        "ts[0].Go()",
        "some.Go()",
        "G(&pkg).Go()",
        "some.(*T).Go()",
        "d.Run()",
        "d.T.Go()",
        "D{}.T.Go()",
        "gen(1)",
        "gen[int](serve())",
        "(*T).Go(&pkg)",
        "len(ts) + cap(ts)",
        "[]byte(\"a\")",
        "map[string]func() int{\"a\": serve}[\"a\"]()",
    ] {
        let of = |text: String| all(&format!("{head}{text}\n"));
        let declared = of(format!("func f() {{ _ = {value} }}"));
        assert_eq!(of(format!("var a = {value}")), declared, "{value}");
        certain += declared.iter().filter(|r| r.contains("Exact")).count();
    }
    assert!(certain >= 10, "{certain}");
}

/// Go does not say which of two builds holds: the target is certain only in the file that
/// shares the caller's build.
#[test]
fn builds_are_kept_apart() {
    let one = |tag: &str| format!("{tag}package p\n\nfunc serve() int {{ return 1 }}\n");
    let value = "package p\n\nvar a = serve()\n";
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

/// A function of the same name in another package, and one that a test file adds to this one.
#[test]
fn the_package_of_the_file_decides() {
    let q = "package q\n\nfunc serve() int { return 2 }\n\nvar b = serve()\n";
    let value = "package p\n\nvar a = serve()\n";
    let test = "package p\n\nfunc helper() int { return 1 }\n\nvar c = helper() + serve()\n";
    let files: Files = &[
        ("lib.go", LIB),
        ("q/q.go", q),
        ("use.go", value),
        ("use_test.go", test),
    ];
    let p = vetted(files, &[""]);
    assert_eq!(p.records("use.go", "", "serve()"), SERVE);
    assert_eq!(p.records("use_test.go", "", "serve()"), SERVE);
    let own = ["Source serve | q/q.go:3 LocalDef Exact"];
    assert_eq!(p.records("q/q.go", "= ", "serve()"), own);
    let helper = ["Source helper | use_test.go:3 LocalDef Exact"];
    assert_eq!(p.records("use_test.go", "= ", "helper()"), helper);
}

/// A constant and a type run nothing, also inside a value.
#[test]
fn control_constants_and_types_call_nothing() {
    let source = "package p\n\nimport \"unsafe\"\n\nconst n = len(\"a\")\n\n\
        const (\n\tm = uint(n)\n\tk = unsafe.Sizeof(m)\n)\n\ntype A [len(\"abc\")]int\n\n\
        var a [len(\"ab\")]int\n\nvar b = [len(\"ab\")]int{}\n\nvar c, d int\n";
    let p = used(source);
    let own = |id: &&prism::call_graph::FunctionId| id.file == "use.go";
    assert_eq!(p.graph.functions.values().flatten().filter(own).count(), 0);
    assert_eq!(p.graph.calls.keys().filter(own).count(), 0);
}

/// A variable inside a function is no caller: its calls belong to the function.
#[test]
fn control_a_variable_of_a_function_is_no_caller() {
    let source = "package p\n\nfunc f() int {\n\tvar a = serve()\n\tvar b, _ = two()\n\
        \treturn a + b\n}\n";
    let p = used(source);
    assert_eq!(callers(&p, "serve"), ["f"]);
    assert_eq!(callers(&p, "two"), ["f"]);
}

/// The variables are callers only: `nav functions` and the review's parent functions read the
/// function table, and stay as they are.
#[test]
fn control_the_function_table_has_declared_functions_only() {
    let source = "package p\n\nvar a = serve()\n\nfunc serve() int { return 1 }\n";
    let parsed =
        prism::ast::ParsedFile::parse("p.go", source, prism::languages::Language::Go).unwrap();
    let names: Vec<_> = parsed.functions().iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, [Some("serve".to_string())]);
    assert!(parsed.enclosing_function(3).is_none());
}

/// Known limit: two values with the same name on the same line would be one caller. Only `_` can
/// stand twice, and `gofmt` never writes that. The second one has no record.
#[test]
fn known_limit_two_blank_variables_on_one_line() {
    for second in ["newT()", "[]*T{\n\tnewT(),\n}"] {
        let p = used(&format!("package p\n\nvar _ = serve(); var _ = {second}\n"));
        assert_eq!(callers(&p, "serve"), ["var _"]);
        assert_eq!(callers(&p, "newT"), [""; 0]);
    }
    let p = used("package p\n\nvar a = serve(); var b = newT()\n");
    assert_eq!(callers(&p, "serve"), ["var a"]);
    assert_eq!(callers(&p, "newT"), ["var b"]);
}

/// Known limit: a function that a value hands on, as an argument or in a field, is no target of
/// the call that runs it. One that a declared function hands on is.
#[test]
fn known_limit_a_function_that_a_value_hands_on_is_not_linked() {
    let run = "package p\n\nfunc a() int { return 1 }\n\ntype D struct{ Run H }\n\n\
        func start(d D) int { return d.Run() }\n";
    let linked = |line: &str| -> Vec<String> {
        let source = format!("package p\n\n{line}\n");
        let files = [("lib.go", LIB), ("run.go", run), ("use.go", &source)];
        let p = vetted(&files, &[""]);
        let sites = p.graph.calls.values().flatten();
        let mut callers: Vec<_> = sites
            .filter(|site| {
                let found = p.graph.resolve_call_site_full(site).resolved;
                found.iter().any(|hit| hit.target.name == "a")
            })
            .map(|site| site.caller.name.clone())
            .collect();
        callers.sort();
        callers
    };
    let handed = "pick(a, 1) + start(D{Run: a})";
    assert_eq!(
        linked(&format!("func f() {{ _ = {handed} }}")),
        ["pick", "start"]
    );
    assert_eq!(linked(&format!("var v = {handed}")), [""; 0]);
}
