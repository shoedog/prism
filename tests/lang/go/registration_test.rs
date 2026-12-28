//! `nav callers` of a function that is handed on: the place that registers it, and its field.

use super::call_answers::{program, vetted, Files, LINUX, OTHER};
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

#[test]
fn a_registration_uses_the_binding_at_the_value() {
    let cases = [
        ("receiver", "func (B T) use() { hold(serve) }", true),
        ("parameter", "func use(B F) { hold(serve) }", true),
        (
            "named result",
            "func use() (B F) { hold(serve); return }",
            true,
        ),
        (
            "variadic parameter",
            "func use(B ...F) { hold(serve) }",
            true,
        ),
        (
            "literal parameter",
            "var use = func(B F) { hold(serve) }",
            true,
        ),
        (
            "literal result",
            "var use = func() (B F) { hold(serve); return }",
            true,
        ),
        (
            "constant",
            "func use() { const B = 0; hold(B); hold(serve) }",
            true,
        ),
        (
            "local type",
            "func use() { type B int; hold(serve) }",
            false,
        ),
        ("type parameter", "func use[B any]() { hold(serve) }", false),
        (
            "short declaration",
            "func use() { B := F(nil); _ = B; hold(serve) }",
            true,
        ),
        (
            "var declaration",
            "func use() { var B F; _ = B; hold(serve) }",
            true,
        ),
        (
            "if initializer",
            "func use() { if B := F(nil); B == nil { hold(serve) } }",
            true,
        ),
        (
            "range",
            "func use() { for _, B := range []F{} { _ = B; hold(serve) } }",
            true,
        ),
        (
            "select receive",
            "func use(ch chan F) { select { case B := <-ch: _ = B; hold(serve) } }",
            true,
        ),
        (
            "type switch case",
            "func use(a any) { switch B := a.(type) { case F: _ = B; hold(serve) } }",
            true,
        ),
        (
            "type switch default",
            "func use(a any) { switch B := a.(type) { default: _ = B; hold(serve) } }",
            true,
        ),
    ];
    let mut mismatches = Vec::new();
    for (case, body, valid) in cases {
        for (binder, want) in [("serve", 0), ("other", 1)] {
            let source = format!(
                "package p\n\ntype T struct{{}}\nfunc hold(any) F {{ return nil }}\n{}\n",
                body.replace('B', binder)
            );
            let files = [("lib.go", LIB), ("use.go", source.as_str())];
            // A type name in value position is rejected by Go's type checker.
            let p = if valid {
                vetted(&files, &[""])
            } else {
                program(&files)
            };
            let got = p.graph.go_registrations.len();
            // The constant case also passes the constant by its declared name.
            let skips = if want == 0 {
                1 + usize::from(case == "constant")
            } else {
                0
            };
            if (got, p.graph.go_registration_shadowed_skips) != (want, skips) {
                mismatches.push(format!("{case}, {binder}: {got} rows, {} shadow skips, wanted {want} rows and {skips} skips", p.graph.go_registration_shadowed_skips));
            }
        }
    }
    for body in [
        "func use() { B := hold(serve); _ = B }",
        "func use() { var B = hold(serve); _ = B }",
        "func use() { if B := hold(serve); B == nil {} }",
    ] {
        for binder in ["serve", "other"] {
            let source = format!(
                "package p\n\nfunc hold(F) F {{ return nil }}\n{}\n",
                body.replace('B', binder)
            );
            let p = vetted(&[("lib.go", LIB), ("use.go", &source)], &[""]);
            if p.graph.go_registrations.len() != 1 || p.graph.go_registration_shadowed_skips != 0 {
                mismatches.push(format!("initializer lost its package function: {source}"));
            }
        }
    }
    for (body, want) in [
        ("func (q T) use() { hold(q.Serve) }", 0),
        ("func (t T) use() { hold(q.Serve) }", 1),
        ("func use() { var q = hold(q.Serve); _ = q }", 1),
    ] {
        let source = format!("package p\n\nimport \"example/q\"\n\ntype T struct{{ Serve F }}\nfunc hold(F) T {{ return T{{}} }}\nvar _ q.C\n{body}\n");
        let p = vetted(
            &[("lib.go", LIB), ("q/q.go", Q), ("use.go", &source)],
            &[""],
        );
        let got = p.graph.go_registrations.len();
        if got != want || p.graph.go_registration_shadowed_skips != 1 - want {
            mismatches.push(format!("qualifier in {body}: {got} rows, wanted {want}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn an_unknown_binding_preserves_only_legacy_registrations() {
    let source = "package p\n\nimport \"\\x66mt\"\n\nvar _ = fmt.Sprint\n\n\
         var newValue = serve\n\n\
         func oldForms(c C) {\n\
             _ = C{Run: serve}\n\
             c.Run = serve\n\
             hold(serve)\n\
             _ = map[string]F{Key: serve}\n\
             _ = C{Any: serve}\n\
             _ = C{Run: (serve)}\n\
             _ = []F{serve}\n\
         }\n\nfunc hold(F) {}\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let records = &p.graph.go_registrations;
    let lines: Vec<_> = records.iter().map(|row| row.site.line).collect();
    assert_eq!(lines, [10, 11, 12, 13]);
    assert_eq!(
        records.iter().filter(|row| row.field_key.is_some()).count(),
        2
    );
    assert_eq!(p.graph.go_registration_shadowed_skips, 0);
    assert_eq!(p.graph.go_registration_unknown_owner_recorded, 1);
}

#[test]
fn a_shadowed_legacy_registration_stays_absent_with_an_unread_sibling() {
    let source = "package p\n\ntype Embedded struct{}\n\n\
         type S struct {\n    field func() /*\n    */ Embedded\n}\n\n\
         func hidden(serve F) C { return C{Run: serve} }\n\n\
         func visible() C { return C{Run: serve} }\n";
    let p = vetted(&[("lib.go", LIB), ("use.go", source)], &[""]);
    let owners: Vec<_> = p
        .graph
        .go_registrations
        .iter()
        .map(|row| row.enclosing.name.as_str())
        .collect();
    assert_eq!(owners, ["visible"]);
    assert_eq!(p.graph.go_registration_shadowed_skips, 1);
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

#[test]
fn an_external_literal_key_can_name_a_binding() {
    let value = "var c = template.FuncMap{Key: serve}\n";
    assert_eq!(said(value), ["var c"], "constant in another file");
    for source in [
        "var ExportedKey = \"k\"\n\nvar c = template.FuncMap{ExportedKey: serve}\n",
        "func f(ExportedKey string) { _ = template.FuncMap{ExportedKey: serve} }\n",
        "func f() { type C map[string]F; _ = C{Key: serve} }\n",
    ] {
        let registrar = if source.starts_with("var") {
            "var c"
        } else {
            "f"
        };
        assert_eq!(said(source), [registrar], "{source}");
    }
    assert_eq!(
        said("func f(Run string) { _ = C{Run: serve} }\n"),
        ["f field Run"]
    );

    let cobra = program(&[(
        "use.go",
        "package p\n\nimport \"github.com/spf13/cobra\"\n\nfunc serve(*cobra.Command, []string) error { return nil }\n\nvar cmd = cobra.Command{RunE: serve}\n",
    )]);
    let row = cobra.graph.go_registrations.iter().next().unwrap();
    assert_eq!(row.field.as_deref(), Some("RunE"));
    assert!(row.field_key.is_none());
}

#[test]
fn a_nonfunc_field_still_registers_the_value() {
    let s = used("type A struct{ Run any }\n\nfunc f() A { return A{Run: serve} }\n\nvar a = A{Run: serve}\n");
    assert_eq!(
        rows(&s, "serve", "lib.go"),
        ["f @ line 5, field Run", "var a @ line 7, field Run"]
    );
    assert!(s
        .index
        .call_graph()
        .go_registrations
        .iter()
        .all(|row| row.field_key.is_none()));
}

#[test]
fn registration_in_a_local_initializer_uses_the_package_function() {
    let p = vetted(
        &[(
            "use.go",
            "package p
func f() {}
type C struct{ Run func() }
func setup() { var f = C{Run: f}; _ = f }
func invoke(c C) { c.Run() }
",
        )],
        &[""],
    );
    assert_eq!(
        p.records("use.go", "{ ", "c.Run()"),
        ["Source Run | use.go:2 FuncValueField NameOnly"]
    );
}

#[test]
fn registration_in_a_shadowing_type_does_not_feed_the_package_field() {
    let p = vetted(
        &[(
            "use.go",
            "package p
func f() {}
func actual() {}
type C struct{ Run func() }
func setup() { type C map[string]func(); const Run = \"run\"; _ = C{Run: f} }
func invoke(c C) { c.Run() }
func start() { invoke(C{actual}) }
",
        )],
        &[""],
    );
    assert_eq!(
        p.records("use.go", "{ ", "c.Run()"),
        ["Source Run | drop ExternalReceiver"]
    );
}

#[test]
fn registration_value_must_be_a_function_across_builds() {
    let linux = "//go:build linux\n\npackage";
    let windows = "//go:build windows\n\npackage";
    let p = program(&[
        (
            "common.go",
            "package p
import \"example/dep\"
import \"flag\"
var my = F
var imported = dep.F
type C struct{ Run func() }
func literal() { _ = C{Run: F} }
func assignment(c *C) { c.Run = F }
func invoke(c C) { c.Run() }
func unread() { _ = flag.FlagSet{Usage: F} }
",
        ),
        (
            "use_linux.go",
            &format!(
                "{linux} p\nimport \"example/dep\"\nvar linuxLocal = F\nvar linuxImport = dep.F\n"
            ),
        ),
        ("local_linux.go", &format!("{linux} p\nfunc F() {{}}\n")),
        (
            "local_windows.go",
            &format!("{windows} p\nvar F = func() {{}}\n"),
        ),
        ("dep/dep_linux.go", &format!("{linux} dep\nfunc F() {{}}\n")),
        (
            "dep/dep_windows.go",
            &format!("{windows} dep\nvar F = func() {{}}\n"),
        ),
    ]);
    assert_eq!(
        p.records("common.go", "{ ", "c.Run()"),
        [
            "IndirectResolution F | local_linux.go:4 SamePackage Exact",
            "Source Run | local_linux.go:4 FuncValueField NameOnly",
        ]
    );
    let mut rows: Vec<_> = p
        .graph
        .go_registrations
        .iter()
        .map(|row| {
            (
                row.enclosing.name.as_str(),
                row.target.file.as_str(),
                row.field_key.is_some(),
            )
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            ("assignment", "local_linux.go", true),
            ("literal", "local_linux.go", true),
            ("var linuxImport", "dep/dep_linux.go", false),
            ("var linuxLocal", "local_linux.go", false),
        ]
    );
    assert_eq!(p.graph.go_registration_unknown_owner_recorded, 0);
}

/// A folder of programs that are run one by one: `f` of the file, not the variable of another one.
#[test]
fn registration_of_a_function_of_the_same_file_ignores_a_variable_elsewhere() {
    let p = program(&[
        (
            "labels.go",
            "package main\n\nfunc main() { hold(f) }\n\nfunc f() {}\n",
        ),
        ("math.go", "package main\n\nvar f = 1.5\n"),
        ("hold.go", "package main\n\nfunc hold(func()) {}\n"),
        ("other.go", "package main\n\nfunc other() { hold(f) }\n"),
    ]);
    let rows = p.graph.go_registrations.iter();
    let owners: Vec<_> = rows.map(|row| row.enclosing.name.as_str()).collect();
    assert_eq!(owners, ["main"]);
}

#[test]
fn registration_assignment_names_a_field_without_proving_its_type_is_func() {
    let p = vetted(
        &[(
            "use.go",
            "package p
import \"net/http\"
type Handler func(http.ResponseWriter, *http.Request)
type Route struct {
    HTTP http.HandlerFunc
    Hook any
    Named Handler
    Run func(http.ResponseWriter, *http.Request)
}
func home(http.ResponseWriter, *http.Request) {}
func install(r *Route) {
    r.HTTP = home
    r.Hook = home
    r.Named = home
    r.Run = home
}
func getRoute() *Route { return nil }
func unknown() { r := getRoute(); r.Hook = home }
",
        )],
        &[""],
    );
    let mut rows: Vec<_> = p
        .graph
        .go_registrations
        .iter()
        .map(|row| {
            (
                row.enclosing.name.as_str(),
                row.field.as_deref(),
                row.field_key.is_some(),
            )
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            ("install", Some("HTTP"), false),
            ("install", Some("Hook"), false),
            ("install", Some("Named"), true),
            ("install", Some("Run"), true),
        ]
    );
    assert_eq!(p.graph.go_registration_ambiguous_owner_skips, 1);
}

#[test]
fn parenthesized_registrations_do_not_change_call_records() {
    let check = |registration: &str| {
        // Keep call spans identical across the three variants.
        let register = format!("package p\n\ntype C struct{{ Run func(string) string }}\nfunc register() C {{ return C{{{registration:8}}} }}\nfunc actual(s string) string {{ return s + \"!\" }}\nfunc run() string {{ return invoke(C{{actual}}, \"hello\") }}\n");
        vetted(&[
            ("f.go", "package p\nfunc f(x string) string { return x }\n"),
            ("invoke.go", "package p\nfunc invoke(c C, x string) string {\n    y := c.Run(x)\n    return y\n}\n"),
            ("register.go", &register),
        ], &[""])
    };
    let absent = queries::call_site_dump(&check("").graph);
    let plain = check("Run: f");
    plain.possible("invoke.go", "c.Run(x)", &["? f.go"]);
    assert_ne!(queries::call_site_dump(&plain.graph), absent);
    let parens = check("Run: (f)");
    assert_eq!(queries::call_site_dump(&parens.graph), absent);
    let row = parens.graph.go_registrations.iter().next().unwrap();
    assert_eq!(row.target.name, "f");
    assert_eq!(row.field.as_deref(), Some("Run"));
    assert!(row.field_key.is_none());
}

#[test]
fn a_comment_inside_parentheses_keeps_the_registration() {
    assert_eq!(
        said("var c = C{Run: (/* c */ serve)}\n"),
        ["var c field Run"]
    );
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
