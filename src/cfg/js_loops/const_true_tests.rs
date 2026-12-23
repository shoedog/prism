//! #797 (slice F1 of the js-cfg design): an ADMITTED loop tree emits no header -> `after(loop)` exit for a
//! loop whose test is certified constant-true (absent, `true`, a non-zero number literal, `!0`, `!false`,
//! under parentheses); a `do` condition of that form has no condition -> `after` edge either. A `break`
//! still reaches `after(loop)`. Every other test stays two-way, and an owner the plan refuses keeps main's
//! geometry. Each source has its function header on line 1.
use crate::ast::ParsedFile;
use crate::cfg::build_cfg_edges;
use crate::languages::Language;
use std::collections::BTreeSet;

fn edges(src: &str) -> BTreeSet<(usize, usize)> {
    let parsed = ParsedFile::parse("a.js", src, Language::JavaScript).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{src}");
    build_cfg_edges(&parsed)
        .into_iter()
        .map(|e| (e.from_line, e.to_line))
        .collect()
}

fn main_edges(src: &str) -> BTreeSet<(usize, usize)> {
    crate::cfg::js_loops::with_main_loop_cfg(|| edges(src))
}

fn admitted(src: &str) -> bool {
    let parsed = ParsedFile::parse("a.js", src, Language::JavaScript).unwrap();
    parsed.js_loop_plan().verdicts[0].why.is_none()
}

/// `while`/`for` header on line 3, body `x = 4; if (b()) break;`, the code after the loop on line 7.
fn break_loop(header: &str) -> String {
    format!("function f() {{\n  let x = 2;\n  {header} {{\n    x = 4;\n    if (b()) break;\n  }}\n  sink(7, x);\n}}\n")
}

#[test]
fn a_constant_true_test_has_no_header_exit_and_its_break_reaches_after() {
    for header in [
        "while (true)",
        "for (;;)",
        "while (1)",
        "while (!0)",
        "while (!false)",
        "while ((true))",
        "while (( !0 ))",
        "while (0x1)",
        "for (; ; i++)",
        "for (; true; )",
    ] {
        let src = break_loop(header);
        assert!(admitted(&src), "{header}: the tree is admitted");
        let e = edges(&src);
        assert!(!e.contains(&(3, 7)), "{header}: no header exit, {e:?}");
        assert!(
            e.contains(&(5, 7)),
            "{header}: the break reaches after(loop), {e:?}"
        );
        assert!(
            e.contains(&(5, 3)),
            "{header}: the body still repeats, {e:?}"
        );
    }
}

#[test]
fn a_test_off_the_closed_list_stays_two_way() {
    for header in [
        "while (x)",
        "while (1 + 0)",
        "while (0)",
        "while (!1)",
        "while (false)",
        "while (\"a\")",
        "while (!!1)",
        "while (true && x)",
        "for (; i < n; )",
    ] {
        let src = break_loop(header);
        assert!(admitted(&src), "{header}: the tree is admitted");
        let e = edges(&src);
        assert!(e.contains(&(3, 7)), "{header}: header exit kept, {e:?}");
        assert!(e.contains(&(5, 7)), "{header}: break edge, {e:?}");
    }
}

#[test]
fn a_do_with_a_constant_true_condition_has_no_condition_exit() {
    let src = "function f() {\n  let x = 2;\n  do {\n    x = 4;\n    if (b()) break;\n  } while (true);\n  sink(7, x);\n}\n";
    assert!(admitted(src));
    let e = edges(src);
    assert!(!e.contains(&(6, 7)), "no condition exit, {e:?}");
    assert!(!e.contains(&(3, 7)), "no header exit, {e:?}");
    assert!(e.contains(&(5, 7)), "break, {e:?}");
    assert!(e.contains(&(6, 4)), "condition -> body entry, {e:?}");
    // Control: a two-way `do` condition keeps its exit.
    let two_way = src.replace("while (true)", "while (c())");
    assert!(edges(&two_way).contains(&(6, 7)));
}

#[test]
fn a_constant_true_loop_left_only_by_return_has_no_route_past_it() {
    let src = "function f() {\n  let x = 2;\n  while (true) {\n    sink(4, x);\n    x = 5;\n    if (b()) return;\n  }\n  sink(8, x);\n}\n";
    assert!(admitted(src));
    let e = edges(src);
    assert!(!e.iter().any(|&(_, to)| to == 8), "line 8 is dead, {e:?}");
}

#[test]
fn a_nested_constant_true_loop_exits_only_through_its_break() {
    // The inner loop's exit would be the outer continue point (line 3): only the break reaches it.
    let src = "function f(n) {\n  let x = 2;\n  while (n > 0) {\n    for (;;) {\n      x = 5;\n      if (b()) break;\n    }\n  }\n  sink(9, x);\n}\n";
    assert!(admitted(src));
    let e = edges(src);
    assert!(!e.contains(&(4, 3)), "inner header exit gone, {e:?}");
    assert!(
        e.contains(&(6, 3)),
        "inner break -> outer continue point, {e:?}"
    );
    assert!(e.contains(&(3, 9)), "outer header exit kept, {e:?}");
}

