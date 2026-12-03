//! Reading B of `sufficient`: no write can reach a shared built-in object from an ordinary
//! root. `tests/proto_writes_matrix/starts/rows.jsonl` holds one row per receiver start or step
//! form, each labelled by a Node run (`node run.mjs gen && node run.mjs check` in `starts/`, run
//! by hand: it is not part of `cargo test` or CI) that decides whether the write lands on a
//! shared built-in. Forms that do are never `sufficient`; the controls keep their grade.
use super::proto_writes::GuardState;
use crate::{ast::ParsedFile, languages::Language};
use serde::Deserialize;
use std::collections::BTreeMap;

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
    /// The grade of every other fact of the file, by line (a store inside the walk).
    #[serde(default)]
    others: BTreeMap<usize, String>,
    /// The `.ts` twin a `.tsx` case is run as (truth only).
    #[serde(default)]
    truth_file: Option<String>,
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

/// The grades of the facts on the row's write line, and of every other fact of the file by line.
fn grade(row: &Row) -> (Vec<GuardState>, BTreeMap<usize, Vec<GuardState>>) {
    let source = std::fs::read_to_string(format!("{STARTS}/{}", row.file)).unwrap();
    let language = match row.file.rsplit('.').next() {
        Some("ts") => Language::TypeScript,
        Some("tsx") => Language::Tsx,
        _ => Language::JavaScript,
    };
    let file = ParsedFile::parse(&row.file, &source, language).unwrap();
    let facts = file.js_ts_proto_writes();
    let write = facts
        .iter()
        .filter(|fact| fact.line == row.write_line)
        .map(|fact| fact.guard)
        .collect();
    let mut others: BTreeMap<usize, Vec<GuardState>> = BTreeMap::new();
    for fact in facts.iter().filter(|fact| fact.line != row.write_line) {
        others.entry(fact.line).or_default().push(fact.guard);
    }
    (write, others)
}

