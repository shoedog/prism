//! #818 X-READ, layer 1: position rows, derived verdicts, main's span state.
//!
//! `tests/fixtures/dfg_xread/positions.jsonl` holds one row per marked source token (and per span obligation): the cell, main's span
//! state (MEASURED), a truth label from clang or the Java rule, and a policy lookup key. RED, GREEN and PIN are not authored; they
//! are derived from truth + `policy.json` + main's state, exactly as `verdict.py` derives them (this file is its mirror, and
//! `positions_expected.json` pins the counts both produce). `policy.json` combines provisional contract entries and owner decisions,
//! and rows under an `undecided` entry are QUARANTINED (reported, never gating). `either` is GREEN and accepts both def states.
//!
//! Normal mode gates the committed completed-slice manifest, GREEN policy and exact PIN identity.
//! Historical controls are ignored explicitly; S1p uses explicit-census observations.
#[path = "xread_observation.rs"]
mod observation;
#[path = "xread_s0b_regressions.rs"]
mod s0b_regressions;
#[path = "xread_s1a_test.rs"]
mod s1a;
#[path = "xread_s1p_owner_test.rs"]
mod s1p_owner;
#[path = "xread_s2_test.rs"]
mod s2;
#[path = "xread_s3a_test.rs"]
mod s3a;
#[path = "xread_s3b_test.rs"]
mod s3b;
#[path = "xread_s4a_test.rs"]
mod s4a;
#[path = "xread_s4b_test.rs"]
mod s4b;
#[path = "xread_s5_test.rs"]
mod s5;
#[path = "xread_s6_test.rs"]
mod s6;
#[path = "xread_s6w_test.rs"]
mod s6w;
#[path = "xread_s7_test.rs"]
mod s7;
#[path = "xread_staging.rs"]
mod staging;
use prism::ast::ParsedFile;
use prism::languages::Language;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

include!("../common/frozen_owners.rs");

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dfg_xread")
}

fn read_json(name: &str) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}")),
    )
    .unwrap()
}

