//! `nav callers` of a function that is handed on: the place that registers it, and its field.

use super::call_answers::{vetted, Files, LINUX, OTHER};
use prism::navigation::{queries, render, NavigationIndex, NavigationSession};
use std::sync::Arc;

const LIB: &str = "package p\n\ntype F func()\n\n\
    type C struct {\n\tRun F\n\tN int\n\tNext *C\n\tAny any\n}\n\n\
    type G[T any] struct{ Run func(T) }\n\ntype M map[string]F\n\ntype L []C\n\n\
    const Key, key = \"k\", \"l\"\n\nfunc serve() {}\n\nfunc count(int) {}\n\nfunc same[T any](v T) T { return v }\n";
const Q: &str = "package q\n\ntype C struct{ Run func() }\n\nfunc Serve() {}\n\nfunc serve() {}\n";

fn session(files: Files) -> NavigationSession {
    vetted(files, &[""]);
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    for (path, source) in files {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let repo = Arc::new(prism::repo_loader::load_repo(root.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    NavigationSession { repo, index }
}

/// The rows of `name` in `file`, without the words that all of them have.
fn rows(session: &NavigationSession, name: &str, file: &str) -> Vec<String> {
    let found = queries::callers(session, Some(name), Some(file), None, 1).unwrap();
    let text = render::render(&found, "text");
    let mut rows: Vec<_> = text
        .lines()
        .filter(|line| line.contains(" @ line "))
        .map(|line| line.trim().replace("registered by ", ""))
        .collect();
    rows.sort();
    rows
}

const IMPORTS: [(&str, &str); 3] = [
    ("q.", "example/q"),
    ("flag.", "flag"),
    ("template.", "text/template"),
];

/// `source` as `use.go`, with an import of each package that it names.
fn used(source: &str) -> NavigationSession {
    let mut text = String::from("package p\n\n");
    for (name, import) in IMPORTS {
        if source.contains(name) {
            text.push_str(&format!("import \"{import}\"\n\n"));
        }
    }
    text.push_str(source);
    session(&[("lib.go", LIB), ("q/q.go", Q), ("use.go", &text)])
}

/// The rows of `serve`, or of `q.Serve` if `source` names that one, without the line.
fn said(source: &str) -> Vec<String> {
    let session = used(source);
    let (name, file) = if source.contains("q.Serve") {
        ("Serve", "q/q.go")
    } else if source.contains("count") {
        ("count", "lib.go")
    } else {
        ("serve", "lib.go")
    };
    let rows = rows(&session, name, file).into_iter();
    rows.map(|row| {
        let (by, rest) = row.split_once(" @ line ").unwrap();
        let field = rest.split_once(", ").map(|(_, field)| format!(" {field}"));
        format!("{by}{}", field.unwrap_or_default())
    })
    .collect()
}

/// Values of `c` that hand on `serve`, and whether they do so in the field `Run`.
const FORMS: &[(&str, bool)] = &[
    ("C{Run: serve}", true),
    ("&C{N: 1, Next: &C{Run: serve}}", true),
    ("C{Run: (serve)}", true),
    ("[]C{{N: 1}, {Run: serve}}", true),
    ("[]*C{{Run: serve}}", true),
    ("[...]C{1: {Run: serve}}", true),
    ("[2]C{{Run: serve}}", true),
    ("map[string]C{\"a\": {Run: serve}}", true),
    ("map[string][]*C{\"a\": {{N: 1}, {Run: serve}}}", true),
    ("struct{ Run F }{Run: serve}", true),
    ("[]struct{ Run F }{{Run: serve}}", true),
    ("q.C{Run: serve}", true),
    ("[]q.C{{Run: serve}}", true),
    ("&flag.FlagSet{Usage: serve}", true),
    ("G[int]{Run: count}", true),
    ("[]G[int]{{Run: count}}", true),
    ("C{serve, 1, nil, nil}", false),
    ("[]F{nil, serve}", false),
    ("[...]F{1: serve}", false),
    ("map[string]F{\"a\": serve}", false),
    ("map[string]F{Key: serve}", false),
    ("map[string]map[string]F{\"a\": {Key: serve}}", false),
    ("M{Key: serve}", false),
    ("[]M{{Key: serve}}", false),
    ("L{{Run: serve}}", false),
    ("template.FuncMap{key: serve}", false),
    ("any(F(serve))", false),
    ("same[F](serve)", false),
    ("(func())(serve)", false),
    ("[]any{1, same(C{N: 1}), F(serve)}", false),
];

fn expected(registrar: &str, value: &str, field: bool) -> [String; 1] {
    let name = if value.contains("Usage") {
        "Usage"
    } else {
        "Run"
    };
    let field = if field {
        format!(" field {name}")
    } else {
        String::new()
    };
    [format!("{registrar}{field}")]
}

/// Each form in the value of a package-level `var`, with a function of the package and with one of
/// another package; the variable is the registrar.
#[test]
fn a_package_value_registers_in_every_form() {
    for &(value, field) in FORMS {
        let want = expected("var c", value, field);
        assert_eq!(said(&format!("var c = {value}\n")), want, "{value}");
        assert_eq!(
            said(&format!("var (\n\ta = 1\n\n\tc = {value}\n)\n")),
            want,
            "{value}"
        );
        if !value.contains("count") {
            let other = value.replace("serve", "q.Serve");
            assert_eq!(said(&format!("var c = {other}\n")), want, "{other}");
        }
    }
}

/// The same forms in a declared function, and in a function literal of a value.
#[test]
fn a_function_registers_in_every_form() {
    for &(value, field) in FORMS {
        for value in [value.to_string(), value.replace("serve", "q.Serve")] {
            let source = format!("func f() {{\n\tc := {value}\n\t_ = c\n}}\n");
            assert_eq!(said(&source), expected("f", &value, field), "{source}");
            let source = format!("var a = func() {{\n\tc := {value}\n\t_ = c\n}}\n");
            let imports = IMPORTS.iter().filter(|(name, _)| value.contains(name));
            let line = 3 + 2 * imports.count();
            let literal = format!("<anon@{line}:9>");
            assert_eq!(said(&source), expected(&literal, &value, field), "{source}");
        }
    }
}

/// The whole value: the variable names what it holds.
#[test]
fn a_variable_registers_the_function_it_holds() {
    for (source, registrar) in [
        ("var c = serve\n", "var c"),
        ("var c F = serve\n", "var c"),
        ("var c = (serve)\n", "var c"),
        ("var c, d = 1, serve\n", "var c, d"),
        ("var c = q.Serve\n", "var c"),
    ] {
        assert_eq!(said(source), [registrar], "{source}");
    }
}

/// A value that calls and registers has a row of each kind, and each literal its own.
#[test]
fn a_registration_beside_calls_and_literals() {
    let s = used(
        "var c, d = C{Run: serve}, same(1)\n\nvar e = []F{serve, func() { serve() }, func() {\n\
         \tg := C{Run: serve}\n\tg.Run = serve\n}}\n\nvar h = same[F](serve)\n\nvar i = C{Run: serve, Any: serve}\n",
    );
    let want = [
        "<anon@5:40> @ line 6, field Run",
        "<anon@5:40> @ line 7, field Run",
        "called by <anon@5:20> @ line 5",
        "var c, d @ line 3, field Run",
        "var e @ line 5",
        "var h @ line 10",
        "var i @ line 12, field Any",
        "var i @ line 12, field Run",
    ];
    assert_eq!(rows(&s, "serve", "lib.go"), want);
}

/// A name that is no function of the package here, and a function that is read, not handed on.
#[test]
fn control_no_row_without_a_function_that_is_handed_on() {
    for source in [
        // No function.
        "var c = C{Run: nil}\n",
        "var c = C{N: same(1)}\n",
        "type T struct{}\n\nfunc (T) serve() {}\n\nvar t T\n\nvar c = C{Run: t.serve}\n",
        "type T struct{ serve F }\n\nvar t T\n\nvar c = C{Run: t.serve}\n\nvar d = []F{t.serve}\n",
        "type T struct{ serve F }\n\nvar c = T{serve: nil}\n",
        // A local hides it.
        "var c = func(serve F) { _ = C{Run: serve} }\n",
        "var c = func(serve F) { _ = []F{serve} }\n",
        "var c = func() []C {\n\tserve := F(nil)\n\treturn []C{{Run: serve}}\n}\n",
        "func f(serve F) []C { return []C{{Run: serve}} }\n",
        "func f(serve F) map[string]F { return map[string]F{\"a\": serve} }\n",
        // Read, but in no place that hands it on.
        "var c = F(nil) == nil || any(1) == nil\n",
        "var c = len(\"serve\")\n",
    ] {
        assert_eq!(said(source), [""; 0], "{source}");
    }
}

/// The qualifier is an import only where no local has its name.
#[test]
fn control_a_local_hides_the_package() {
    for source in [
        "type T struct{ Serve F }\n\nfunc f(q T) []F { return []F{q.Serve} }\n\nvar _ q.C\n",
        "type T struct{ Serve F }\n\nvar c = func(q T) []F { return []F{q.Serve} }\n\nvar _ q.C\n",
    ] {
        assert_eq!(said(source), [""; 0], "{source}");
    }
}

/// The package that the import binds, not one whose directory has the name, and not the caller's.
#[test]
fn a_qualified_name_is_read_by_its_import() {
    let s = session(&[
        ("lib.go", "package p\n\nfunc Serve() {}\n"),
        ("q/q.go", Q),
        (
            "x/q/q.go",
            "package other\n\nfunc Serve() {}\n\nfunc serve() {}\n",
        ),
        (
            "use.go",
            "package p\n\nimport q \"example/x/q\"\n\nvar c = q.Serve\n",
        ),
        (
            "use2.go",
            "package p\n\nimport \"example/q\"\n\nvar d = q.Serve\n",
        ),
    ]);
    assert_eq!(rows(&s, "Serve", "lib.go"), [""; 0]);
    assert_eq!(rows(&s, "Serve", "q/q.go"), ["var d @ line 5"]);
    assert_eq!(rows(&s, "Serve", "x/q/q.go"), ["var c @ line 5"]);
}

/// Files of a test and of a build: each value names the function that it is compiled with.
#[test]
fn a_test_and_a_build_have_their_own_function() {
    let value = "\n\nvar c = []C{{Run: serve}}\n";
    let s = session(&[
        ("lib.go", "package p\n\ntype C struct{ Run func() }\n"),
        ("use.go", &format!("package p{value}")),
        (
            "a.go",
            &format!("{LINUX}package p\n\nfunc serve() {{}}\n\nvar l = []C{{{{Run: serve}}}}\n"),
        ),
        (
            "b.go",
            &format!("{OTHER}package p\n\nfunc serve() {{}}\n\nvar o = []C{{{{Run: serve}}}}\n"),
        ),
        (
            "x_test.go",
            &format!("package p_test\n\ntype C struct{{ Run func() }}\n\nfunc serve() {{}}{value}"),
        ),
        (
            "y_test.go",
            "package p\n\nfunc help() {}\n\nvar h = C{Run: help}\n",
        ),
    ]);
    assert_eq!(
        rows(&s, "serve", "x_test.go"),
        ["var c @ line 7, field Run"]
    );
    assert_eq!(rows(&s, "help", "y_test.go"), ["var h @ line 5, field Run"]);
    // Known limit: `use.go` is compiled with either, and gives no row, in a function neither.
    assert_eq!(rows(&s, "serve", "a.go"), ["var l @ line 7, field Run"]);
    assert_eq!(rows(&s, "serve", "b.go"), ["var o @ line 7, field Run"]);
}

/// Known limit: whether a type of another module is a map is not known. An exported constant as its
/// key is taken for a field.
#[test]
fn known_limit_a_map_type_of_another_module() {
    let value = "var c = template.FuncMap{Key: serve}\n";
    assert_eq!(said(value), ["var c field Key"]);
}

/// Known limit: `return serve`, a local (`g := serve`), an assignment of a function of another
/// package, a method value and an instantiated function (`count[int]`) give no row.
#[test]
fn known_limit_places_without_a_row() {
    for source in [
        "func f() F { return serve }\n",
        "func f() {\n\tg := serve\n\t_ = g\n}\n",
        "var g F\n\nfunc f() { g = serve }\n",
        "func f(c *C) { c.Run = q.Serve }\n",
        "var c = []func(int) int{same[int]}\n",
    ] {
        assert_eq!(said(source), [""; 0], "{source}");
    }
}

/// No new row is a target of a call: only `C{Run: serve}` and `c.Run = serve` in a declared
/// function are, as before.
#[test]
fn a_new_row_feeds_no_call() {
    let call = "\nfunc start(c C) { c.Run() }\n";
    let targets = |source: &str| -> usize {
        let source = format!("package p\n\nimport \"example/q\"\n\nvar _ q.C\n\n{source}{call}");
        let p = vetted(
            &[("lib.go", LIB), ("q/q.go", Q), ("use.go", &source)],
            &[""],
        );
        let sites = p.graph.calls.values().flatten();
        let start = sites.filter(|site| site.caller.name == "start");
        start
            .map(|site| p.graph.resolve_call_site_full(site).resolved.len())
            .sum()
    };
    assert_eq!(targets("func f() { _ = C{Run: serve} }\n"), 1);
    for source in [
        "var c = C{Run: serve}\n",
        "var c = []C{{Run: serve}}\n",
        "var c = func() { _ = C{Run: serve} }\n",
        "func f() { _ = []C{{Run: serve}} }\n",
        "func f() { _ = map[string]C{\"a\": {Run: serve}} }\n",
        "func f() { _ = C{Run: q.Serve} }\n",
    ] {
        assert_eq!(targets(source), 0, "{source}");
    }
    // The records of a package-level value have no field key, in a literal neither; nor has a
    // generic literal in a function.
    let source = "package p\n\nvar c = C{Run: serve}\n\nvar d = func(c *C) { c.Run = serve }\n\n\
        var e = func() { _ = C{Run: serve} }\n\n\
        func f() { _ = G[int]{Run: count} }\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let records = &p.graph.go_registrations;
    assert_eq!(records.len(), 4);
    for record in records {
        assert_eq!(record.field_key, None, "{record:?}");
        assert_eq!(record.field.as_deref(), Some("Run"));
    }
}
