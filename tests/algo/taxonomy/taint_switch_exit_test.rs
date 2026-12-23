//! What a default review reaches after, and in the arms of, a `switch` or `match`, and where
//! `break` and `continue` lead (#1137).
//!
//! The rows of `tests/fixtures/taint_switch_exit/<language>.txt` read as those of
//! `taint_try_exit_test`. The Python, JavaScript and C++ answers come from running the programs,
//! those of the checks (`G..`), of whole new handlers (`Y..`), of Go and of the arrow form of Java
//! from reading them; the other Java ones are inferred from the same shapes in JavaScript. `RED`
//! rows fail on the head of #1131. C++ and Go have the edges in their graph: their rows only pin
//! what holds.

use crate::common::*;
use crate::taint_try_exit_test::check;

const PYTHON: &str = include_str!("../../fixtures/taint_switch_exit/py.txt");
const PYTHON_NEW_CODE: &str = include_str!("../../fixtures/taint_switch_exit/py_new_code.txt");
const PYTHON_PATTERNS: &str = include_str!("../../fixtures/taint_switch_exit/py_patterns.txt");
const PYTHON_WALKS: &str = include_str!("../../fixtures/taint_switch_exit/py_walks.txt");
const JAVASCRIPT: &str = include_str!("../../fixtures/taint_switch_exit/js.txt");
const JAVASCRIPT_NEW_CODE: &str = include_str!("../../fixtures/taint_switch_exit/js_new_code.txt");
const JAVASCRIPT_JUMPS: &str = include_str!("../../fixtures/taint_switch_exit/js_jumps.txt");
const JAVA: &str = include_str!("../../fixtures/taint_switch_exit/java.txt");
const JAVA_JUMPS: &str = include_str!("../../fixtures/taint_switch_exit/java_jumps.txt");
const GO: &str = include_str!("../../fixtures/taint_switch_exit/go.txt");
const CPP: &str = include_str!("../../fixtures/taint_switch_exit/cpp.txt");

#[test]
fn red_python_rows() {
    check(PYTHON, "app.py", Language::Python, true, 24);
}

#[test]
fn keep_python_rows() {
    check(PYTHON, "app.py", Language::Python, false, 25);
}

/// The patterns that take every value (the `M` rows) and the jumps in the `else` of a loop, which
/// belong to the loop around it (the `E` rows).
#[test]
fn rows_of_patterns_and_loop_else() {
    check(PYTHON_PATTERNS, "app.py", Language::Python, true, 20);
    check(PYTHON_PATTERNS, "app.py", Language::Python, false, 5);
}

/// What the walk of #1131 reports stays, also where the steps of a `match` would let a check in
/// front of the changed line silence it.
#[test]
fn a_finding_of_an_earlier_walk_stays() {
    check(PYTHON_WALKS, "app.py", Language::Python, false, 1);
}

#[test]
fn red_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, true, 30);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, true, 30);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, true, 30);
}

#[test]
fn keep_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, false, 23);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, false, 23);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, false, 23);
}

#[test]
fn red_java_rows() {
    check(JAVA, "A.java", Language::Java, true, 36);
}

#[test]
fn keep_java_rows() {
    check(JAVA, "A.java", Language::Java, false, 17);
}

#[test]
fn keep_cpp_rows() {
    check(CPP, "a.cpp", Language::Cpp, false, 43);
}

#[test]
fn keep_go_rows() {
    check(GO, "a.go", Language::Go, false, 2);
}

/// Labels, loops and a `break` in a `finally` (the `L` rows; those of Python are with the others).
#[test]
fn rows_of_jumps() {
    check(JAVASCRIPT_JUMPS, "a.js", Language::JavaScript, true, 3);
    check(JAVASCRIPT_JUMPS, "a.js", Language::JavaScript, false, 8);
    check(JAVASCRIPT_JUMPS, "a.ts", Language::TypeScript, true, 3);
    check(JAVASCRIPT_JUMPS, "a.ts", Language::TypeScript, false, 8);
    check(JAVA_JUMPS, "A.java", Language::Java, true, 9);
    check(JAVA_JUMPS, "A.java", Language::Java, false, 2);
}

/// Whole new handlers: every line is changed (the `Y` rows).
#[test]
fn rows_of_new_code() {
    check(PYTHON_NEW_CODE, "app.py", Language::Python, true, 2);
    check(PYTHON_NEW_CODE, "app.py", Language::Python, false, 2);
    check(JAVASCRIPT_NEW_CODE, "a.js", Language::JavaScript, true, 2);
    check(JAVASCRIPT_NEW_CODE, "a.js", Language::JavaScript, false, 2);
    check(JAVASCRIPT_NEW_CODE, "a.ts", Language::TypeScript, true, 2);
    check(JAVASCRIPT_NEW_CODE, "a.ts", Language::TypeScript, false, 2);
}