fn positions() -> Vec<Value> {
    std::fs::read_to_string(dir().join("positions.jsonl"))
        .expect("positions.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// (start, end, path) of every span main's extractor emits for the whole fixture (the root node, file-scope initialisers included).
type Spans = BTreeSet<(usize, usize, String)>;

fn spans_of(fixture: &str) -> Spans {
    let (lang, stem) = fixture.split_once('/').unwrap();
    let (ext, language) = match lang {
        "c" => ("c", Language::C),
        "cpp" => ("cpp", Language::Cpp),
        "java" => ("java", Language::Java),
        other => panic!("language {other}"),
    };
    let path = dir().join(lang).join(format!("{stem}.{ext}"));
    let source = std::fs::read_to_string(&path).unwrap();
    let parsed = ParsedFile::parse(path.to_str().unwrap(), &source, language).unwrap();
    let lines: BTreeSet<usize> = (1..=source.lines().count() + 1).collect();
    parsed
        .observe_assignment_lvalue_spans(
            &parsed.tree.root_node(),
            &lines,
            prism::ast::AssignmentSpanRoute::Query,
            &prism::call_graph::c::macro_census::CMacroCensus::of_file(&parsed),
        )
        .into_iter()
        .map(|c| c.span)
        .map(|s| (s.start_byte, s.end_byte, s.path.to_string()))
        .collect()
}

/// exact: a span with exactly the token's range; wide: a span containing it; overlap: a span that only intersects it; none.
fn main_state(spans: &Spans, start: usize, end: usize) -> (&'static str, Vec<String>) {
    let cover: Vec<_> = spans
        .iter()
        .filter(|(s, e, _)| *s < end && start < *e)
        .collect();
    let state = if cover.iter().any(|(s, e, _)| (*s, *e) == (start, end)) {
        "exact"
    } else if cover.iter().any(|(s, e, _)| *s <= start && end <= *e) {
        "wide"
    } else if !cover.is_empty() {
        "overlap"
    } else {
        "none"
    };
    let paths: BTreeSet<String> = cover.iter().map(|(_, _, p)| p.clone()).collect();
    (state, paths.into_iter().collect())
}

struct Policy(BTreeMap<String, String>);

impl Policy {
    fn load() -> Policy {
        let doc = read_json("policy.json");
        let mut table = BTreeMap::new();
        for e in doc["entries"].as_array().unwrap() {
            let key = e["key"].as_str().unwrap().to_string();
            let decision = e["decision"].as_str().unwrap().to_string();
            assert!(
                [
                    "must-define",
                    "must-not-define",
                    "keep-as-today",
                    "undecided",
                    "either"
                ]
                .contains(&decision.as_str()),
                "{key}: {decision}"
            );
            assert!(
                table.insert(key.clone(), decision).is_none(),
                "duplicate policy entry {key}"
            );
        }
        Policy(table)
    }

    /// Most specific entry: `truth|role|sub`, then `truth|role`, then `truth|*`.
    fn lookup(&self, key: &str) -> Option<&str> {
        let parts: Vec<&str> = key.splitn(3, '|').collect();
        let mut candidates = vec![key.to_string()];
        if parts.len() == 3 {
            candidates.push(format!("{}|{}", parts[0], parts[1]));
        }
        candidates.push(format!("{}|*", parts[0]));
        candidates
            .iter()
            .find_map(|c| self.0.get(c).map(String::as_str))
    }

    fn decision(&self, key: &str) -> &str {
        self.lookup(key).unwrap_or("undecided")
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

/// The variable a marked token names: its first identifier (`*p` -> p), else the text itself.
fn core(text: &str) -> String {
    let start = text.find(|c: char| c.is_ascii_alphabetic() || c == '_');
    match start {
        Some(i) => text[i..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect(),
        None => text.to_string(),
    }
}

fn paths_of(pos: &Value) -> Vec<String> {
    pos["main"]["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| s(p).to_string())
        .collect()
}

/// A span originates at the token: it equals it, partly overlaps it, or contains it and is the token's own variable.
fn at_token(state: &str, paths: &[String], text: &str) -> bool {
    state == "exact" || state == "overlap" || (state == "wide" && paths.contains(&core(text)))
}

fn token_defined(state: &str, paths: &[String], text: &str) -> bool {
    matches!(state, "exact" | "wide") && paths.contains(&core(text))
}

/// Required matching paths outrank optional ones, independent of covered-token order.
fn span_justification(decs: &[(&Value, &str)], pos: &Value) -> Option<&'static str> {
    ["must-define", "keep-as-today", "either"]
        .into_iter()
        .find(|want| {
            decs.iter()
                .any(|(c, d)| c["text"] == pos["path"] && d == want)
        })
}

/// RED, GREEN, PIN or QUARANTINED, derived from truth, policy and main's state (the mirror of verdict.py `derive`).
fn derive(policy: &Policy, pos: &Value) -> &'static str {
    if s(&pos["kind"]) == "token" {
        return match policy.decision(s(&pos["policy_key"])) {
            "undecided" => "QUARANTINED",
            "keep-as-today" => "PIN",
            "either" => "GREEN",
            "must-not-define" => {
                if at_token(s(&pos["main"]["state"]), &paths_of(pos), s(&pos["text"])) {
                    "RED"
                } else {
                    "GREEN"
                }
            }
            _ => {
                if token_defined(s(&pos["main"]["state"]), &paths_of(pos), s(&pos["text"])) {
                    "GREEN"
                } else {
                    "RED"
                }
            }
        };
    }
    let covered = pos["covered"].as_array().unwrap();
    let decs: Vec<(&Value, &str)> = covered
        .iter()
        .map(|c| (c, policy.decision(s(&c["policy_key"]))))
        .collect();
    if let Some(d) = span_justification(&decs, pos) {
        return if d == "keep-as-today" { "PIN" } else { "GREEN" };
    }
    let has = |w: &str| decs.iter().any(|(_, d)| *d == w);
    if has("must-not-define") || has("must-define") || decs.is_empty() {
        "RED"
    } else if has("undecided") {
        "QUARANTINED"
    } else if decs.iter().all(|(_, d)| *d == "either") {
        "GREEN"
    } else {
        "PIN"
    }
}

/// What a fix must produce for this row (None: quarantined). Tokens: no-span | defined | unchanged | either. Spans: present | absent | either.
fn expected_after(policy: &Policy, pos: &Value) -> Option<&'static str> {
    let v = derive(policy, pos);
    if v == "QUARANTINED" {
        return None;
    }
    if s(&pos["kind"]) == "span" {
        let decs: Vec<_> = pos["covered"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c, policy.decision(s(&c["policy_key"]))))
            .collect();
        if span_justification(&decs, pos) == Some("either")
            || (!decs.is_empty() && decs.iter().all(|(_, d)| *d == "either"))
        {
            return Some("either");
        }
        return Some(if v == "RED" { "absent" } else { "present" });
    }
    Some(match policy.decision(s(&pos["policy_key"])) {
        "must-not-define" => "no-span",
        "must-define" => "defined",
        "either" => "either",
        _ => "unchanged",
    })
}

/// Decisions 12.1/13: correct target, independently of main; optional rows impose no constraint.
fn cell_consistent(policy: &Policy, rows: &[Value]) -> Option<bool> {
    if rows.is_empty() {
        return None;
    }
    let mut actions = BTreeSet::new();
    for row in rows {
        match expected_after(policy, row) {
            Some("either") => continue,
            Some("defined" | "present") => {
                actions.insert(true);
            }
            Some("no-span" | "absent") => {
                actions.insert(false);
            }
            _ => {
                actions.insert(row["truth"].as_str().map(|t| t == "WRITE")?);
            }
        }
    }
    Some(actions.len() <= 1)
}

fn by_fixture(rows: &[Value]) -> BTreeMap<String, Vec<&Value>> {
    let mut map: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for r in rows {
        map.entry(s(&r["fixture"]).to_string()).or_default().push(r);
    }
    map
}

fn summary(policy: &Policy, rows: &[Value]) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for r in rows {
        *counts
            .entry(format!(
                "{}|{}|{}",
                s(&r["lang"]),
                s(&r["kind"]),
                derive(policy, r)
            ))
            .or_insert(0u64) += 1;
    }
    counts
}

/// Gating: main's span channel gives, at every position, the state the row records.
#[test]
#[ignore = "historical main control, not the staged candidate gate"]
fn xread_positions_main_span_state() {
    let rows = positions();
    let mut failures = Vec::new();
    for (fixture, group) in by_fixture(&rows) {
        let spans = spans_of(&fixture);
        for r in group {
            let (start, end) = (
                r["start"].as_u64().unwrap() as usize,
                r["end"].as_u64().unwrap() as usize,
            );
            if s(&r["kind"]) == "span" {
                let present = spans.contains(&(start, end, s(&r["path"]).to_string()));
                if present != r["main"]["present"].as_bool().unwrap() {
                    failures.push(format!(
                        "{} (span {:?}): present={present}",
                        r["id"], r["path"]
                    ));
                }
                continue;
            }
            let (state, paths) = main_state(&spans, start, end);
            let want_paths: Vec<String> = r["main"]["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| s(p).to_string())
                .collect();
            if state != s(&r["main"]["state"]) || paths != want_paths {
                failures.push(format!(
                    "{} ({:?}): state {state} {paths:?}, recorded {} {want_paths:?}",
                    r["id"], r["text"], r["main"]["state"]
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} rows differ from the recorded main span state:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Gating: every policy key has an entry, and the derived verdict counts are the recorded ones (the Python and Rust derivations agree).
#[test]
fn xread_positions_policy_and_verdict_counts() {
    let policy = Policy::load();
    let rows = positions();
    let mut unmapped = BTreeSet::new();
    for r in &rows {
        let keys: Vec<&str> = if s(&r["kind"]) == "token" {
            vec![s(&r["policy_key"])]
        } else {
            r["covered"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| s(&c["policy_key"]))
                .collect()
        };
        for k in keys {
            if policy.lookup(k).is_none() {
                unmapped.insert(k.to_string());
            }
        }
    }
    assert!(
        unmapped.is_empty(),
        "policy keys with no entry: {unmapped:?}"
    );
    let expected = read_json("positions_expected.json");
    assert_eq!(
        rows.len() as u64,
        expected["rows"].as_u64().unwrap(),
        "row count"
    );
    let want: BTreeMap<String, u64> = expected["verdicts"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_u64().unwrap()))
        .collect();
    assert_eq!(summary(&policy, &rows), want, "derived verdict counts differ from positions_expected.json (regenerate with report_positions.py --write-summary after a deliberate policy change)");
}

/// Gating: quarantined rows are exactly those that rest on an undecided policy entry, and no gating verdict depends on one.
#[test]
fn xread_positions_quarantine_is_the_undecided_set() {
    let policy = Policy::load();
    for r in positions() {
        if s(&r["kind"]) != "token" {
            continue;
        }
        let undecided = policy.decision(s(&r["policy_key"])) == "undecided";
        assert_eq!(
            derive(&policy, &r) == "QUARANTINED",
            undecided,
            "{}",
            r["id"]
        );
    }
}

/// Non-PIN policy check. Wide bindings require a frozen, explicit permitted geometry.
fn holds(spans: &Spans, r: &Value, want: &str) -> bool {
    if want == "either" {
        return true;
    }
    let (start, end) = (
        r["start"].as_u64().unwrap() as usize,
        r["end"].as_u64().unwrap() as usize,
    );
    if s(&r["kind"]) == "span" {
        return (want == "present") == spans.contains(&(start, end, s(&r["path"]).to_string()));
    }
    let (state, paths) = main_state(spans, start, end);
    match want {
        "no-span" => !at_token(state, &paths, s(&r["text"])),
        "defined" => spans.iter().any(|(a, b, p)| {
            p == &core(s(&r["text"]))
                && ((*a, *b) == (start, end)
                    || r["bindings"]
                        .as_array()
                        .is_some_and(|v| v.contains(&serde_json::json!([a, b, p]))))
        }),
        _ => panic!("PIN identity requires root/owner observations"),
    }
}

/// Final all-fixed control; use the exact filter with --ignored. Normal mode gates completed slices.
#[test]
#[ignore = "final closure control; normal mode uses completed_slices.json"]
fn xread_positions_after_fix() {
    staging::run(true);
}

/// Gating: the post-fix mode is not vacuous. On main, the rows it would fail are exactly the derived RED rows.
#[test]
#[ignore = "historical main fail-on-RED control"]
fn xread_positions_after_fix_mode_fails_only_on_red_rows_on_main() {
    let policy = Policy::load();
    let rows = positions();
    let baseline = staging::lock("positions_baseline.json");
    for (fixture, group) in by_fixture(&rows) {
        let spans = spans_of(&fixture);
        for r in group {
            let Some(want) = expected_after(&policy, r) else {
                continue;
            };
            if want == "unchanged" {
                continue;
            } // PINs gate separately with full owner identity.
            let mut row = r.clone();
            row["bindings"] = baseline["rows"][s(&r["id"])]["bindings"].clone();
            let ok = holds(&spans, &row, want);
            assert_eq!(
                !ok,
                derive(&policy, r) == "RED",
                "{} {:?}: verdict {}, post-fix check {}",
                r["id"],
                r["text"],
                derive(&policy, r),
                ok
            );
        }
    }
}

/// Regression: on the pre-decision-13 mirror missing optional defs are RED;
/// optional post-fix states were also incorrectly pinned to main.
#[test]
fn xread_positions_either_decision13() {
    use serde_json::json;
    let mut policy = Policy::load();
    for key in ["WRITE|asm-output", "WRITE|asm-output|read-write"] {
        assert_eq!(policy.decision(key), "either");
        for (state, paths) in [
            ("none", vec![]),
            ("exact", vec!["o"]),
            ("wide", vec!["o"]),
            ("wide", vec!["other"]),
            ("overlap", vec!["other"]),
        ] {
            let row = json!({"kind":"token", "policy_key":key, "text":"o",
                "start":0, "end":1, "main":{"state":state, "paths":paths}});
            assert_eq!(derive(&policy, &row), "GREEN");
            assert_eq!(expected_after(&policy, &row), Some("either"));
            for spans in [Spans::new(), Spans::from([(0, 1, "o".to_string())])] {
                assert!(holds(&spans, &row, "either"));
            }
        }
    }
    policy.0.insert("read".into(), "must-not-define".into());
    policy.0.insert("write".into(), "must-define".into());
    policy.0.insert("pin".into(), "keep-as-today".into());
    let optional = json!({"kind":"token", "policy_key":"WRITE|asm-output"});
    let changed = json!({"kind":"token", "policy_key":"read", "text":"o",
        "main":{"state":"exact", "paths":["o"]}});
    let unchanged = json!({"kind":"token", "policy_key":"read", "text":"o",
        "main":{"state":"none", "paths":[]}});
    let unknown = json!({"kind":"token", "policy_key":"unknown"});
    for row in [&changed, &unchanged, &optional] {
        assert_eq!(
            cell_consistent(&policy, &[optional.clone(), row.clone()]),
            Some(true)
        );
    }
    assert_eq!(
        cell_consistent(&policy, &[optional.clone(), changed, unchanged]),
        Some(true)
    );
    assert_eq!(cell_consistent(&policy, &[optional, unknown]), None);
    assert_eq!(cell_consistent(&policy, &[]), None);
    let mut span = json!({"kind":"span", "path":"o", "start":0, "end":1,
        "covered":[{"text":"o", "policy_key":"WRITE|asm-output"}]});
    assert_eq!(derive(&policy, &span), "GREEN");
    assert_eq!(expected_after(&policy, &span), Some("either"));
    assert!(holds(&Spans::new(), &span, "either"));
    assert!(holds(&Spans::from([(0, 1, "o".into())]), &span, "either"));
    span["path"] = json!("unmatched");
    assert_eq!(derive(&policy, &span), "GREEN");
    assert_eq!(expected_after(&policy, &span), Some("either"));
    span["covered"]
        .as_array_mut()
        .unwrap()
        .push(json!({"text":"r", "policy_key":"read"}));
    assert_eq!(derive(&policy, &span), "RED");
    assert_eq!(expected_after(&policy, &span), Some("absent"));
    span["path"] = json!("o");
    assert_eq!(derive(&policy, &span), "GREEN");
    assert_eq!(expected_after(&policy, &span), Some("either"));
    for (key, verdict) in [("write", "GREEN"), ("pin", "PIN")] {
        span["covered"] = json!([
            {"text":"o", "policy_key":"WRITE|asm-output"}, {"text":"o", "policy_key":key}]);
        for _ in 0..2 {
            assert_eq!(derive(&policy, &span), verdict);
            assert_eq!(expected_after(&policy, &span), Some("present"));
            span["covered"].as_array_mut().unwrap().reverse();
        }
    }
    span["covered"] = json!([]);
    assert_eq!(derive(&policy, &span), "RED");
}

#[test]
fn decision_15_2_policy_mirror() {
    use sha2::{Digest, Sha256};
    let witnesses = staging::lock("s4b/policy-witnesses.json");
    let raw = std::fs::read(dir().join("policy.json")).unwrap();
    assert_eq!(
        witnesses["policy_sha256"],
        format!("{:x}", Sha256::digest(raw))
    );
    let table = Policy::load();
    for row in witnesses["witnesses"].as_array().unwrap() {
        let source = s(&row["source"]);
        assert_eq!(
            &source[row["start"].as_u64().unwrap() as usize..row["end"].as_u64().unwrap() as usize],
            s(&row["text"])
        );
        assert_eq!(table.decision(s(&row["key"])), s(&row["decision"]));
    }
    for inner in ["READ", "WRITE", "ESCAPE", "NONVAR"] {
        for (key, expected) in [
            (
                format!("UNEVAL|uneval-operand|typeof:{inner}"),
                "must-not-define",
            ),
            (
                format!("{inner}|evaluation-context|type-dependent"),
                "keep-as-today",
            ),
            (
                format!("UNEVAL|uneval-operand|sizeof-or-alignof:{inner}"),
                "must-not-define",
            ),
            ("UNKNOWN|typeof-evidence".to_owned(), "undecided"),
        ] {
            assert_eq!(table.decision(&key), expected);
        }
    }
}
