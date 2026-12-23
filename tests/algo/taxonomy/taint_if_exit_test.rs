//! What a default review reaches after, and in the arms of, an `if` whose other arms leave (#1151).
//!
//! The rows of `tests/fixtures/taint_if_exit/<language>.txt` read as those of
//! `taint_try_exit_test`. The Python, JavaScript and C++ answers come from running the programs,
//! and so do those of C, as C++; those of the checks (`G..`), of whole new handlers (`Y..`) and of
//! Go from reading them; the Java ones are inferred from the same shapes in JavaScript. `RED` rows
//! fail on the head of #1131. Go has these edges in its graph: its rows only pin what holds.

use crate::common::*;
use crate::taint_try_exit_test::check;

const PYTHON: &str = include_str!("../../fixtures/taint_if_exit/py.txt");
const PYTHON_NEW_CODE: &str = include_str!("../../fixtures/taint_if_exit/py_new_code.txt");
const PYTHON_CHECKS: &str = include_str!("../../fixtures/taint_if_exit/py_checks.txt");
const JAVASCRIPT: &str = include_str!("../../fixtures/taint_if_exit/js.txt");
const JAVASCRIPT_NEW_CODE: &str = include_str!("../../fixtures/taint_if_exit/js_new_code.txt");
const JAVA: &str = include_str!("../../fixtures/taint_if_exit/java.txt");
const JAVA_CHAINS: &str = include_str!("../../fixtures/taint_if_exit/java_chains.txt");
const GO: &str = include_str!("../../fixtures/taint_if_exit/go.txt");
const CPP: &str = include_str!("../../fixtures/taint_if_exit/cpp.txt");
const C: &str = include_str!("../../fixtures/taint_if_exit/c.txt");

/// An `elif` is no check to the review: what stands behind it is reported, protected or not (the
/// `C` rows; their answers come from reading the condition).
#[test]
fn rows_of_elif_checks() {
    check(PYTHON_CHECKS, "app.py", Language::Python, true, 6);
    check(PYTHON_CHECKS, "app.py", Language::Python, false, 6);
}

/// An `else if` of Java that ends an arm or a `case` (the `J` rows).
#[test]
fn rows_of_java_chains() {
    check(JAVA_CHAINS, "A.java", Language::Java, true, 3);
    check(JAVA_CHAINS, "A.java", Language::Java, false, 5);
}

#[test]
fn red_python_rows() {
    check(PYTHON, "app.py", Language::Python, true, 22);
}

#[test]
fn keep_python_rows() {
    check(PYTHON, "app.py", Language::Python, false, 17);
}

#[test]
fn red_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, true, 10);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, true, 10);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, true, 10);
}

#[test]
fn keep_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, false, 27);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, false, 27);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, false, 27);
}

#[test]
fn red_java_rows() {
    check(JAVA, "A.java", Language::Java, true, 16);
}

#[test]
fn keep_java_rows() {
    check(JAVA, "A.java", Language::Java, false, 12);
}

#[test]
fn red_c_and_cpp_rows() {
    check(CPP, "a.cpp", Language::Cpp, true, 9);
    check(C, "a.c", Language::C, true, 2);
}

#[test]
fn keep_c_and_cpp_rows() {
    check(CPP, "a.cpp", Language::Cpp, false, 21);
    check(C, "a.c", Language::C, false, 3);
}

#[test]
fn keep_go_rows() {
    check(GO, "a.go", Language::Go, false, 3);
}

/// Whole new handlers: every line is changed (the `Y` rows).
#[test]
fn rows_of_new_code() {
    check(PYTHON_NEW_CODE, "app.py", Language::Python, true, 4);
    check(PYTHON_NEW_CODE, "app.py", Language::Python, false, 5);
    check(JAVASCRIPT_NEW_CODE, "a.js", Language::JavaScript, true, 0);
    check(JAVASCRIPT_NEW_CODE, "a.js", Language::JavaScript, false, 4);
    check(JAVASCRIPT_NEW_CODE, "a.ts", Language::TypeScript, true, 0);
    check(JAVASCRIPT_NEW_CODE, "a.ts", Language::TypeScript, false, 4);
}
