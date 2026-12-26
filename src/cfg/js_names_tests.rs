use super::*;
use crate::cfg::js_owner::certify;
use crate::languages::Language;

const GRAMMARS: [(&str, Language); 3] = [
    ("t.js", Language::JavaScript),
    ("t.ts", Language::TypeScript),
    ("t.tsx", Language::Tsx),
];
const TYPED: [(&str, Language); 2] = [("t.ts", Language::TypeScript), ("t.tsx", Language::Tsx)];

/// The pair of the store of `x` that starts `def` and the line that holds `rx(`.
fn pair_in(
    (path, language): (&str, Language),
    source: &str,
    def: &str,
) -> Result<(Vec<Store>, Pair), Failed> {
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let owner = parsed.all_functions()[0];
    let graph = certify(&parsed, owner, 4096).unwrap_or_else(|r| panic!("{r}: {source}"));
    let names = JsNames::of(&parsed, owner, &graph).unwrap_or_else(|r| panic!("{r}: {source}"));
    let byte = source.find(def).unwrap() + def.find('x').unwrap();
    let call = source.find("rx(").unwrap();
    let line = source[..call].matches('\n').count() + 1;
    let pair = names.pair("x", byte, line)?;
    let stores = names.stores().iter();
    let stores = stores.filter(|own| own.name == "x").map(|own| own.store);
    Ok((stores.collect(), pair))
}

fn failed(source: &str, def: &str) -> Option<&'static str> {
    pair_in(GRAMMARS[0], source, def).err().map(Failed::name)
}

/// `line` in a function that has declared `x`, between its first store and a read of it.
fn after_let(line: &str) -> String {
    format!("function f(y, o, q, k, p) {{\n  let x = 1;\n  {line}\n  rx(x);\n}}\n")
}

#[test]
fn a_store_that_may_be_skipped_refuses_the_name() {
    let every = [
        "y && (x = 2);",
        "y || (x = 2);",
        "y ?? (x = 2);",
        "y ? (x = 2) : 0;",
        "y ? 0 : (x = 2);",
        "y && (y || p(x = 2));",
        "const { a = (x = 2) } = q;",
        "const [a = (x = 2)] = q;",
        "const { b: a = (x = 2) } = q;",
        "({ a: o.b = (x = 2) } = q);",
        "[o.b = (x = 2)] = q;",
        "y &&= (x = 2);",
        "y ||= (x = 2);",
        "o.b ??= (x = 2);",
        "p(x &&= 2);",
        "p(x ||= 2);",
        "if (x ??= 2) p();",
        "const a = (x ||= 2);",
        "(x ??= 2);",
        "o?.m(x = 2);",
        "o?.(x = 2);",
        "o?.[x = 2];",
        "o?.a.b(x = 2);",
        "o.a?.b[x = 2];",
        "o?.m(1).n(x = 2);",
        "o?.a[k(x = 2)].b;",
        "o?.m`${(x = 2)}`;",
    ];
    for line in every {
        for grammar in GRAMMARS {
            // `o?.m`..`` is a syntax error
            if line.contains('`') {
                continue;
            }
            let got = pair_in(grammar, &after_let(line), "x = 1").err();
            assert_eq!(got, Some(Failed::ExpressionStore), "{} {line}", grammar.0);
        }
    }
    for line in ["o?.a!.b(x = 2);", "o!?.m(x = 2);", "o?.m<number>(x = 2);"] {
        for grammar in TYPED {
            let got = pair_in(grammar, &after_let(line), "x = 1").err();
            assert_eq!(got, Some(Failed::ExpressionStore), "{} {line}", grammar.0);
        }
    }
}

