//! The exits of statements, by line (#1131). The programs that use them run end to end in
//! `tests/algo/taxonomy/taint_try_exit_test.rs`.

use super::*;

/// `from -> to` for each completion, `from => to` for each raise and `from ~> first` for each
/// `finally` that is only passed; the end of the function is 0.
fn steps(language: Language, source: &str) -> Vec<String> {
    let parsed = ParsedFile::parse("a", source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{source}");
    let steps = parsed.try_steps();
    let mut out = Vec::new();
    for (map, arrow) in [(&steps.complete, "->"), (&steps.raise, "=>")] {
        for (from, entries) in map {
            let to = entries.iter().map(|to| to.first.unwrap_or(0));
            out.extend(to.map(|to| format!("{from} {arrow} {to}")));
        }
    }
    for (from, passages) in &steps.leave {
        let first = passages.iter().map(|p| steps.passages[*p].entry.first);
        out.extend(first.map(|to| format!("{from} ~> {}", to.unwrap_or(0))));
    }
    out
}

/// The completions alone.
fn ends(language: Language, source: &str) -> Vec<String> {
    let all = steps(language, source).into_iter();
    all.filter(|s| s.contains("->")).collect()
}

#[test]
fn every_part_of_a_python_try() {
    let source = "\
def f():
    try:
        a()
        return b
    except E:
        c()
    except F:
        pass
    else:
        d()
    finally:
        e()
    g()
";
    assert_eq!(
        steps(Language::Python, source),
        [
            "6 -> 12", "10 -> 12", "12 -> 13", // `return` ends the body
            "2 => 6", "2 => 12", "3 => 6", "3 => 12", // `return b` cannot raise
            "2 ~> 12", "3 ~> 12", "4 ~> 12", "6 ~> 12", "10 ~> 12",
        ]
    );
}

/// The last statement of the body, on lines 3 to 6, and where it completes. The handler
/// returns on line 8 and line 9 follows.
#[track_caller]
fn python_body(body: &str, want: &[&str]) {
    let body: String = body.lines().map(|l| format!("        {l}\n")).collect();
    let pad = "        # pad\n".repeat(4 - body.lines().count());
    let source =
        format!("def f():\n    try:\n{body}{pad}    except E:\n        return 1\n    g()\n");
    assert_eq!(ends(Language::Python, &source), want, "{source}");
}

#[test]
fn python_statements_that_complete_and_that_do_not() {
    python_body("a()", &["3 -> 9"]);
    python_body("import a", &["2 -> 9"]);
    python_body("return a()", &[]);
    python_body("raise a", &[]);
    python_body("assert False, 'never'", &[]);
    python_body("assert a", &["3 -> 9"]);
    python_body("if a:\n    b()", &["3 -> 9", "4 -> 9"]);
    python_body("if a: return\nelse: return", &[]);
    python_body(
        "if a: b = 1\nelif c: return\nelse: d = 1",
        &["3 -> 9", "5 -> 9"],
    );
    python_body("if a: return\nelif c: return", &["3 -> 9"]);
    python_body("while True:\n    a()", &[]);
    python_body("while True:\n    if a: break", &["4 -> 9"]);
    python_body("while a:\n    b()", &["3 -> 9"]);
    python_body("for a in b:\n    c()\nelse:\n    return 1", &[]);
    python_body("for a in b:\n    break\nelse:\n    return 1", &["4 -> 9"]);
    python_body("with a:\n    b()", &["4 -> 9"]);
    python_body("with a:\n    return b", &[]);
    python_body("with a:\n    pass", &["2 -> 9"]);
    python_body(
        "match a:\n    case 1: return 1\n    case _: b()",
        &["5 -> 9"],
    );
    python_body("match a:\n    case 1: return 1", &["3 -> 9"]);
    python_body("match a:\n    case _: return 1", &[]);
    python_body("a()\ndef g():\n    return 1", &["3 -> 9"]);
}

#[test]
fn a_call_that_ends_the_run_completes_nothing() {
    let ends_of = |import: &str, parameter: &str, call: &str| {
        let source = format!(
            "{import}\ndef f({parameter}):\n    try:\n        {call}\n    except E:\n        return\n    g()\n"
        );
        ends(Language::Python, &source)
    };
    let none: &[&str] = &[];
    assert_eq!(ends_of("import sys", "a", "sys.exit(0)"), none);
    assert_eq!(ends_of("import os, sys", "a", "os._exit(1)"), none);
    assert_eq!(ends_of("from sys import argv, exit", "a", "exit()"), none);
    for (import, parameter, call) in [
        ("", "a", "sys.exit(0)"),
        ("import sys", "sys", "sys.exit(0)"),
        ("import other as sys", "a", "sys.exit(0)"),
        ("from other import sys", "a", "sys.exit(0)"),
        ("from other import exit", "a", "exit()"),
        ("from sys import exit", "exit", "exit()"),
        ("", "a", "exit()"),
        ("import sys", "a", "sys.exit"),
        ("import sys", "a", "a.sys.exit(0)"),
    ] {
        let got = ends_of(import, parameter, call);
        assert_eq!(got, ["4 -> 7"], "{import} | {parameter} | {call}");
    }
}

/// `sys.exit` raises `SystemExit`; the other calls end the process where they stand.
#[test]
fn only_a_system_exit_passes_a_finally_and_an_open_handler() {
    let source = |call: &str, handler: &str| {
        format!("import os, sys\ndef f():\n    try:\n        {call}\n    {handler}:\n        a()\n    finally:\n        b()\n")
    };
    let of_call = |call: &str, handler: &str| {
        let all = steps(Language::Python, &source(call, handler)).into_iter();
        all.filter(|s| s.starts_with('4')).collect::<Vec<_>>()
    };
    let none: &[&str] = &[];
    assert_eq!(of_call("sys.exit(0)", "except"), ["4 => 6", "4 ~> 8"]);
    let base = "except BaseException as e";
    assert_eq!(of_call("sys.exit(0)", base), ["4 => 6", "4 ~> 8"]);
    assert_eq!(of_call("sys.exit(0)", "except Exception"), ["4 ~> 8"]);
    let named = "except ValueError";
    assert_eq!(of_call("sys.exit(g())", named), ["4 => 6", "4 ~> 8"]);
    assert_eq!(of_call("os._exit(0)", "except"), none);
}

#[test]
fn a_finally_hands_on_only_a_raise_that_is_proved_to_be_under_way() {
    // The body of the inner `try` and what follows it, on lines 4 to 6; its `finally` is line 8.
    let pending = |inner: &str| {
        let inner: String = inner
            .lines()
            .map(|l| format!("            {l}\n"))
            .collect();
        let inner = inner.replacen("            except", "        except", 1);
        let pad = "            # pad\n".repeat(3 - inner.lines().count());
        let source = format!(
            "def f():\n    try:\n        try:\n{inner}{pad}        finally:\n            v = 1\n    except E:\n        return\n"
        );
        let parsed = ParsedFile::parse("a.py", &source, Language::Python).unwrap();
        assert_eq!(parsed.parse_error_count, 0, "{source}");
        parsed.try_steps().pending.contains_key(&8)
    };
    assert!(pending("a()"));
    assert!(pending("raise a"));
    assert!(pending("return a()"));
    assert!(pending("a()\nexcept F:\n    b()"));
    assert!(!pending("return"));
    assert!(!pending("pass"));
    assert!(!pending("a()\nexcept F:\n    return 1"));
}

#[test]
fn a_row_that_holds_one_statement() {
    let rows = |language, source: &str| -> Vec<usize> {
        let parsed = ParsedFile::parse("a", source, language).unwrap();
        assert_eq!(parsed.parse_error_count, 0, "{source}");
        let all = 1..=source.lines().count();
        all.filter(|row| parsed.row_of_one(*row)).collect()
    };
    let js = "\
f(g(a));
const x = f(y);
if (a) f(a);
if (a) { f(a); }
if (f(a)) {
  x = f(a);
  f(a); }
for (const b of f(a)) { f(b);
  c.map((d) => { f(d); });
} f(a);
f(
  a);
";
    assert_eq!(rows(Language::JavaScript, js), [1, 2, 5, 6, 11]);
    let py = "\
f(g(a))
x = f(y)
if a: f(a)
if f(a):
    f(a); f(b)
    f(a)
else: f(c)
with f(a) as b:
    f(b)
f(
    a)
";
    assert_eq!(rows(Language::Python, py), [1, 2, 4, 6, 7, 8, 9, 10]);
}

/// The same for JavaScript: the body is on lines 3 to 6, line 9 follows.
#[track_caller]
fn js_body(body: &str, want: &[&str]) {
    let pad = "\n".repeat(4 - body.lines().count());
    let source = format!(
        "function f() {{\n  try {{\n{body}\n{pad}  }} catch (e) {{\n return; }}\n  g();\n}}\n"
    );
    assert_eq!(ends(Language::JavaScript, &source), want, "{source}");
}

#[test]
fn js_statements_that_complete_and_that_do_not() {
    js_body("a();", &["3 -> 9"]);
    js_body("if (a) return; else throw b;", &[]);
    js_body("if (a) b(); else throw b;", &["3 -> 9"]);
    js_body("for (;;) {\n a();\n}", &[]);
    js_body("for (;;) {\n break;\n}", &["4 -> 9"]);
    js_body("for (const a of b) {\n return;\n}", &["3 -> 9"]);
    js_body("while (true) {\n a();\n}", &[]);
    js_body("out: {\n if (a) break out;\n return;\n}", &["4 -> 9"]);
    js_body("switch (a) {\n case 1: return;\n default: return;\n}", &[]);
    js_body(
        "switch (a) {\n case 1: break;\n default: return;\n}",
        &["4 -> 9"],
    );
    js_body("switch (a) {\n case 1: return;\n}", &["3 -> 9"]);
    js_body(
        "switch (a) {\n case 1: return;\n default:\n b(); }",
        &["6 -> 9"],
    );
}

/// Where the body's last statement goes, for a `try` placed in `source`.
#[track_caller]
fn goes_to(language: Language, source: &str, want: &[&str]) {
    assert_eq!(ends(language, source), want, "{source}");
}

#[test]
fn what_follows_a_try_by_its_place() {
    use Language::{Cpp, Java, JavaScript as Js, Python as Py};
    let t = "try { a(); } catch (e) { return; }";
    goes_to(Js, &format!("function f() {{\n{t}\n}}"), &["2 -> 0"]);
    let source = format!("function f() {{\nif (x) {{\n{t}\n}} else {{\nb();\n}}\nc();\n}}");
    goes_to(Js, &source, &["3 -> 7"]);
    let source = format!("function f() {{\nwhile (x) {{\n{t}\n}}\nc();\n}}");
    goes_to(Js, &source, &["3 -> 2"]);
    let source =
        format!("function f() {{\nswitch (x) {{\ncase 1:\n{t}\ncase 2:\nb();\n}}\nc();\n}}");
    goes_to(Js, &source, &["4 -> 6"]);
    let source = format!("function f() {{\n{t}\nfunction g() {{}}\n// d\nc();\n}}");
    goes_to(Js, &source, &["2 -> 5"]);
    let source = "def f():\n    for x in y:\n        b()\n    else:\n        try: a()\n        except E: return\n    c()\n";
    goes_to(Py, source, &["5 -> 7"]);
    let source = "def f():\n    match x:\n        case 1:\n            try: a()\n            except E: return\n        case 2:\n            b()\n    c()\n";
    goes_to(Py, source, &["4 -> 8"]);
    let source = "class A { void f() {\nswitch (x) {\ncase 1 -> {\ntry { a(); } catch (E e) { return; }\n}\ndefault -> b();\n}\nc();\n} }";
    goes_to(Java, source, &["4 -> 8"]);
    let source =
        "class A { void f() {\ntry (R r = o()) {\na();\n} catch (E e) { return; }\nc();\n} }";
    goes_to(Java, source, &["3 -> 5"]);
    let source = "void f() {\ndo {\ntry { a(); } catch (...) { return; }\n} while (x);\nc();\n}";
    goes_to(Cpp, source, &["3 -> 4"]);
}

#[test]
fn a_header_without_a_statement_of_its_own_is_part_of_the_entry() {
    let source =
        "def f():\n    try: a()\n    except E: return\n    with b(\n        c):\n        d()\n";
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let after = &parsed.try_steps().complete[&2][0];
    assert_eq!(after.first, Some(6));
    assert_eq!(after.rows, BTreeSet::from([4, 5]));
}

#[test]
fn a_language_without_try_has_no_steps() {
    let source = "package a\nfunc f() { g() }\n";
    let parsed = ParsedFile::parse("a.go", source, Language::Go).unwrap();
    assert!(parsed.try_steps().is_empty());
}
