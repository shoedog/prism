//! The exits of statements, by line (#1131, #1137, #1151). The programs that use them run end to
//! end in `tests/algo/taxonomy/taint_{try,switch,if}_exit_test.rs`.

use super::*;

/// `from -> to` for each completion, `from => to` for each raise and `from ~> first` for each
/// `finally` that is only passed; the end of the function is 0.
fn steps(language: Language, source: &str) -> Vec<String> {
    let parsed = ParsedFile::parse("a", source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{source}");
    let steps = parsed.exit_steps(ExitWalk::All);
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

/// The completions alone, each once.
fn ends(language: Language, source: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let all = steps(language, source).into_iter();
    all.filter(|s| s.contains("->") && seen.insert(s.clone()))
        .collect()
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

/// The completions that lead to line 9.
fn to_nine(language: Language, source: &str) -> Vec<String> {
    let all = ends(language, source).into_iter();
    all.filter(|s| s.ends_with("-> 9")).collect()
}

/// The last statement of the body, on lines 3 to 6, and where it completes. The handler
/// returns on line 8 and line 9 follows.
#[track_caller]
fn python_body(body: &str, want: &[&str]) {
    let body: String = body.lines().map(|l| format!("        {l}\n")).collect();
    let pad = "        # pad\n".repeat(4 - body.lines().count());
    let source =
        format!("def f():\n    try:\n{body}{pad}    except E:\n        return 1\n    g()\n");
    assert_eq!(to_nine(Language::Python, &source), want, "{source}");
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
    let ends_of = |head: &str, parameter: &str, call: &str| {
        let source = format!(
            "{head}\ndef f({parameter}):\n    try:\n        {call}\n    except E:\n        return\n    g()\n"
        );
        ends(Language::Python, &source)
    };
    let none: &[&str] = &[];
    assert_eq!(ends_of("import sys", "a", "sys.exit(0)"), none);
    assert_eq!(ends_of("import os, sys", "a", "os._exit(1)"), none);
    assert_eq!(
        ends_of("import sys; b = sys.argv", "a", "sys.exit(0)"),
        none
    );
    for (head, parameter, call) in [
        ("", "a", "sys.exit(0)"),
        ("import sys", "sys", "sys.exit(0)"),
        ("import other as sys", "a", "sys.exit(0)"),
        ("from other import sys", "a", "sys.exit(0)"),
        ("from sys import exit", "a", "exit()"),
        ("import sys", "a", "sys.exit"),
        ("import sys", "a", "a.sys.exit(0)"),
        ("import sys; sys.exit = a", "a", "sys.exit(0)"),
        ("import sys; b = sys.exit", "a", "sys.exit(0)"),
        ("import sys; patch('a.sys.exit')", "a", "sys.exit(0)"),
        ("import sys; patch.object(sys, 'exit')", "a", "sys.exit(0)"),
    ] {
        let got = ends_of(head, parameter, call);
        assert_eq!(got, ["4 -> 7"], "{head} | {parameter} | {call}");
    }
    let js = |head: &str| {
        let source = format!(
            "{head}\nfunction f() {{\ntry {{\nprocess.exit(1);\n}} catch (e) {{\nreturn; }}\ng();\n}}\n"
        );
        ends(Language::JavaScript, &source)
    };
    assert_eq!(js("const a = process.argv;"), none);
    for head in [
        "process.exit = a;",
        "process['exit'] = a;",
        "spyOn(process, 'exit');",
        "const process = a;",
        "stub('process', a);",
    ] {
        assert_eq!(js(head), ["4 -> 7"], "{head}");
    }
}

/// `sys.exit` raises like any other statement; the other calls end the process where they stand.
#[test]
fn a_system_exit_goes_to_every_handler_and_a_process_end_to_none() {
    let of_call = |call: &str| {
        let source = format!("import os, sys\ndef f():\n    try:\n        {call}\n    except E:\n        a()\n    finally:\n        b()\n");
        let all = steps(Language::Python, &source).into_iter();
        all.filter(|s| s.starts_with('4')).collect::<Vec<_>>()
    };
    let none: &[&str] = &[];
    assert_eq!(of_call("sys.exit(0)"), ["4 => 6", "4 ~> 8"]);
    assert_eq!(of_call("os._exit(0)"), none);
}

/// The veto of a row whose last statement never runs, and no more than that.
#[test]
fn only_a_leave_of_the_same_block_silences_the_rest_of_its_row() {
    js_body("return; a();", &[]);
    js_body("if (b) return; a();", &["3 -> 9"]);
    js_body("if (b) { return; } a();", &["3 -> 9"]);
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
    assert_eq!(to_nine(Language::JavaScript, &source), want, "{source}");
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
    let (from, _) = want[0].split_once(' ').unwrap();
    let all = ends(language, source).into_iter();
    let own = all.filter(|s| s.split_once(' ').unwrap().0 == from);
    assert_eq!(own.collect::<Vec<_>>(), want, "{source}");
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
    let after = &parsed.exit_steps(ExitWalk::All).complete[&2][0];
    assert_eq!(after.first, Some(6));
    assert_eq!(after.rows, BTreeSet::from([4, 5]));
}

#[test]
fn a_language_without_try_has_no_steps() {
    let source = "package a\nfunc f() { g() }\n";
    let parsed = ParsedFile::parse("a.go", source, Language::Go).unwrap();
    assert!(parsed.exit_steps(ExitWalk::All).is_empty());
}

/// The joins of the graph the walk does not take, as `from -/ to`.
fn not_taken(language: Language, source: &str) -> Vec<String> {
    let parsed = ParsedFile::parse("a", source, language).unwrap();
    let joins = parsed.exit_steps(ExitWalk::All).not_taken.iter();
    joins.map(|(from, to)| format!("{from} -/ {to}")).collect()
}

/// Only what the graph lacks: it joins the header to the first two arms itself.
#[test]
fn the_arms_of_an_if() {
    let nested = "\
def f():
    if a:
        if b:
            c()
    else:
        return 1
    g()
";
    assert_eq!(ends(Language::Python, nested), ["4 -> 7"]);

    let chain = "\
def f():
    if a:
        return 1
    elif b:
        return 2
    elif c:
        d()
    g()
";
    assert_eq!(ends(Language::Python, chain), ["2 -> 7", "2 -> 8"]);

    let wrapped = "\
def f():
    if a:
        return 1
    else:
        with b():
            c()
    g()
";
    let steps = ends(Language::Python, wrapped);
    assert!(steps.contains(&"2 -> 6".to_string()), "{steps:?}");

    let c = "\
void f() {
  if (a) {
    if (b)
      c();
  } else {
    return;
  }
  g();
}
";
    assert_eq!(ends(Language::C, c), ["4 -> 8"]);
}

#[test]
fn an_ordinary_if_adds_no_step() {
    let py = "def f():\n    if a:\n        b()\n    else:\n        c()\n    g()\n";
    let parsed = ParsedFile::parse("a", py, Language::Python).unwrap();
    assert!(parsed.exit_steps(ExitWalk::All).is_empty());
}

#[test]
fn the_arms_of_a_switch() {
    let falls = "\
function f() {
  switch (a) {
    case 1:
      b();
    case 2:
      c();
      break;
    case 3:
      return;
  }
  g();
}
";
    let want = ["2 -> 11", "2 -> 9", "2 -> 6", "2 -> 4", "4 -> 6", "7 -> 11"];
    assert_eq!(ends(Language::JavaScript, falls), want);

    let py = "\
def f():
    match a:
        case 1:
            b()
        case _:
            return 1
    g()
";
    assert_eq!(ends(Language::Python, py), ["2 -> 6", "2 -> 4", "4 -> 7"]);
}

#[test]
fn a_jump_leads_to_its_target() {
    let py = "\
def f():
    while a:
        if b:
            break
        if c:
            continue
        d()
    else:
        return 1
    g()
";
    let steps = ends(Language::Python, py);
    for want in ["4 -> 10", "6 -> 2"] {
        assert!(steps.contains(&want.to_string()), "{want}: {steps:?}");
    }
    let js = "\
function f() {
  out: while (a) {
    while (b) {
      try { c(); } finally { d(); }
      if (e) break out;
      if (h) continue out;
      break;
    }
    i();
  }
  g();
}
";
    let steps = ends(Language::JavaScript, js);
    for want in ["5 -> 11", "6 -> 2", "7 -> 9"] {
        assert!(steps.contains(&want.to_string()), "{want}: {steps:?}");
    }
    // A `finally` that leaves by itself swallows the jump.
    let py = "def f():\n    while a:\n        try:\n            break\n        finally:\n            return 1\n    g()\n";
    let steps = ends(Language::Python, py);
    assert!(!steps.iter().any(|s| s.starts_with("4 ->")), "{steps:?}");
}