#[test]
fn a_store_that_always_runs_is_sure() {
    let sure = [
        "(x = 2) && y;",
        "(x = 2) || y;",
        "(x = 2) ?? y;",
        "(x = 2) ? p() : 0;",
        "(x = 2)?.k;",
        "(x = 2)?.m();",
        "(x = 2)?.[k];",
        "(o?.m(1)).n(x = 2);",
        "(o?.a).b(x = 2);",
        "o.m(x = 2)?.k;",
        "o[x = 2]?.m();",
        "const { [k(x = 2)]: a } = q;",
        "p(y, (x = 2));",
        "x = y && 2;",
        "x = y ? 2 : 3;",
        "const [a, b = 1] = [(x = 2)];",
        "new o.M(x = 2);",
        "p(`${(x = 2)}`);",
        "if ((x = 2)) p();",
        "switch ((x = 2)) {}",
    ];
    for line in sure {
        for grammar in GRAMMARS {
            let source = after_let(line);
            let def = if line.starts_with("x = y") {
                "x = y"
            } else {
                "x = 2"
            };
            let got = pair_in(grammar, &source, def);
            let (stores, _) = got.unwrap_or_else(|e| panic!("{e:?} {} {line}", grammar.0));
            assert!(
                stores.iter().all(|store| store.sure),
                "{} {line}",
                grammar.0
            );
        }
    }
    for line in [
        "(o?.a)!.b(x = 2);",
        "p((x = 2) as number);",
        "o.m(x = 2)!?.k;",
    ] {
        for grammar in TYPED {
            let got = pair_in(grammar, &after_let(line), "x = 2");
            let (stores, _) = got.unwrap_or_else(|e| panic!("{e:?} {} {line}", grammar.0));
            assert!(
                stores.iter().all(|store| store.sure),
                "{} {line}",
                grammar.0
            );
        }
    }
}

#[test]
fn a_logical_assignment_that_is_the_statement_is_admitted_and_is_not_sure() {
    for line in ["x ||= 2;", "x &&= 2;", "x ??= 2;", "if (y) x ||= 2;"] {
        for grammar in GRAMMARS {
            let (stores, _) = pair_in(grammar, &after_let(line), "x = 1").unwrap();
            let sure: Vec<_> = stores.iter().map(|store| store.sure).collect();
            assert_eq!(sure, [true, false], "{} {line}", grammar.0);
        }
    }
    // it stores twice, so it is refused
    let source = after_let("x ||= (x = 2);");
    assert_eq!(failed(&source, "x = 1"), Some("expression_store"));
}