#[test]
fn start_row_labels_are_consistent() {
    let rows = rows();
    assert!(rows.len() >= 100, "{} rows", rows.len());
    for row in &rows {
        // A `known-limit` row pins a documented gap: the form pollutes in Node and is graded
        // `sufficient` today (issue #1025). Nothing else is graded sufficient while it pollutes.
        if row.kind == "known-limit" {
            assert_eq!(row.truth, "pollutes", "{}: a known limit pollutes", row.id);
            assert_eq!(
                row.want_guard, "sufficient",
                "{}: a known limit is graded sufficient",
                row.id
            );
            continue;
        }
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

/// A case file without a row would hold facts nothing grades.
#[test]
fn every_case_file_belongs_to_a_row() {
    let named: std::collections::BTreeSet<String> = rows()
        .into_iter()
        .flat_map(|row| [Some(row.file), row.truth_file])
        .flatten()
        .collect();
    let mut orphans = Vec::new();
    for entry in std::fs::read_dir(format!("{STARTS}/cases")).unwrap() {
        let name = format!("cases/{}", entry.unwrap().file_name().to_string_lossy());
        if !named.contains(&name) {
            orphans.push(name);
        }
    }
    assert!(orphans.is_empty(), "{orphans:?}");
}

#[test]
fn receiver_start_forms_are_graded_by_what_they_reach() {
    let mut failures = Vec::new();
    for row in rows() {
        let (got, others) = grade(&row);
        if got != [state(&row.want_guard)] {
            failures.push(format!(
                "{} ({}): want {} got {got:?}",
                row.id, row.kind, row.want_guard
            ));
        }
        // Every other fact of the file is accounted for: the row lists its grade, or it fails.
        let want: BTreeMap<usize, Vec<GuardState>> = row
            .others
            .iter()
            .map(|(line, guard)| (*line, vec![state(guard)]))
            .collect();
        if others != want {
            failures.push(format!(
                "{} ({}): other facts want {want:?} got {others:?}",
                row.id, row.kind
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

fn graded(
    source: &str,
) -> (
    Vec<GuardState>,
    std::collections::BTreeMap<&'static str, usize>,
) {
    let file = ParsedFile::parse("case.js", source, Language::JavaScript).unwrap();
    let states = file.js_ts_proto_writes().iter().map(|f| f.guard).collect();
    (states, file.js_ts_proto_write_guard_refusals())
}

#[test]
fn the_name_forms_are_capped_at_partial() {
    let deny = "function put(root, raw, field) {
  const key = String(raw);
  if (key === '__proto__' || key === 'constructor') return;
  root[key][field] = 1;
}";
    let (states, refusals) = graded(deny);
    assert_eq!(states, [GuardState::Partial]);
    assert_eq!(refusals.get("deny_list_builtin"), Some(&1));
    let header = include_str!("../../../tests/proto_writes_matrix/cases/g28.js");
    let (states, refusals) = graded(header);
    assert!(states.contains(&GuardState::Partial) && !states.contains(&GuardState::Sufficient));
    assert_eq!(refusals.get("header_scratch_builtin"), Some(&1));
}

#[test]
fn an_unproved_start_caps_sufficient_and_a_fresh_start_does_not() {
    let allow = include_str!("../../../tests/proto_writes_matrix/cases/t2-073.js");
    let (states, refusals) = graded(allow);
    assert_eq!(states, [GuardState::Sufficient]);
    assert!(!refusals.contains_key("unproved_start"));
    let shared = allow.replace(
        "let cursor = root;",
        "let cursor = Object.getPrototypeOf({});",
    );
    assert_ne!(shared, allow);
    let (states, refusals) = graded(&shared);
    assert_eq!(states, [GuardState::Partial]);
    assert_eq!(refusals.get("unproved_start"), Some(&1), "{refusals:?}");
}

/// A receiver read from a formal of an enclosing callable is not a formal of the owner: the
/// caller of the outer function chooses it, so it can be a shared built-in.
#[test]
fn a_formal_of_an_enclosing_callable_is_not_an_unshared_start() {
    let source = |formal: &str, outer: &str, inner: &str| {
        format!(
            "function outer({outer}) {{
  return function set({inner}) {{
    const allowed = new Set([\"settings\", \"profile\"]);
    let cursor = {formal};
    for (const key of path.split(\".\")) {{
      if (!allowed.has(key)) return;
      cursor = cursor[key];
      if (cursor == null) return;
    }}
    cursor[property] = value;
  }};
}}"
        )
    };
    // Control: the same walk from a formal of the function that holds the write is unshared.
    let (states, refusals) = graded(&source("root", "unused", "root, path, property, value"));
    assert_eq!(states, [GuardState::Sufficient], "{refusals:?}");
    assert!(!refusals.contains_key("unproved_start"));
    // The start is a formal of `outer`: not proved.
    let (states, refusals) = graded(&source("shared", "shared", "root, path, property, value"));
    assert_eq!(states, [GuardState::Partial], "{refusals:?}");
    assert_eq!(refusals.get("unproved_start"), Some(&1), "{refusals:?}");
}

/// The occurrence walk charges every node of the file to the target's work budget, so a file too
/// large to walk gives no proof: the target is refused for its budget, never graded sufficient.
#[test]
fn an_occurrence_walk_that_spends_the_budget_fails_closed() {
    let allow = include_str!("../../../tests/proto_writes_matrix/cases/t2-073.js");
    let padded = |elements: usize| format!("const filler = [{}];\n{allow}", "0,".repeat(elements));
    // Control: a small file and a moderate pad are walked to the end and keep the grade.
    for elements in [0, 2_000] {
        let (states, refusals) = graded(&padded(elements));
        assert_eq!(states, [GuardState::Sufficient], "{elements}: {refusals:?}");
        assert!(!refusals.contains_key("budget"), "{elements}: {refusals:?}");
    }
    // Negative: the pad alone costs more than the budget of one target.
    let (states, refusals) = graded(&padded(20_000));
    assert_eq!(states, [GuardState::None], "{refusals:?}");
    assert_eq!(refusals.get("budget"), Some(&1), "{refusals:?}");
}

/// A backslash in an identifier, property name, string or template string is read as raw text by
/// the proof, so a file holding one is not graded `sufficient` (`escaped_names` decides every
/// escaped spelling, a call-argument string included).
#[test]
fn an_escaped_name_in_the_file_caps_sufficient() {
    let allow = include_str!("../../../tests/proto_writes_matrix/cases/t2-073.js");
    let with = |extra: &str| format!("{extra}\n{allow}");
    let (states, refusals) = graded(&with("const message = \"a\";"));
    assert_eq!(states, [GuardState::Sufficient], "{refusals:?}");
    for extra in [
        "const message = \"a\\n\";",
        "const g = Reflect.get(o, \"\\x61rguments\");",
        "const o = { \"a\\u0062\": 1 };",
        "const k = o[\"a\\u0062\"];",
        "const p = o.\\u0061b;",
        "const \\u0061b = 1;",
    ] {
        let (states, refusals) = graded(&with(extra));
        assert_eq!(states, [GuardState::Partial], "{extra}: {refusals:?}");
        assert_eq!(refusals.get("unproved_start"), Some(&1), "{extra}");
    }
}

/// A store `h.x = V` runs a setter of `h`, so `h` must be an object the walk reaches or proves
/// fresh: a name that resolves to no binding, or a call result, is not accounted for.
#[test]
fn a_store_into_an_unresolvable_object_is_not_accounted() {
    let allow = include_str!("../../../tests/proto_writes_matrix/cases/t2-073.js");
    for pre in ["globalThing.x = root;", "make().x = root;"] {
        let source = allow.replace(
            "let cursor = root;",
            &format!("{pre}\n  let cursor = root;"),
        );
        assert_ne!(source, allow);
        let (states, refusals) = graded(&source);
        assert_eq!(states, [GuardState::Partial], "{pre}: {refusals:?}");
        assert_eq!(refusals.get("unproved_start"), Some(&1), "{pre}");
    }
    // Control: the holder is a copy of the root, fresh by the same walk.
    let source = allow.replace(
        "let cursor = root;",
        "const held = root;\n  held.settings = root.settings;\n  let cursor = root;",
    );
    let (states, refusals) = graded(&source);
    assert_eq!(states, [GuardState::Sufficient], "{refusals:?}");
}

/// The escape scan charges the budget like every other walk: a file too large to scan is refused
/// for its budget, never graded `sufficient`.
#[test]
fn the_escape_scan_spends_the_budget_fails_closed() {
    let allow = include_str!("../../../tests/proto_writes_matrix/cases/t2-073.js");
    let source = format!(
        "const e = {{ \"a\\u0062\": 1 }};\nconst filler = [{}];\n{allow}",
        "0,".repeat(20_000)
    );
    let (states, refusals) = graded(&source);
    assert_eq!(states, [GuardState::None], "{refusals:?}");
    assert_eq!(refusals.get("budget"), Some(&1), "{refusals:?}");
}
