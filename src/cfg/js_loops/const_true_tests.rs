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
        "for (let i = 0; ; i++)",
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
    let src = "function f(n) {\n  let x = 2;\n  while (n-- > 0) {\n    for (;;) {\n      x = 5;\n      if (b()) break;\n    }\n  }\n  sink(9, x);\n}\n";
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
    let src = "function f(n) {\n  let x = 2;\n  while (n-- > 0) {\n    do {\n      x = 5;\n      if (b()) break;\n    } while (true);\n  }\n  sink(9, x);\n}\n";
    assert!(admitted(src));
    let e = edges(src);
    assert!(!e.contains(&(7, 3)), "no condition completion, {e:?}");
    assert!(e.contains(&(6, 3)), "break -> outer continue point, {e:?}");
    assert!(e.contains(&(7, 5)), "condition -> body entry, {e:?}");
    assert!(e.contains(&(3, 9)), "outer header exit kept, {e:?}");
    // Control: a two-way `do` condition completes the outer body.
    assert!(edges(&src.replace("while (true)", "while (c())")).contains(&(7, 3)));
}
