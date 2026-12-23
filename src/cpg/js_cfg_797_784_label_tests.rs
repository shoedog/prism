//! js-cfg slices F1 (#797) and X1 (#784), as DataFlow labels. The fixtures under
//! `tests/fixtures/js_cfg_797_784/` are the issues' repros and the RED rows of the design's truth matrix
//! (synthetic; a def tags its value with its own line, `sink(L, x)` reads on line L). RED rows are wrong
//! `exact` on the base (a339e0c13): no execution carries the value. Controls are pairs an execution does
//! carry, `exact` on the base and after.
use super::census_label_tests::{labels_of, labels_of_main_loops};
use crate::languages::Language;

macro_rules! fixture {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!(
                "../../tests/fixtures/js_cfg_797_784/",
                $name,
                ".js"
            )),
        )
    };
}

fn exact(src: &str, edge: &str) -> bool {
    labels_of(Language::JavaScript, src, edge)
        .iter()
        .any(|l| l == "exact")
}

/// (fixture, edge): the slice's RED pairs; each must lose its `exact`.
fn assert_not_exact(rows: &[((&str, &str), &str)]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter(|((_, src), edge)| exact(src, edge))
        .map(|((name, src), edge)| {
            format!(
                "{name} {edge}: {:?}",
                labels_of(Language::JavaScript, src, edge)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "still exact:\n{}", wrong.join("\n"));
}

fn assert_exact(rows: &[((&str, &str), &str)]) {
    let lost: Vec<String> = rows
        .iter()
        .filter(|((_, src), edge)| !exact(src, edge))
        .map(|((name, src), edge)| {
            format!(
                "{name} {edge}: {:?}",
                labels_of(Language::JavaScript, src, edge)
            )
        })
        .collect();
    assert!(lost.is_empty(), "lost exact:\n{}", lost.join("\n"));
}

#[test]
fn f1_constant_true_loop_rows_are_not_exact() {
    assert_not_exact(&[
        (fixture!("i797_while_true"), "x@2->x@7"),
        (fixture!("i797_for_ever"), "x@2->x@7"),
        (fixture!("L01"), "x@2->x@7"),
        (fixture!("L02"), "x@2->x@7"),
        (fixture!("L04"), "x@2->x@7"),
        (fixture!("L05"), "x@2->x@7"),
        (fixture!("L07"), "x@2->x@8"),
        (fixture!("L07"), "x@5->x@8"),
        (fixture!("L27"), "x@2->x@10"),
        (fixture!("IF-x1else-e20wtrue"), "x@4->x@12"),
        (fixture!("IF-x2noelse-e20wtrue"), "x@4->x@10"),
        (fixture!("IF-x7inelse-e20wtrue"), "x@6->x@12"),
        (fixture!("IF-x8deep-e20wtrue"), "x@5->x@16"),
        (fixture!("IF-x9elseif-e20wtrue"), "x@4->x@14"),
    ]);
}

/// Matrix row `IF-x4case`: the loop is inside a `case`, so it keeps its exit and main's wrong `exact` with it
/// (`js_loops/exit_cert.rs`). `switch` has no dispatch edges: the exit can be the only route past the case, as in
/// the second function, whose `x@2->x@10` an execution carries.
#[test]
fn f1_a_loop_inside_a_case_keeps_mains_labels() {
    assert_exact(&[
        (fixture!("IF-x4case-e20wtrue"), "x@6->x@13"),
        (
            (
                "one case, no default",
                "function f() {\n  let x = 2;\n  switch (n()) {\n    case 0:\n      while (true) {\n        x = 6;\n        if (b()) break;\n      }\n  }\n  sink(10, x);\n}\n",
            ),
            "x@2->x@10",
        ),
    ]);
}

#[test]
fn f1_controls_keep_their_exact() {
    assert_exact(&[
        (fixture!("i797_while_true"), "x@4->x@7"),
        (fixture!("i797_for_ever"), "x@4->x@7"),
        (fixture!("L01"), "x@4->x@7"),
        (fixture!("L07"), "x@2->x@4"),
        (fixture!("L07"), "x@5->x@4"),
        (fixture!("L27"), "x@5->x@10"),
        (fixture!("IF-x1else-e20wtrue"), "x@6->x@12"),
        (fixture!("IF-x1else-e20wtrue"), "x@2->x@10"),
        (fixture!("IF-x8deep-e20wtrue"), "x@7->x@16"),
    ]);
}

#[test]
fn f1_negative_rows() {
    // A test off the closed list stays two-way: the def before the loop still reaches past it.
    for header in ["while (x)", "while (1 + 0)", "while (false)"] {
        let src = format!(
            "function f(x) {{\n  let y = 2;\n  {header} {{\n    y = 4;\n    if (b()) break;\n  }}\n  sink(7, y);\n}}\n"
        );
        assert!(exact(&src, "y@2->y@7"), "{header}: {src}");
        assert!(exact(&src, "y@4->y@7"), "{header}: {src}");
    }
    // `do..while (true)`: the body always runs, the break carries its write.
    let do_true = "function f() {\n  let x = 2;\n  do {\n    x = 4;\n    if (b()) break;\n  } while (true);\n  sink(7, x);\n}\n";
    assert!(!exact(do_true, "x@2->x@7"));
    assert!(exact(do_true, "x@4->x@7"));
    // A break before the write in `while (true)`: the earlier def reaches through the break.
    let break_first = "function f() {\n  let x = 2;\n  while (true) {\n    if (b()) break;\n    x = 5;\n  }\n  sink(7, x);\n}\n";
    assert!(exact(break_first, "x@2->x@7"));
    assert!(exact(break_first, "x@5->x@7"));
}

/// An owner the plan refuses (a `try` elsewhere in it) keeps main's labels, the wrong `exact` included.
#[test]
fn f1_a_refused_owner_keeps_mains_labels() {
    let src = "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (b()) break;\n  }\n  sink(7, x);\n  try {\n    t();\n  } catch (e) {\n  }\n}\n";
    for edge in ["x@2->x@7", "x@4->x@7"] {
        assert_eq!(
            labels_of(Language::JavaScript, src, edge),
            labels_of_main_loops(Language::JavaScript, src, edge),
            "{edge}"
        );
    }
    assert!(exact(src, "x@2->x@7"), "main's residual stands");
}

/// X1 STOPPED (not implemented on this branch): the `StatementLookup` rule (option (b)) moves only the
/// OUTER owner's label. The nested callable's own owner still labels these pairs `exact`, because the file's
/// CFG holds the outer owner's edge from line 2 (`a()`) to line 4 (`b()`), both also statement lines of the
/// nested arrow, so its RD has a route 2 -> 4 around the overwrite on line 3 (the tree-straddling foreign
/// edge residual). The rule also moved other labels (arrow-body matrix `sameline` -> `cfg_incomplete`, design
/// matrix A04, A06). Kept as the RED row of the follow-up.
#[test]
#[ignore = "#784: X1 (lookup rule) stopped at its gate; see the doc comment"]
fn x1_nested_callable_endpoints_are_not_exact() {
    assert_not_exact(&[
        (fixture!("A01"), "x@2->x@4"),
        (fixture!("i784_array_body"), "t@2->t@4"),
    ]);
}

#[test]
fn x1_controls() {
    // Outer edges around a nested callback keep their exact.
    let outer = "function f() {\n  let x = 2;\n  g(() => { h(); });\n  sink(4, x);\n}\n";
    assert!(exact(outer, "x@2->x@4"));
    // A nested callable's own owner still labels its edges.
    let inner =
        "function f() {\n  function g() {\n    var y = 3;\n    sink(4, y);\n  }\n  return g;\n}\n";
    assert!(exact(inner, "y@3->y@4"));
}
