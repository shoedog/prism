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

// ---- What the fixtures do not show ----------------------------------------------------------

fn answer(source: &str, seeds: &[usize], sink: Option<usize>) -> Value {
    answer_in("a.jsx", source, seeds, sink)
}

fn answer_in(file: &str, source: &str, seeds: &[usize], sink: Option<usize>) -> Value {
    let fixture = fixture(&[(file, source)]);
    let seeds: Vec<_> = seeds.iter().map(|&line| loc(file, line)).collect();
    let sinks = sink.map(|line| vec![loc(file, line)]);
    let evidence = taint_reaches(&fixture.session, &seeds, sinks.as_deref()).expect("answer");
    serde_json::to_value(&evidence).unwrap()
}

/// The `(line, name, marked, seed line)` of the frontier items.
fn frontier_rows(answer: &Value) -> Vec<(u64, String, bool, u64)> {
    let mut rows: Vec<_> = answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let why = &item["why"][0]["Reasoning"]["TaintedBy"];
            (
                item["location"]["start_line"].as_u64().unwrap(),
                item["symbol"]["Variable"]["path"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                marked(why),
                why["source"]["Variable"]["line"].as_u64().unwrap(),
            )
        })
        .collect();
    rows.sort();
    rows
}

fn warning_count(answer: &Value, kind: &str) -> usize {
    answer["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|warning| {
            let kind_of = &warning["kind"]["Reasoning"];
            kind_of.as_str() == Some(kind) || kind_of.get(kind).is_some()
        })
        .count()
}

/// The `(from line, to line)` of the witness edges of one kind.
fn edges(answer: &Value, kind: &str) -> Vec<(u64, u64)> {
    let nodes = answer["graph"]["nodes"].as_array().expect("graph");
    let line = |at: &Value| {
        nodes[at.as_u64().unwrap() as usize]["location"]["start_line"]
            .as_u64()
            .unwrap()
    };
    answer["graph"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["kind"] == kind)
        .map(|edge| (line(&edge["from"]), line(&edge["to"])))
        .collect()
}

fn goal() -> Row {
    rows().into_iter().find(|row| row.name == "goal").unwrap()
}

#[test]
fn the_witness_of_the_goal_has_one_state_step_from_the_setter_to_the_binding() {
    let row = goal();
    let found = answer(&row.source, &[row.seed_line], Some(row.sink_line));
    // One step for each variable node of the seed line that has a way, all the same.
    let steps = edges(&found, "StateUpdate");
    assert!(
        !steps.is_empty() && steps.iter().all(|&step| step == (6, 3)),
        "{steps:?}"
    );
    assert_eq!(warning_count(&found, "ReactStateUpdate"), 1);
    let source = &found["reasoning"]["per_sink"][0]["sources"][0];
    assert_eq!(source["through_state"], true);
    // Without a way through a state there is no mark, not even a false one.
    let none = answer(&row.source, &[row.seed_line], Some(row.seed_line));
    assert!(none["reasoning"]["per_sink"][0]["sources"][0]
        .get("through_state")
        .is_none());
    assert_eq!(warning_count(&none, "ReactStateUpdate"), 0);
}