#[test]
fn each_pair_condition_has_its_name() {
    let f = |body: &str| format!("function f(y, o, p) {{\n  {body}\n}}\n");
    for (body, def, reason) in [
        ("let x = 1;\n  p(x);\n  rx(x);", "x);", "no_store"),
        ("var x;\n  rx(x);", "x;", "no_store"),
        ("let x = 1;\n  p(o.rx());\n", "x = 1", "no_read"),
        ("let x = 1;\n  rx(o.x);\n", "x = 1", "no_read"),
        ("x = 1;\n  rx(x);", "x = 1", "not_local"),
        (
            "let x = 1;\n  { let x = 2; rx(x); }",
            "x = 1",
            "other_binding",
        ),
        ("let x = 1;\n  p((x) => rx(x));", "x = 1", "other_binding"),
        ("let x = 1;\n  p(() => rx(x));", "x = 1", "nested_read"),
        (
            "let x = 1;\n  p({ m() { rx(x); } });",
            "x = 1",
            "nested_read",
        ),
        (
            "let x = 1;\n  class C { a = rx(x); }",
            "x = 1",
            "nested_read",
        ),
        (
            "let x = 1;\n  p(() => { x = 2; });\n  rx(x);",
            "x = 1",
            "nested_store",
        ),
        (
            "let x = 1;\n  p(() => x++);\n  rx(x);",
            "x = 1",
            "nested_store",
        ),
        (
            "let x = 1;\n  p(() => { for (x of o) {} });\n  rx(x);",
            "x = 1",
            "nested_store",
        ),
        (
            "let x = 1;\n  p(() => { [x] = o; });\n  rx(x);",
            "x = 1",
            "nested_store",
        ),
        (
            "let x = 1;\n  class C { [x = 2]() {} }\n  rx(x);",
            "x = 1",
            "nested_store",
        ),
        (
            "var x = 1;\n  { function x() {} }\n  rx(x);",
            "x = 1",
            "annex_b",
        ),
        (
            "function x() {}\n  x = 1;\n  rx(x);",
            "x = 1",
            "binding_kind",
        ),
        ("class x {}\n  x = 1;\n  rx(x);", "x = 1", "binding_kind"),
        ("{ x = 1; rx(x); let x; }", "x = 1", "before_initialization"),
        (
            "x = 1;\n  let x = 2;\n  rx(x);",
            "x = 1",
            "before_initialization",
        ),
        (
            "switch (y) { case 1: let x = 1; rx(x); break; case 2: x = 2; }",
            "x = 1",
            "before_initialization",
        ),
        (
            "switch (y) { case 1: let x = 1; break; default: rx(x); }",
            "x = 1",
            "before_initialization",
        ),
        ("var x = 1;\n  var x;\n  rx(x);", "x = 1", "declared_twice"),
        (
            "const x = 1;\n  x ||= 2;\n  rx(x);",
            "x = 1",
            "const_written",
        ),
        (
            "let x = 1;\n  x = x = 2;\n  rx(x);",
            "x = 1",
            "expression_store",
        ),
        (
            "let x = 1;\n  p(x = 2, x = 3);\n  rx(x);",
            "x = 1",
            "expression_store",
        ),
        (
            "let x = 1;\n  p((x = 2), rx(x));",
            "x = 1",
            "read_after_store",
        ),
        ("let x = 1;\n  p(x++, rx(x));", "x = 1", "read_after_store"),
        (
            "let x = 1;\n  const [a, b = rx(x)] = [(x = 2)];",
            "x = 1",
            "read_after_store",
        ),
        ("let x;\n  [x, o.b = rx(x)] = y;", "x;", "read_after_store"),
        ("let x;\n  rx(x);\n  x = 1;", "x = 1", "read_above"),
    ] {
        assert_eq!(failed(&f(body), def), Some(reason), "{body}");
    }
    let formals = "function f(x, x) {\n  rx(x);\n}\n";
    assert_eq!(failed(formals, "x, x"), Some("parameter_scope"));
    let twice = "function f(x, y) {\n  var x = 1;\n  rx(x);\n}\n";
    assert_eq!(failed(twice, "x = 1"), Some("declared_twice"));
    // mapped `arguments` refuses the owner, so the rule is left for strict code
    let arguments = "function f(x) {\n  'use strict';\n  x = 1;\n  p(arguments);\n  rx(x);\n}\n";
    assert_eq!(failed(arguments, "x = 1"), Some("arguments"));
    let kept = "function f(x) {\n  'use strict';\n  p(arguments);\n  rx(x);\n}\n";
    assert_eq!(failed(kept, "x)"), None);
}

#[test]
fn reads_that_come_before_the_store_of_their_node_are_admitted() {
    for body in [
        "let x = 1;\n  x = rx(x);",
        "let x = 1;\n  x += rx(x);",
        "let x = 1;\n  p(rx(x), (x = 2));",
        "let x = 1;\n  [x] = [rx(x)];",
        "let x = 1;\n  o[rx(x)] = x++;",
    ] {
        let source = format!("function f(o, p) {{\n  {body}\n}}\n");
        for grammar in GRAMMARS {
            let got = pair_in(grammar, &source, "x = 1");
            assert!(got.is_ok(), "{:?} {} {body}", got.err(), grammar.0);
        }
    }
}

#[test]
fn types_labels_and_tags_are_no_reads() {
    for grammar in TYPED {
        let source = "function f(p) {\n  let x = 1;\n  p<typeof x>(rx);\n  x = 2;\n  rx(x);\n}\n";
        let parsed = ParsedFile::parse(grammar.0, source, grammar.1).unwrap();
        let owner = parsed.all_functions()[0];
        let graph = certify(&parsed, owner, 4096).unwrap();
        let names = JsNames::of(&parsed, owner, &graph).unwrap();
        let byte = source.find("x = 1").unwrap();
        assert_eq!(names.pair("x", byte, 3).err(), Some(Failed::NoRead));
    }
    let source = "function f() {\n  let div = 1;\n  x: { break x; }\n  return <div></div>;\n}\n";
    let parsed = ParsedFile::parse("t.tsx", source, Language::Tsx).unwrap();
    let owner = parsed.all_functions()[0];
    let graph = certify(&parsed, owner, 4096).unwrap();
    let names = JsNames::of(&parsed, owner, &graph).unwrap();
    let byte = source.find("div = 1").unwrap();
    assert_eq!(names.pair("div", byte, 4).err(), Some(Failed::NoRead));
}
