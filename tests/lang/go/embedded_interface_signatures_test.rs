//! A type whose signature differs only in how it is written can implement the interface: the call
//! through the embed stays open. One whose signature names another type cannot (#1257). The rule
//! stands in `resolution/go/embedded_interface/signatures.rs`.

use super::call_answers::vetted;
use super::embedded_interface_test::{source, targets, CALLS};

const PLAIN: [&str; 1] = ["Plain app/app.go exact"];
const TYPES: &str = "type Token struct{}\ntype Other struct{}\ntype Box[E any] struct{}\n";

/// `Two`, in the package `wanted`, needs `N` with a `required` parameter; `Hidden`, in the package
/// `hidden`, has it with a `written` one. `[1+1]int` beside it keeps the usual search for
/// implementers from finding `Hidden`. `plain` is `required` as the package `app` writes it.
struct Row {
    wanted: &'static str,
    required: &'static str,
    plain: &'static str,
    hidden: &'static str,
    written: &'static str,
    same: bool,
}

const fn row(
    (wanted, required, plain): (&'static str, &'static str, &'static str),
    (hidden, written): (&'static str, &'static str),
    same: bool,
) -> Row {
    Row {
        wanted,
        required,
        plain,
        hidden,
        written,
        same,
    }
}

const fn app(required: &'static str, written: &'static str, same: bool) -> Row {
    row(("app", required, required), ("app", written), same)
}

const ROWS: [Row; 32] = [
    app("Token", "Token", true),
    app("Token", "Other", false),
    app("Token", "api.Token", false),
    app("Token", "int", false),
    app("int", "Token", false),
    app("byte", "uint8", true),
    app("byte", "int8", false),
    app("any", "interface{}", true),
    app("api.Token", "api.Token", true),
    app("api.Token", "Token", false),
    app("api.Token", "api.Other", false),
    app("api.Token", "far.Token", false),
    app("api.Token", "int", false),
    app("struct{}", "struct{}", true),
    app("struct{}", "Token", false),
    app("Token", "struct{}", false),
    app("*Token", "Token", false),
    app("Token", "[]Token", false),
    app("Box[int]", "Box[int]", true),
    app("Box[int]", "Box[string]", false),
    app("api.Box[Token]", "api.Box[Token]", true),
    app("api.Box[Token]", "api.Box[api.Token]", false),
    app("map[string]Token", "map[string]Token", true),
    app("map[string]Token", "map[string]Other", false),
    app("<-chan Token", "<-chan Token", true),
    app("<-chan Token", "chan Token", false),
    app("func(Token) int", "func(Token) int", true),
    app("func(Token) int", "func(Token, int)", false),
    // One type under two names, both outside of the repository.
    app("os.FileInfo", "fs.FileInfo", true),
    // The same package, once with and once without its qualifier.
    row(("app", "api.Token", "api.Token"), ("api", "Token"), true),
    row(("api", "Token", "api.Token"), ("app", "api.Token"), true),
    row(("app", "Token", "Token"), ("api", "Token"), false),
];

#[test]
fn a_signature_is_compared_by_the_types_it_names() {
    let mut failures = Vec::new();
    for row in &ROWS {
        let two = |parameter: &str| {
            format!("type Two interface{{ Do(s string) string; N([2]int, {parameter}) }}\n")
        };
        let hidden = format!(
            "type Hidden struct{{}}\nfunc (Hidden) Do(s string) string {{ return s }}\n\
             func (Hidden) N([1 + 1]int, {}) {{}}\n",
            row.written
        );
        let of = |place: &str, name: &'static str, text: &str| {
            let here = if place == name { text } else { "" };
            here.to_string()
        };
        let name = |place: &str, name: &str| match place {
            "app" => name.to_string(),
            place => format!("{place}.{name}"),
        };
        let interface = name(row.wanted, "Two");
        let mut decl = format!(
            "type T struct{{ {interface} }}\n{TYPES}{}{}type Plain struct{{}}\n\
             func (Plain) Do(s string) string {{ return s }}\nfunc (Plain) N([2]int, {}) {{}}\n\
             var _ {interface} = Plain{{}}\n",
            of(row.wanted, "app", &two(row.required)),
            of(row.hidden, "app", &hidden),
            row.plain,
        );
        if row.same {
            decl += &format!("var _ {interface} = {}{{}}\n", name(row.hidden, "Hidden"));
        }
        let imports: Vec<_> = [
            ("api.", "example/api"),
            ("far.", "example/far"),
            ("os.", "os"),
            ("fs.", "io/fs"),
        ]
        .into_iter()
        .filter_map(|(qualifier, path)| decl.contains(qualifier).then_some(path))
        .collect();
        let api = format!(
            "package api\n\n{TYPES}{}{}",
            of(row.wanted, "api", &two(row.required)),
            of(row.hidden, "api", &hidden)
        );
        let far = format!("package far\n\n{TYPES}");
        let text = source(&imports, &decl, &interface);
        let program = vetted(
            &[
                ("app/app.go", &text),
                ("api/api.go", &api),
                ("far/far.go", &far),
            ],
            &[""],
        );
        let what = format!(
            "{}: {} beside {}: {}",
            row.wanted, row.required, row.hidden, row.written
        );
        let (calls, named) = targets(&program);
        assert_eq!(named, PLAIN, "the named field: {what}");
        for (call, actual) in CALLS.iter().zip(calls) {
            let certain = actual.iter().any(|target| target.ends_with(" exact"));
            if certain == row.same || (certain && actual != named) {
                failures.push(format!("{what}: {call}: {actual:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
