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