#[test]
fn joins_between_arms_that_exclude_each_other_are_not_taken() {
    use Language::{Java, JavaScript as Js, Python as Py};
    let py = "def f():\n    if a:\n        b()\n    elif c:\n        d()\n    elif e:\n        g()\n    h()\n";
    assert_eq!(not_taken(Py, py), ["3 -/ 5", "5 -/ 7"]);
    let py = "def f():\n    match a:\n        case 1:\n            b()\n        case 2:\n            c()\n        case 3:\n            e()\n    d()\n";
    assert_eq!(not_taken(Py, py), ["4 -/ 6"]);
    let java = "class A { void f() {\nswitch (a) {\ncase 1 -> b();\ncase 2 -> c();\ncase 3 -> e();\n}\nd();\n} }\n";
    assert_eq!(not_taken(Java, java), ["3 -/ 4", "4 -/ 5"]);
    let js = "function f() {\ntry {\na();\n} catch (e) {\nb();\n}\nc();\n}\n";
    assert_eq!(not_taken(Js, js), ["3 -/ 5"]);
    // The last row of the last arm stays, for it can hold what follows.
    let js = js.replace("b();\n}", "b(); }");
    assert!(not_taken(Js, &js).is_empty());
    // An arm that falls through does run into the next one.
    let js = "function f() {\nswitch (a) {\ncase 1:\nb();\ncase 2:\nc();\n}\nd();\n}\n";
    assert!(not_taken(Js, js).is_empty());
}

