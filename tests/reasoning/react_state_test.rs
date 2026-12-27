//! `taint-reaches` follows a React state setter to the reads of the state (#1256).
//!
//! `tests/fixtures/react_state.json` holds complete programs with the seed line, the sink line,
//! the verdict before and after the change, the mark, the proven sanitizers of the answer with a
//! sink and the new `(line, name)` pairs of the answer without one.

use std::collections::BTreeSet;

use super::taint_reaches_test::{fixture, Fixture};
use prism::navigation::types::{Evidence, SymbolRef};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Row {
    name: String,
    group: String,
    file: String,
    source: String,
    seed_line: usize,
    sink_line: usize,
    before: String,
    after: String,
    #[serde(default)]
    through_state: bool,
    #[serde(default)]
    sanitized_by: Option<Vec<String>>,
    #[serde(default)]
    added: Vec<(usize, String)>,
}

fn rows() -> Vec<Row> {
    serde_json::from_str(include_str!("../fixtures/react_state.json")).expect("fixtures")
}

fn loc(file: &str, line: usize) -> SeedSpec {
    SeedSpec::Loc {
        file: file.into(),
        line,
    }
}

fn marked(value: &Value) -> bool {
    value["through_state"] == Value::Bool(true)
}

/// The verdict with a sink, whether a shown path is marked, and the proven sanitizers.
fn witness(fixture: &Fixture, row: &Row) -> (String, bool, BTreeSet<String>) {
    let sinks = [loc(&row.file, row.sink_line)];
    let evidence = taint_reaches(
        &fixture.session,
        &[loc(&row.file, row.seed_line)],
        Some(&sinks),
    )
    .expect("witness mode");
    let reasoning = evidence.reasoning.as_ref().expect("summary");
    let verdict = format!("{:?}", reasoning.reachability.expect("aggregate"));
    let mut through = false;
    let mut sanitized = BTreeSet::new();
    for source in reasoning.per_sink.iter().flat_map(|sink| &sink.sources) {
        through |= marked(&serde_json::to_value(source).unwrap());
        sanitized.extend(source.sanitized_by.iter().map(|s| s.callee_text.clone()));
    }
    (verdict, through, sanitized)
}

fn frontier(fixture: &Fixture, row: &Row) -> Evidence {
    taint_reaches(&fixture.session, &[loc(&row.file, row.seed_line)], None).expect("frontier")
}

/// The `(line, name)` pairs of the answer without a sink that only a marked item has.
fn new_pairs(evidence: &Evidence) -> Vec<(usize, String)> {
    let (mut with_mark, mut without) = (BTreeSet::new(), BTreeSet::new());
    for item in &evidence.items {
        let name = match &item.symbol {
            Some(SymbolRef::Variable { path, .. }) => path.clone(),
            other => format!("{other:?}"),
        };
        let why = serde_json::to_value(&item.why).unwrap();
        let through = why
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| marked(&reason["Reasoning"]["TaintedBy"]));
        let pair = (item.location.start_line, name);
        match through {
            true => with_mark.insert(pair),
            false => without.insert(pair),
        };
    }
    with_mark.difference(&without).cloned().collect()
}

fn check(group: &str, count: usize) {
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|row| row.group == group)
        .collect();
    assert_eq!(rows.len(), count, "{group}: rows");
    let mut failures = Vec::new();
    for row in &rows {
        let fixture = fixture(&[(row.file.as_str(), row.source.as_str())]);
        let (verdict, through, sanitized) = witness(&fixture, row);
        let mut added = row.added.clone();
        added.sort();
        let new = new_pairs(&frontier(&fixture, row));
        let want_sanitized: Option<BTreeSet<String>> = row
            .sanitized_by
            .as_ref()
            .map(|list| list.iter().cloned().collect());
        let mut wrong = Vec::new();
        if verdict != row.after {
            wrong.push(format!(
                "verdict {verdict}, want {} (before: {})",
                row.after, row.before
            ));
        }
        if through != row.through_state {
            wrong.push(format!("through_state {through}"));
        }
        if new != added {
            wrong.push(format!("added {new:?}, want {added:?}"));
        }
        if want_sanitized.is_some_and(|want| want != sanitized) {
            wrong.push(format!("sanitized_by {sanitized:?}"));
        }
        if !wrong.is_empty() {
            failures.push(format!("{}: {}", row.name, wrong.join("; ")));
        }
    }
    assert!(
        failures.is_empty(),
        "{group}: {} of {} rows\n{}",
        failures.len(),
        rows.len(),
        failures.join("\n")
    );
}

#[test]
fn a_state_reaches_the_reads_of_its_binding() {
    check("reached", 27);
}

#[test]
fn a_sanitizer_on_the_way_through_a_state() {
    check("sanitizer", 7);
}

#[test]
fn programs_the_rule_does_not_admit() {
    check("control", 26);
}

#[test]
fn known_limits_keep_their_answer() {
    check("limit", 20);
}
