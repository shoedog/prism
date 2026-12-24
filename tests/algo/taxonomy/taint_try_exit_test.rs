//! What a default review reaches after, and around, a `try` (#1131).
//!
//! `tests/fixtures/taint_try_exit/<language>.txt` (Python: `py_new_code.txt` too) holds one
//! program per row. The lines marked
//! `@seed` are the diff; without one every line is, as in a new file. Every sink line says what the
//! review must do and, by the word, whether that is right:
//!
//! - `@found`: the value can arrive and the sink is reported;
//! - `@silent`: it cannot, and nothing is reported;
//! - `@missed`: it can, but the sink stays silent (a known limit);
//! - `@found-dead`: it cannot, but the sink is reported (a known limit): in a `KEEP` row by main
//!   too, in a `RED` row newly.
//!
//! The Python, JavaScript and C++ answers come from running the programs; the Java ones are
//! inferred from the same shapes in Python, and a row marked "parse only" does not compile.
//! `RED` rows fail on main at ca13ff341; `KEEP` rows pin what must not move.

use crate::common::*;

struct Row {
    name: String,
    red: bool,
    source: String,
}

fn rows(text: &str) -> Vec<Row> {
    text.split("=== ")
        .skip(1)
        .map(|row| {
            let (head, source) = row.split_once('\n').unwrap();
            let (kind, name) = head.split_once(' ').unwrap();
            assert!(matches!(kind, "RED" | "KEEP"), "{head}");
            Row {
                name: name.to_string(),
                red: kind == "RED",
                source: source.to_string(),
            }
        })
        .collect()
}

fn marked(source: &str, marks: &[&str]) -> BTreeSet<usize> {
    let numbered = source.lines().enumerate();
    numbered
        .filter(|(_, line)| {
            let mut words = line.split_whitespace();
            words.any(|word| word.strip_prefix('@').is_some_and(|m| marks.contains(&m)))
        })
        .map(|(row, _)| row + 1)
        .collect()
}

fn sinks(path: &str, language: Language, source: &str) -> BTreeSet<usize> {
    let mut diff_lines = marked(source, &["seed"]);
    if diff_lines.is_empty() {
        diff_lines = (1..=source.lines().count()).collect();
    }
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines,
        }],
    };
    let config = SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint);
    let result = algorithms::run_slicing_compat(&files, &diff, &config, None).unwrap();
    let found = result.findings.iter();
    found
        .filter(|f| f.category.as_deref() == Some("taint_sink"))
        .map(|f| f.line)
        .collect()
}

#[track_caller]
pub(crate) fn check(text: &str, path: &str, language: Language, red: bool, count: usize) {
    let rows: Vec<Row> = rows(text).into_iter().filter(|r| r.red == red).collect();
    assert_eq!(rows.len(), count, "rows of {path}");
    let mut wrong = Vec::new();
    for row in rows {
        let want = marked(&row.source, &["found", "found-dead"]);
        let all = marked(&row.source, &["found", "found-dead", "silent", "missed"]);
        assert!(!all.is_empty(), "no sink in {}", row.name);
        let got = sinks(path, language, &row.source);
        if got != want {
            let source = &row.source;
            wrong.push(format!(
                "{}: got {got:?}, want {want:?}\n{source}",
                row.name
            ));
        }
    }
    let n = wrong.len();
    assert!(wrong.is_empty(), "{n} rows differ\n{}", wrong.join("\n"));
}

const PYTHON: &str = include_str!("../../fixtures/taint_try_exit/py.txt");
const PYTHON_NEW_CODE: &str = include_str!("../../fixtures/taint_try_exit/py_new_code.txt");
const PYTHON_GROUPS: &str = include_str!("../../fixtures/taint_try_exit/py_groups.txt");
const JAVASCRIPT: &str = include_str!("../../fixtures/taint_try_exit/js.txt");
const JAVA: &str = include_str!("../../fixtures/taint_try_exit/java.txt");
const GO: &str = include_str!("../../fixtures/taint_try_exit/go.txt");
const CPP: &str = include_str!("../../fixtures/taint_try_exit/cpp.txt");

#[test]
fn red_python_rows() {
    check(PYTHON, "app.py", Language::Python, true, 62);
}

#[test]
fn keep_python_rows() {
    check(PYTHON, "app.py", Language::Python, false, 94);
}

/// The handlers of an `except*` (the `X` rows): each one that matches runs, also after one that
/// raised.
#[test]
fn rows_of_except_groups() {
    check(PYTHON_GROUPS, "app.py", Language::Python, true, 3);
    check(PYTHON_GROUPS, "app.py", Language::Python, false, 10);
}

/// New code (the `Y` rows): every line is changed, but in `Y09` and `Y10` the marked ones.
#[test]
fn red_python_rows_of_new_code() {
    check(PYTHON_NEW_CODE, "app.py", Language::Python, true, 7);
}

#[test]
fn keep_python_rows_of_new_code() {
    check(PYTHON_NEW_CODE, "app.py", Language::Python, false, 8);
}

#[test]
fn red_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, true, 51);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, true, 51);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, true, 51);
}

#[test]
fn keep_javascript_rows() {
    check(JAVASCRIPT, "a.js", Language::JavaScript, false, 73);
    check(JAVASCRIPT, "a.ts", Language::TypeScript, false, 73);
    check(JAVASCRIPT, "a.tsx", Language::Tsx, false, 73);
}

#[test]
fn red_java_rows() {
    check(JAVA, "A.java", Language::Java, true, 44);
}

#[test]
fn keep_java_rows() {
    check(JAVA, "A.java", Language::Java, false, 35);
}

#[test]
fn red_cpp_rows() {
    check(CPP, "a.cpp", Language::Cpp, true, 36);
}

#[test]
fn keep_cpp_rows() {
    check(CPP, "a.cpp", Language::Cpp, false, 30);
}

/// Go has no `try`: its checks keep main's answer.
#[test]
fn keep_go_rows() {
    check(GO, "a.go", Language::Go, false, 3);
}
