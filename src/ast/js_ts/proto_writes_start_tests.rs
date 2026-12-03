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
    assert!(rows.len() >= 20, "{} rows", rows.len());
    for row in &rows {
        let shared = row.kind.starts_with("shared");
        assert_eq!(
            shared,
            row.truth == "pollutes",
            "{}: truth against kind",
            row.id
        );
        assert_eq!(
            shared,
            row.want_guard != "sufficient",
            "{}: a form that reaches a shared built-in is never sufficient",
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