/// Every handler of an `except*` that matches runs, also after one that raised.
#[test]
fn a_handler_of_a_group_leads_to_the_later_ones() {
    let source = "\
def f():
    try:
        a()
    except* E:
        b()
    except* F:
        raise
    except* G:
        c()
";
    let all = steps(Language::Python, source);
    for step in ["5 -> 7", "5 => 7", "5 -> 9", "5 => 9", "7 => 9"] {
        assert!(all.contains(&step.to_string()), "{step}: {all:?}");
    }
    assert!(!all.contains(&"7 -> 9".to_string()), "{all:?}");
    assert_eq!(not_taken(Language::Python, source), ["3 -/ 5"]);
    let plain = source.replace("except*", "except");
    assert_eq!(not_taken(Language::Python, &plain), ["3 -/ 5", "5 -/ 7"]);
}

#[test]
fn an_else_if_of_java_completes_where_its_arms_do() {
    let source = "\
class A { void f() {
  if (z) {
    if (a) {
      return;
    } else if (b) {
      return;
    } else {
      c();
    }
  } else {
    return;
  }
  g();
} }
";
    let all = ends(Language::Java, source);
    assert!(all.contains(&"8 -> 13".to_string()), "{all:?}");
}

/// The walk of #1131 keeps its own steps; those of `match`, `if` and jumps are the other's, which
/// is asked only for a function that has one.
#[test]
fn each_walk_has_its_steps() {
    let source = "\
def one():
    try:
        a()
    except E:
        b()
    c()
def two():
    match x:
        case 1:
            d()
        case 2:
            e()
    f()
";
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let from = |walk| parsed.exit_steps(walk).complete.keys().copied();
    assert_eq!(from(ExitWalk::Try).collect::<Vec<_>>(), [3, 5]);
    assert_eq!(from(ExitWalk::All).collect::<Vec<_>>(), [3, 5, 8, 10, 12]);
    for (line, all) in [(3, false), (6, false), (8, true), (13, true)] {
        assert!(parsed.adds_exit_steps(ExitWalk::Try, line));
        assert_eq!(parsed.adds_exit_steps(ExitWalk::All, line), all, "{line}");
    }
}