#[test]
fn an_owner_the_plan_refuses_keeps_mains_edges() {
    // A `try` anywhere in the owner refuses it whole (TryFlow): main's header exit is its only route out.
    let src = "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (b()) break;\n  }\n  sink(7, x);\n  try {\n    t();\n  } catch (e) {\n  }\n}\n";
    assert!(!admitted(src));
    let e = edges(src);
    assert_eq!(e, main_edges(src));
    assert!(e.contains(&(3, 7)), "main's exit stays, {e:?}");
}

#[test]
fn a_nested_constant_true_do_is_no_completion_of_the_outer_body() {
    // The `do` ends the outer body: its condition (line 7) never completes, only the break reaches the
    // outer continue point.
    let src = "function f(n) {\n  let x = 2;\n  while (n > 0) {\n    do {\n      x = 5;\n      if (b()) break;\n    } while (true);\n  }\n  sink(9, x);\n}\n";
    assert!(admitted(src));
    let e = edges(src);
    assert!(!e.contains(&(7, 3)), "no condition completion, {e:?}");
    assert!(e.contains(&(6, 3)), "break -> outer continue point, {e:?}");
    assert!(e.contains(&(7, 5)), "condition -> body entry, {e:?}");
    assert!(e.contains(&(3, 9)), "outer header exit kept, {e:?}");
    // Control: a two-way `do` condition completes the outer body.
    assert!(edges(&src.replace("while (true)", "while (c())")).contains(&(7, 3)));
}

/// A decimal literal is a double: `1e-4000` underflows to zero, `5e-324` is the smallest positive one.
#[test]
fn a_parsed_literal_that_underflows_is_no_constant_true_test() {
    let e = edges(&break_loop("while (1e-4000)"));
    assert!(e.contains(&(3, 7)), "header exit kept, {e:?}");
    let e = edges(&break_loop("while (5e-324)"));
    assert!(!e.contains(&(3, 7)), "no header exit, {e:?}");
    assert!(e.contains(&(5, 7)), "break, {e:?}");
}

/// `exit_cert`: a constant-true loop with a way out the CFG does not draw, or a write its node may skip, keeps
/// its header exit (line 3 -> the code after the loop), as main does. Each body starts on line 4.
#[test]
fn a_loop_with_an_undrawn_way_out_keeps_its_header_exit() {
    let mut wrong = Vec::new();
    for (name, label, body) in [
        ("escaped jump", "outer: ", "    if (b()) break \\u006futer;\n"),
        ("escaped jump, braced", "outer: ", "    if (b()) break \\u{6f}uter;\n"),
        ("escaped declaration", "\\u006futer: ", "    if (b()) break outer;\n"),
        ("stacked continue", "p: q: ", "    if (b()) continue p;\n    break;\n"),
        ("switch", "", "    switch (n()) {\n      default:\n        g();\n    }\n    break;\n"),
        ("switch in an inner loop", "", "    while (c()) {\n      switch (n()) {\n        case 1:\n          g();\n      }\n    }\n    break;\n"),
        ("rebinding inner iterator", "", "    for (x of xs) {\n      g();\n    }\n    break;\n"),
        ("var inner iterator", "", "    for (var y of xs) {\n      g();\n    }\n    break;\n"),
        ("one-line conditional write", "", "    if (c()) x = 4;\n    break;\n"),
        ("short-circuit write", "", "    c() && x++;\n    break;\n"),
        ("short-circuit delete", "", "    c() && delete o.x;\n    break;\n"),
        ("inner update", "", "    for (; c(); x++) {\n      g();\n    }\n    break;\n"),
        ("logical assignment", "", "    x ||= 4;\n    break;\n"),
        ("empty arm", "", "    if (c()) {\n    } else {\n      g();\n    }\n    break;\n"),
        ("arm holding an empty block", "", "    if (c()) {\n      {}\n    } else {\n      return;\n    }\n    break;\n"),
        ("unbraced arm", "", "    if (c())\n      void g();\n    else\n      return;\n    break;\n"),
        ("arm ending in an `if`", "", "    if (c()) {\n      if (b()) {\n        g();\n      }\n    } else {\n      continue;\n    }\n    break;\n"),
        ("initializer of an inner `for`", "", "    for (let i = 0; c(); ) {\n      g();\n    }\n    break;\n"),
        ("condition write", "", "    if (x--) {\n      g();\n    }\n    break;\n"),
        ("joined line", "", "    if (c()) break; g();\n    break;\n"),
    ] {
        for (open, close) in [("while (true) {", "}"), ("for (;;) {", "}")] {
            let src = format!("function f(o, xs) {{\n  let x = 2;\n  {label}{open}\n{body}  {close}\n  sink(x);\n}}\n");
            let after = 5 + body.lines().count();
            if !admitted(&src) || !edges(&src).contains(&(3, after)) {
                wrong.push(format!("{name} ({open})"));
            }
        }
    }
    assert!(wrong.is_empty(), "header exit left out: {wrong:#?}");
    // Two equal escaped spellings draw the jump, but the write census refuses an owner that holds an escape.
    let both = "function f() {\n  let x = 2;\n  \\u006futer: while (true) {\n    if (b()) break \\u006futer;\n  }\n  sink(x);\n}\n";
    assert!(admitted(both));
    assert!(edges(both).contains(&(4, 6)) && edges(both).contains(&(3, 6)));
    // An empty body: the header exit is the owner's only edge.
    let empty = "function f(x) {\n  for (;; g(x)) {}\n  h();\n}\n";
    assert!(admitted(empty));
    assert_eq!(edges(empty), BTreeSet::from([(2, 3)]));
}