#[test]
fn only_a_root_inside_the_component_enters_its_state() {
    // `a` of `other` comes into `Page` through its parameter, `b` is of `Page`. Both roots
    // stand on line 8.
    let source = "import { useState } from \"react\";
export function Page(props) {
  const [x, setX] = useState({ o: \"\" });
  const [y, setY] = useState({ p: \"\" });
  setX({ o: props });
  document.write(x.o);
  document.write(y.p);
  const b = window.name; setY({ p: b }); } export function other() { const a = window.name; return Page(a);
}
";
    let found = frontier_rows(&answer(source, &[8], None));
    let reads = |line| found.iter().filter(move |row| row.0 == line);
    assert!(reads(5).any(|row| row.1 == "props"), "{found:?}");
    assert!(reads(7).any(|row| row.2), "{found:?}");
    assert_eq!(reads(6).count(), 0, "{found:?}");
    let of_x = found.iter().filter(|row| row.1.starts_with('x'));
    assert_eq!(of_x.count(), 0, "{found:?}");
}

#[test]
fn every_read_of_a_state_is_in_the_answer_and_marked() {
    let source = "import { useState } from \"react\";
export function Page(props) {
  const [x, setX] = useState({ t: \"\" });
  const v = props.q;
  setX({ t: v });
  one(x);
  two(x);
  three(x);
  four(x);
  five(x);
  six(x);
}
";
    let found = frontier_rows(&answer(source, &[4], None));
    let marked_lines: Vec<_> = found.iter().filter(|row| row.2).map(|row| row.0).collect();
    assert_eq!(marked_lines, [3, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn an_ordinary_way_from_a_second_seed_wins() {
    let source = "import { useState } from \"react\";
export function Page(props) {
  const [x, setX] = useState({ t: \"\" });
  const v = props.q;
  setX({ t: v });
  document.write(x.t);
}
";
    let read = |found: &Value| {
        frontier_rows(found)
            .into_iter()
            .find(|row| row.0 == 6)
            .expect("read")
    };
    let through = read(&answer(source, &[4], None));
    assert_eq!((through.2, through.3), (true, 4));
    // Line 3 declares the state: from there the read is an ordinary one.
    let both = answer(source, &[4, 3], None);
    let ordinary = read(&both);
    assert_eq!((ordinary.2, ordinary.3), (false, 3));
}

/// A component with `states` states; `v` is put into each of them and the reads of the state
/// `read` go into `out`, which also holds the sanitized `v`.
fn many_states(states: usize, read: usize) -> (String, usize) {
    let mut source =
        String::from("import { useState } from \"react\";\nexport function Page(props) {\n");
    for i in 0..states {
        source.push_str(&format!(
            "  const [x{i}, set{i}] = useState({{ v: \"\" }});\n"
        ));
    }
    source.push_str("  const v = props.q;\n");
    let seed = source.lines().count();
    source.push_str("  const safe = DOMPurify.sanitize(v);\n");
    source.push_str("  const run = () => {\n");
    for i in 0..states {
        source.push_str(&format!("    set{i}({{ v }});\n"));
    }
    source.push_str("  };\n");
    source.push_str(&format!("  const out = safe + x{read}.v;\n"));
    source.push_str("  document.write(out);\n  return { run };\n}\n");
    (source, seed)
}

#[test]
fn the_limit_keeps_what_is_found_and_lowers_no_verdict() {
    let (source, seed) = many_states(33, 32);
    let sink = source
        .lines()
        .position(|l| l.contains("document.write"))
        .unwrap()
        + 1;
    // The frontier: the first 32 states in file and byte order, and one warning for the other.
    let found = answer(&source, &[seed], None);
    let entered = frontier_rows(&found)
        .into_iter()
        .filter(|row| row.2 && row.0 > 2 && row.0 < seed as u64)
        .count();
    assert_eq!(entered, 32);
    assert_eq!(warning_count(&found, "ReactStatesLeftOut"), 1);
    let left = found["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|w| w["kind"]["Reasoning"]["ReactStatesLeftOut"]["states"].as_u64());
    assert_eq!(left, Some(1));
    // With a sink: the shown way has a sanitizer and the way around goes through the state
    // that was left out, so the verdict is not lowered to `Sanitized`.
    let witness = answer(&source, &[seed], Some(sink));
    assert_eq!(witness["reasoning"]["reachability"], "Reached");
    assert_eq!(warning_count(&witness, "ReactStatesLeftOut"), 1);
    // With 32 states nothing is left out: the way around is found through the last state.
    let (source, seed) = many_states(32, 31);
    let sink = source
        .lines()
        .position(|l| l.contains("document.write"))
        .unwrap()
        + 1;
    let witness = answer(&source, &[seed], Some(sink));
    assert_eq!(witness["reasoning"]["reachability"], "Reached");
    let source_result = &witness["reasoning"]["per_sink"][0]["sources"][0];
    assert_eq!(source_result["through_state"], true);
    assert_eq!(warning_count(&witness, "ReactStatesLeftOut"), 0);
}

/// Conditions of the rule in forms the fixtures do not have. The seed is `const v = ..`, the
/// sink the last read of `x`.
#[test]
fn further_forms_of_the_conditions() {
    const HEAD: &str = "import { useState, useEffect } from \"react\";\n";
    let rows = [
        // The value stands on the line of its own declaration.
        (
            "one_line",
            "  const [x, setX] = useState({});\n  const run = (e) => { const v = e.target.value; setX({ text: v }); };\n",
            true,
        ),
        ("method_beside_it", "  const [x, setX] = useState({});\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ size() { return 1; }, text: v });\n  };\n", true),
        ("only_in_a_method", "  const [x, setX] = useState({});\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ text() { return v; } });\n  };\n", false),
        ("member_of_a_call", "  const [x, setX] = useState({});\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ text: size(v).n });\n  };\n", false),
        ("written_setter", "  let [x, setX] = useState({});\n  setX = other;\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ text: v });\n  };\n", false),
        ("one_name_for_both", "  var [x, x] = useState({});\n  const run = (e) => {\n    const v = e.target.value;\n    x({ text: v });\n  };\n", false),
        ("hook_of_a_member", "  const [x, setX] = hooks.react.useState({});\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ text: v });\n  };\n", false),
        ("hook_of_a_call", "  const [x, setX] = hooks()({});\n  const run = (e) => {\n    const v = e.target.value;\n    setX({ text: v });\n  };\n", false),
    ];
    let mut wrong = Vec::new();
    for (name, body, reached) in rows {
        let source = format!(
            "{HEAD}export function Page(props) {{\n{body}  document.write(x.text);\n  return {{ run }};\n}}\n"
        );
        let line = |text: &str| source.lines().position(|line| line.contains(text)).unwrap() + 1;
        let answer = answer(&source, &[line("const v =")], Some(line("document.write")));
        let verdict = &answer["reasoning"]["reachability"];
        if verdict != if reached { "Reached" } else { "NotReached" } {
            wrong.push(format!("{name}: {verdict}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A callback in parentheses keeps the first render's value like a bare one; a setter named
/// outside the component is another name.
#[test]
fn a_callback_in_parentheses_and_a_setter_outside() {
    let source = |effect: &str, outside: &str| {
        format!("import {{ useState, useEffect }} from \"react\";\nexport function Page(props) {{\n  const [x, setX] = useState({{}});\n  const run = (e) => {{\n    const v = e.target.value;\n    setX({{ text: v }});\n  }};\n  {effect}\n  return {{ run }};\n}}\n{outside}\n")
    };
    let read = "document.write(x.text);";
    for (effect, reached) in [
        (format!("useEffect((() => {{ {read} }}), []);"), false),
        (format!("useEffect((() => {{ {read} }}), [x]);"), true),
        (format!("useEffect(() => {{ {read} }});"), true),
    ] {
        let answer = answer(&source(&effect, "setX({ text: 1 });"), &[5], Some(8));
        let want = if reached { "Reached" } else { "NotReached" };
        assert_eq!(answer["reasoning"]["reachability"], want, "{effect}");
    }
}

/// The bytes at which the shown edges of `kind` start.
fn starts(found: &Value, kind: &str) -> Vec<usize> {
    let nodes = found["graph"]["nodes"].as_array().expect("witness nodes");
    found["graph"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["kind"] == kind)
        .map(|edge| {
            let from = edge["from"].as_u64().unwrap() as usize;
            nodes[from]["location"]["start_byte"].as_u64().unwrap() as usize
        })
        .collect()
}

/// The shown way starts at the setter's value, or at the node of its line where the walk reached
/// only that. Behind another read of the name on the line the definition's edge ends at the first
/// one, so the way starts there, as the way through an ordinary assignment on such a line does.
#[test]
fn review_round_one_where_the_state_update_starts() {
    let row = goal();
    let ask = |statement: &str| {
        let source = row.source.replace("setX({ text: v });", statement);
        let found = answer(&source, &[row.seed_line], Some(row.sink_line));
        (starts(&found, "StateUpdate"), source)
    };
    // From one start of the line the walk has the read itself, from the other the line's node.
    let (found, source) = ask("setX({ text: v, other: v });");
    let line = source.find("    setX({ text: v, other").unwrap();
    let value = source.find("v, other:").unwrap();
    assert_eq!(BTreeSet::from_iter(found), BTreeSet::from([line, value]));

    let (found, source) = ask("console.log(v); setX({ text: v });");
    let line = source.find("    console.log(v);").unwrap();
    let end = line + source[line..].find('\n').unwrap();
    assert!(
        !found.is_empty() && found.iter().all(|at| (line..end).contains(at)),
        "{found:?}"
    );
    let straight = "function f(e) {\n  const v = e.target.value;\n  console.log(v); const x = { text: v };\n  document.write(x.text);\n}\n";
    let found = starts(&answer(straight, &[2], Some(4)), "AssignmentPropagation");
    assert!(
        found.contains(&(straight.find("log(v)").unwrap() + 4)),
        "{found:?}"
    );
}

#[test]
fn review_round_one_only_the_outermost_callback_decides() {
    let row = goal();
    for (read, rendering, verdict) in [
        ("useEffect(() => { const read = () => document.write(x.text); read(); }, []);", "<input onChange={run} />", "NotReached"),
        ("const Child = () => { useEffect(() => { document.write(x.text); }, []); return null; };", "<><input onChange={run} /><Child /></>", "Reached"),
    ] {
        let source = row.source
            .replace("document.write(x.text);", read)
            .replace("{ run }", rendering);
        let found = answer(&source, &[row.seed_line], Some(row.sink_line));
        assert_eq!(found["reasoning"]["reachability"], verdict, "{read}");
    }
}

#[test]
fn review_round_one_activity_reactivation_is_a_known_limit() {
    let row = goal();
    let source = row
        .source
        .replace("import { useState,", "import { Activity, useState,")
        .replace(
            "document.write(x.text);",
            "useEffect(() => document.write(x.text), []);",
        )
        .replace("{ run }", "<input onChange={run} />");
    let source = format!(
        "{source}\nexport function App({{ shown }}) {{\n  return <Activity mode={{shown ? 'visible' : 'hidden'}}><Page /></Activity>;\n}}"
    );
    let found = answer(&source, &[row.seed_line], Some(row.sink_line));
    assert_eq!(found["reasoning"]["reachability"], "NotReached");
}

#[test]
fn review_round_one_a_named_default_import_names_the_react_object() {
    let row = goal();
    for (import, verdict) in [
        ("{ memo as React }", "NotReached"),
        ("React", "Reached"),
        ("{ default as React }", "Reached"),
    ] {
        let source = row
            .source
            .replace("{ useState, useEffect, useCallback, useRef }", import)
            .replace("= useState(", "= React.useState(");
        let found = answer(&source, &[row.seed_line], Some(row.sink_line));
        assert_eq!(found["reasoning"]["reachability"], verdict, "{import}");
    }
}

#[test]
fn review_round_one_state_boundary_in_a_sanitizer_rewalk() {
    let row = rows()
        .into_iter()
        .find(|row| row.name == "state_bypass_boundary")
        .unwrap();
    for (source, through_state) in [
        (
            row.source
                .replace("f(x.v);", "f(v);")
                .replace("setX({ v });", "setX({ v: '' });"),
            false,
        ),
        (row.source, true),
    ] {
        let found = answer(&source, &[row.seed_line], Some(row.sink_line));
        assert_eq!(found["reasoning"]["reachability"], "BoundaryExited");
        assert_eq!(
            warning_count(&found, "InterproceduralBoundary"),
            usize::from(!through_state),
            "{found}"
        );
        assert!(found["graph"].is_null(), "{found}");
        let sources = found["reasoning"]["per_sink"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|sink| sink["sources"].as_array().unwrap());
        assert!(sources
            .into_iter()
            .all(|source| source.get("through_state").is_none()));
        assert_eq!(
            warning_count(&found, "ReactStateUpdate"),
            usize::from(through_state)
        );
        if through_state {
            assert!(found["warnings"].as_array().unwrap().iter().any(|warning| {
                warning["kind"]["Reasoning"] == "ReactStateUpdate"
                    && warning["message"]
                        .as_str()
                        .unwrap()
                        .contains("other fields")
            }));
        }
    }
}

#[test]
fn review_round_two_local_hooks_keep_the_first_render() {
    let row = goal();
    let mut failures = Vec::new();
    for hook in ["useEffect", "useMemo", "useCallback"] {
        for (start, end) in [
            ("const useLog = () => {", "};"),
            ("function useLog() {", "}"),
        ] {
            let read = format!(
                "{start}\n    {hook}(() => document.write(x.text), []);\n  {end}\n  useLog();"
            );
            let source = row
                .source
                .replace("useEffect,", "useEffect, useMemo,")
                .replace("document.write(x.text);", &read);
            let found = answer(&source, &[row.seed_line], Some(row.sink_line + 1));
            let verdict = &found["reasoning"]["reachability"];
            if verdict != "NotReached" {
                failures.push(format!("{start} {hook}: {verdict}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn review_round_two_only_local_hooks_are_skipped() {
    let row = goal();
    for (body, verdict) in [
        (
            "const Child = () => { useEffect(() => document.write(x.text), []); return null; };\n  return <Child />;",
            "Reached",
        ),
        (
            "const useLog = () => { useEffect(() => document.write(x.text), [x]); };\n  useLog();\n  return <input onChange={run} />;",
            "Reached",
        ),
        (
            "useEffect(() => { const read = () => document.write(x.text); read(); }, []);\n  return <input onChange={run} />;",
            "NotReached",
        ),
        (
            "const useLog = () => { const Child = () => { useEffect(() => document.write(x.text), []); return null; }; return <Child />; };\n  return useLog();",
            "Reached",
        ),
    ] {
        let source = row
            .source
            .replace("document.write(x.text);\n  return { run };", body);
        let sink = source.lines().position(|line| line.contains("document.write")).unwrap() + 1;
        let found = answer(&source, &[row.seed_line], Some(sink));
        assert_eq!(found["reasoning"]["reachability"], verdict, "{body}");
    }
}

#[test]
fn review_round_two_wrapped_local_hook_names() {
    let row = goal();
    let mut failures = Vec::new();
    for (before, declaration, verdict) in [
        ("", "let use2Log = ((() => { EFFECT }));", "NotReached"),
        (
            "",
            "const useLog = (useCallback((() => { EFFECT }), [1]));",
            "Reached",
        ),
        (
            "  const useCallback = (fn) => fn;\n",
            "const useLog = useCallback(() => { EFFECT }, [1]);",
            "Reached",
        ),
    ] {
        let declaration =
            declaration.replace("EFFECT", "useEffect(() => document.write(x.text), []);");
        let source = row.source.replace(
            "  document.write(x.text);",
            &format!("{before}  {declaration}"),
        );
        let found = answer(
            &source,
            &[row.seed_line],
            Some(row.sink_line + before.lines().count()),
        );
        let actual = &found["reasoning"]["reachability"];
        if actual != verdict {
            failures.push(format!("{before}{declaration}: {actual}, want {verdict}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn raw_state_boundary(ordinary_call: &str) -> Value {
    let row = rows()
        .into_iter()
        .find(|row| row.name == "state_bypass_boundary")
        .unwrap();
    // Removing the direct sanitized route forces the first walk to decide the verdict.
    let source = row.source.replace("h(safe);", ordinary_call);
    let found = answer(&source, &[row.seed_line], Some(row.sink_line));
    assert_eq!(found["reasoning"]["reachability"], "BoundaryExited");
    assert!(found["graph"].is_null(), "{found}");
    for source in found["reasoning"]["per_sink"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|sink| sink["sources"].as_array().unwrap())
    {
        assert_eq!(source["reason"], "depth_cap", "{found}");
        assert!(source.get("through_state").is_none(), "{found}");
    }
    found
}

#[test]
fn review_round_two_state_boundary_in_the_first_walk() {
    assert_eq!(
        warning_count(&raw_state_boundary(""), "ReactStateUpdate"),
        1
    );
}

#[test]
fn review_round_two_ordinary_boundary_in_the_first_walk() {
    let found = raw_state_boundary("f(v);");
    assert_eq!(warning_count(&found, "InterproceduralBoundary"), 1);
    assert_eq!(warning_count(&found, "ReactStateUpdate"), 0);
}

#[test]
fn a_memoized_handler_with_a_hook_name_keeps_the_first_render() {
    let row = goal();
    let mut failures = Vec::new();
    for (file, callback) in [
        ("a.jsx", "() => { document.write(x.text); }"),
        (
            "a.tsx",
            "((() => { document.write(x.text); }) as () => void)",
        ),
    ] {
        let source = row
            .source
            .replace(
                "document.write(x.text);",
                &format!("const useCoupon = useCallback({callback}, []);"),
            )
            .replace(
                "return { run };",
                "return <input onChange={run} onBlur={useCoupon} />;",
            );
        let found = answer_in(file, &source, &[row.seed_line], Some(row.sink_line));
        let verdict = &found["reasoning"]["reachability"];
        if verdict != "NotReached" {
            failures.push(format!("{callback}: {verdict}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const COMPETING_REFUSALS: &str = r#"import { useState } from "react";
function h(p) { console.log(p); }
function a(p) { h(p); }
function b(p) { a(p); }
function identity(p) { return p; }
export function Page(props) {
  const [x, setX] = useState("");
  const v = props.input;
  const run = () => {
    setX(`${v}`);
  };
  b(x);
  h(identity(v));
  return <input onChange={run} />;
}
"#;

fn check_competing_refusals(source: &str) {
    let state_only = source.replace("  h(identity(v));\n", "");
    for (program, react_warnings) in [(state_only.as_str(), 1), (source, 0)] {
        let found = answer(program, &[8], Some(2));
        assert_eq!(found["reasoning"]["reachability"], "BoundaryExited");
        assert_eq!(
            warning_count(&found, "ReactStateUpdate"),
            react_warnings,
            "{found}"
        );
    }
}

#[test]
fn an_added_ordinary_refusal_wins_in_the_first_walk() {
    check_competing_refusals(COMPETING_REFUSALS);
}

#[test]
fn an_added_ordinary_refusal_wins_in_the_sanitizer_rewalk() {
    let source = COMPETING_REFUSALS.replace(
        "  b(x);",
        "  const safe = DOMPurify.sanitize(v);\n  h(safe);\n  b(x);",
    );
    let sanitized_only = source.replace("  b(x);\n  h(identity(v));\n", "");
    let found = answer(&sanitized_only, &[8], Some(2));
    assert_eq!(found["reasoning"]["reachability"], "Sanitized");
    check_competing_refusals(&source);
}

#[test]
fn tagged_type_arguments_keep_the_react_state_step() {
    let row = goal();
    let run = |types| {
        let source = format!(
            "{}const Box = styled.div{types}`display: flex;`;\n",
            row.source
        );
        answer_in("a.tsx", &source, &[row.seed_line], Some(row.sink_line))
    };
    let plain = run("");
    assert_eq!(plain["reasoning"]["reachability"], "Reached");
    assert!(!edges(&plain, "StateUpdate").is_empty());
    assert_eq!(run("<{ isError?: boolean }>"), plain);
}

#[test]
fn tagged_type_arguments_keep_the_imported_jsx_prop_step() {
    let run = |types, prop| {
        let component = format!(
            "export function Panel({{ html }}: {{ html: string }}) {{\n  document.write(html);\n  return null;\n}}\nconst Box = styled.div{types}`display: flex;`;\n"
        );
        let caller = format!(
            "import {{ Panel }} from './panel';\nexport function Page() {{\n  const text = getText();\n  return <Panel html={{{prop}}} />;\n}}"
        );
        let fixture = fixture(&[("panel.tsx", &component), ("page.tsx", &caller)]);
        let evidence = taint_reaches(
            &fixture.session,
            &[loc("page.tsx", 3)],
            Some(&[loc("panel.tsx", 2)]),
        )
        .expect("JSX prop witness");
        serde_json::to_value(evidence).unwrap()
    };
    let plain = run("", "text");
    assert_eq!(plain["reasoning"]["reachability"], "Reached", "{plain}");
    assert_eq!(run("<{ isError?: boolean }>", "text"), plain);
    let constant = run("", "'constant'");
    assert_eq!(
        constant["reasoning"]["reachability"], "NotReached",
        "{constant}"
    );
    assert_eq!(run("<{ isError?: boolean }>", "'constant'"), constant);
}
