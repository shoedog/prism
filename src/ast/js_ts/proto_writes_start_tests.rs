//! Reading B of `sufficient`: no write can reach a shared built-in object from an ordinary
//! root. `tests/proto_writes_matrix/starts/rows.jsonl` holds one row per receiver start or step
//! form, each with a Node run (`starts/run.mjs check`) that decides whether the write lands on
//! a shared built-in. Forms that do are never `sufficient`; the controls keep their grade.
use super::proto_writes::GuardState;
use crate::{ast::ParsedFile, languages::Language};
use serde::Deserialize;

const STARTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/proto_writes_matrix/starts"
);

#[derive(Deserialize)]
struct Row {
    id: String,
    file: String,
    write_line: usize,
    kind: String,
    truth: String,
    want_guard: String,
}

fn rows() -> Vec<Row> {
    std::fs::read_to_string(format!("{STARTS}/rows.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn state(name: &str) -> GuardState {
    match name {
        "none" => GuardState::None,
        "partial" => GuardState::Partial,
        "sufficient" => GuardState::Sufficient,
        other => panic!("unknown guard {other}"),
    }
}

fn grade(row: &Row) -> Vec<GuardState> {
    let source = std::fs::read_to_string(format!("{STARTS}/{}", row.file)).unwrap();
    let file = ParsedFile::parse(&row.file, &source, Language::JavaScript).unwrap();
    file.js_ts_proto_writes()
        .iter()
        .filter(|fact| fact.line == row.write_line)
        .map(|fact| fact.guard)
        .collect()
}

#[test]
fn start_rows_are_consistent_with_their_node_runs() {
    let rows = rows();
    assert!(rows.len() >= 100, "{} rows", rows.len());
    for row in &rows {
        let shared = row.kind.starts_with("shared");
        assert_eq!(
            shared,
            row.truth == "pollutes",
            "{}: truth against kind",
            row.id
        );
        // `fresh` rows are graded sufficient; `fresh-refused` rows are fresh forms the rule keeps
        // no proof of (pinned conservative), so they are graded like the shared ones.
        assert!(
            matches!(row.kind.as_str(), "fresh" | "fresh-refused") || shared,
            "{}: unknown kind {}",
            row.id,
            row.kind
        );
        assert_eq!(
            row.kind == "fresh",
            row.want_guard == "sufficient",
            "{}: only a form that is fresh and proved is sufficient",
            row.id
        );
    }
}

#[test]
fn receiver_start_forms_are_graded_by_what_they_reach() {
    let mut failures = Vec::new();
    for row in rows() {
        let got = grade(&row);
        if got != [state(&row.want_guard)] {
            failures.push(format!(
                "{} ({}): want {} got {got:?}",
                row.id, row.kind, row.want_guard
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The matrix rows graded `sufficient` keep that grade under the start rule.
#[test]
fn matrix_sufficient_rows_stay_sufficient() {
    let matrix = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/proto_writes_matrix");
    #[derive(Deserialize)]
    struct Matrix {
        id: String,
        file: String,
        write_line: usize,
        want_guard: String,
    }
    let text = std::fs::read_to_string(format!("{matrix}/rows.jsonl")).unwrap();
    let (mut seen, mut graded) = (0, 0);
    let mut failures = Vec::new();
    for row in text
        .lines()
        .map(|l| serde_json::from_str::<Matrix>(l).unwrap())
    {
        if row.want_guard != "sufficient" {
            continue;
        }
        seen += 1;
        let source = std::fs::read_to_string(format!("{matrix}/{}", row.file)).unwrap();
        let language = if row.file.ends_with(".ts") {
            Language::TypeScript
        } else {
            Language::JavaScript
        };
        let file = ParsedFile::parse(&row.file, &source, language).unwrap();
        let got: Vec<_> = file
            .js_ts_proto_writes()
            .iter()
            .filter(|fact| fact.line == row.write_line)
            .map(|fact| fact.guard)
            .collect();
        // A row whose write is no nested store has no fact to grade.
        if got.is_empty() {
            continue;
        }
        graded += 1;
        if got != [GuardState::Sufficient] {
            failures.push(format!("{}: got {got:?}", row.id));
        }
    }
    assert!(seen >= 10 && graded >= 9, "{seen} rows, {graded} graded");
    assert!(failures.is_empty(), "{failures:#?}");
}
