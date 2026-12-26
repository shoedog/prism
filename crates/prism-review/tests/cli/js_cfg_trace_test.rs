//! `PRISM_JS_CFG_TRACE=1` (Refs #1092, slice J1a): the certificate of every JS/TS/TSX function of the
//! fixture programs and the label its own graph gives each def-to-read pair of a bare name, against a ledger
//! made by a model of the rule (`tests/fixtures/js_cfg/expected.jsonl`) and against what `node` observed
//! (`truth.jsonl`). No test starts `node`. stdout is the same with the variable set.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/js_cfg")
}

fn lines(name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(fixtures().join(name)).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Every program of the set, by the name the ledger gives it.
fn programs() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(fixtures().join("cases")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        out.insert(
            format!("cases/{name}"),
            std::fs::read_to_string(path).unwrap(),
        );
    }
    for row in lines("random.jsonl") {
        let field = |name: &str| row[name].as_str().unwrap().to_owned();
        out.insert(field("file"), field("source"));
    }
    out
}

struct Run {
    plain: String,
    zero: (String, String),
    traced: String,
    trace: String,
}

/// `nav dfg-stats --edges` on the programs: without the variable, with it unset-like (`0`) and with `1`.
fn run() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        let repo = tempfile::tempdir().unwrap();
        for (file, source) in programs() {
            let path = repo.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let command = |trace: Option<&str>| {
            let mut command = crate::prism_bin().unwrap();
            command
                .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
                .arg(repo.path())
                .env("PRISM_EDGES_BYTES", "1")
                .env_remove("PRISM_JS_CFG_TRACE");
            if let Some(value) = trace {
                command.env("PRISM_JS_CFG_TRACE", value);
            }
            let out = command.output().unwrap();
            assert!(out.status.success());
            (
                String::from_utf8(out.stdout).unwrap(),
                String::from_utf8(out.stderr).unwrap(),
            )
        };
        let (plain, _) = command(None);
        let zero = command(Some("0"));
        let (traced, trace) = command(Some("1"));
        Run {
            plain,
            zero,
            traced,
            trace,
        }
    })
}

#[derive(Default)]
struct Rows {
    /// (file, owner) -> the owner row.
    owners: BTreeMap<(String, String), Value>,
    /// (file, owner, pair) -> the pair row. The ledger has no owner on a pair: its `owner` is empty.
    pairs: BTreeMap<(String, String, String), Value>,
}

/// Rows of the trace or the ledger, without `solver` and `today`, which the ledger does not have.
fn rows(input: impl IntoIterator<Item = Value>) -> Rows {
    let mut out = Rows::default();
    for mut row in input {
        let fields = row.as_object_mut().unwrap();
        fields.remove("solver");
        fields.remove("today");
        let file = row["file"].as_str().unwrap().to_owned();
        let owner = row.get("owner").map(Value::to_string).unwrap_or_default();
        row.as_object_mut().unwrap().remove("owner");
        let old = match row.get("pair") {
            Some(pair) => {
                let key = (file, owner, pair.to_string());
                out.pairs.insert(key, row.clone())
            }
            None => out.owners.insert((file, owner), row.clone()),
        };
        // An owner can be solved twice (pattern bodies); the rows are then the same.
        if let Some(old) = old {
            assert_eq!(old, row, "two rows");
        }
    }
    out
}

fn trace_lines() -> Vec<Value> {
    let lines = run().trace.lines().filter(|line| line.starts_with('{'));
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Where prism refuses more than the ledger's model. Sloppy-mode `arguments` aliases the formals, so
/// `owner_has_dynamic_scope` refuses the whole function; the model refuses only the pairs of the rewritten
/// formal (`arguments`).
const REFUSED_BY_PRISM: (&str, &str) = ("cases/arguments_and_formal.js", "dynamic_scope");

/// The ledger: the rows of the function `f` of each program, with [`REFUSED_BY_PRISM`] applied.
fn ledger() -> Rows {
    let mut ledger = rows(lines("expected.jsonl"));
    assert_eq!((ledger.owners.len(), ledger.pairs.len()), (354, 1828));
    let (file, reason) = REFUSED_BY_PRISM;
    let owners = ledger.owners.iter_mut();
    for (_, row) in owners.filter(|((of, _), _)| of == file) {
        assert_eq!(row["refused"], Value::Null);
        *row = json!({"file": file, "refused": reason});
    }
    let before = ledger.pairs.len();
    ledger.pairs.retain(|(of, _, _), _| of != file);
    assert_eq!(before - ledger.pairs.len(), 2);
    ledger
}

/// The bytes of the function `f` of each program, as the ledger's owner rows give them.
fn functions(ledger: &Rows) -> BTreeMap<String, String> {
    ledger.owners.keys().cloned().collect()
}

fn first_differences(differences: &[String]) -> String {
    let shown: Vec<_> = differences.iter().take(12).cloned().collect();
    format!("{} differences:\n{}", differences.len(), shown.join("\n"))
}

#[test]
fn owner_rows_equal_the_ledger() {
    let (ledger, trace) = (ledger(), rows(trace_lines()));
    let mut differences = Vec::new();
    for (key, want) in &ledger.owners {
        let got = trace.owners.get(key);
        if got != Some(want) {
            differences.push(format!("{key:?}\n  want {want}\n  got  {got:?}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{}",
        first_differences(&differences)
    );
}

/// The rows the trace has for `x` and `y` in the functions `f`, keyed as the ledger keys them.
fn traced_pairs(functions: &BTreeMap<String, String>) -> BTreeMap<(String, String), Value> {
    let trace = rows(trace_lines());
    let pairs = trace
        .pairs
        .into_iter()
        .filter_map(|((file, owner, pair), row)| {
            let name = row["pair"][0].as_str().unwrap();
            let own = functions.get(&file) == Some(&owner);
            (own && matches!(name, "x" | "y")).then_some(((file, pair), row))
        });
    pairs.collect()
}

/// Whether the line reads `name` as the programs read it: `rx(N, x)` or `ry(N, y)`. The ledger has the pairs
/// of these lines only; an edge to another line (a zero-width use, `c(x)`, `x ||= ..`) has no ledger row.
fn read_call(source: &str, line: usize, name: &str) -> bool {
    let line = source.lines().nth(line - 1).unwrap();
    line.split(&format!("r{name}(")).skip(1).any(|rest| {
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.starts_with(&format!(", {name})"))
    })
}

#[test]
fn every_traced_pair_equals_its_ledger_row() {
    let (ledger, programs) = (ledger(), programs());
    let traced = traced_pairs(&functions(&ledger));
    let (mut compared, mut differences) = (0, Vec::new());
    for ((file, pair), got) in &traced {
        let key = (file.clone(), String::new(), pair.clone());
        let Some(want) = ledger.pairs.get(&key) else {
            // Outside the ledger's population, or a `var x;`, which stores nothing.
            let (name, line) = (got["pair"][0].as_str().unwrap(), &got["pair"][2]);
            let line = line.as_u64().unwrap() as usize;
            if read_call(&programs[file], line, name) && got["failed"] != "no_store" {
                differences.push(format!("{file} {pair}\n  no ledger row\n  got  {got}"));
            }
            continue;
        };
        compared += 1;
        if want != got {
            differences.push(format!("{file} {pair}\n  want {want}\n  got  {got}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{}",
        first_differences(&differences)
    );
    assert_eq!(compared, ledger.pairs.len() - lines("no_edge.jsonl").len());
}

#[test]
fn ledger_pairs_without_an_edge_are_the_committed_list() {
    let ledger = ledger();
    let traced = traced_pairs(&functions(&ledger));
    let missing: BTreeSet<String> = ledger
        .pairs
        .keys()
        .filter(|(file, _, pair)| !traced.contains_key(&(file.clone(), pair.clone())))
        .map(|(file, _, pair)| {
            let pair: Value = serde_json::from_str(pair).unwrap();
            json!([file, pair[0], pair[1], pair[2]]).to_string()
        })
        .collect();
    let listed: BTreeSet<String> = lines("no_edge.jsonl")
        .iter()
        .map(Value::to_string)
        .collect();
    let new: Vec<_> = missing.difference(&listed).cloned().collect();
    let stale: Vec<_> = listed.difference(&missing).cloned().collect();
    assert!(
        new.is_empty() && stale.is_empty(),
        "without an edge and not listed: {}\nlisted and not missing: {}",
        first_differences(&new),
        first_differences(&stale)
    );
}

/// The pairs that `node` saw: the value of the store at the byte reached a read on the line.
fn truth() -> BTreeMap<String, Value> {
    let rows = lines("truth.jsonl").into_iter();
    let rows = rows.filter(|row| row.get("file").is_some());
    rows.map(|row| (row["file"].as_str().unwrap().to_owned(), row))
        .collect()
}

#[test]
fn the_truth_is_of_these_programs_and_generators() {
    let digest = |text: &str| -> String {
        let bytes = Sha256::digest(text.as_bytes());
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    };
    let truth = truth();
    let programs = programs();
    assert_eq!(truth.len(), programs.len());
    for (file, source) in &programs {
        assert_eq!(truth[file]["sha256"], digest(source), "{file}");
    }
    let header = &lines("truth.jsonl")[0];
    for generator in ["truth.cjs", "random_programs.py"] {
        let text = std::fs::read_to_string(fixtures().join(generator)).unwrap();
        assert_eq!(header[generator], digest(&text), "{generator}");
    }
}

#[test]
fn every_exact_of_the_ledger_is_in_the_truth_and_no_killed_is() {
    let truth = truth();
    let mut seen = BTreeMap::<&str, usize>::new();
    let mut wrong = Vec::new();
    for ((file, _, _), row) in &rows(lines("expected.jsonl")).pairs {
        let arrived = truth[file]["arrives"].as_array().unwrap();
        let arrived = arrived.contains(&row["pair"]);
        match row["graph"].as_str() {
            Some("exact") if !arrived => wrong.push(format!("{file} {row}: not observed")),
            Some("killed") if arrived => wrong.push(format!("{file} {row}: observed")),
            Some("exact") => *seen.entry("exact").or_default() += 1,
            Some("killed") => *seen.entry("killed").or_default() += 1,
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", first_differences(&wrong));
    assert_eq!(seen, BTreeMap::from([("exact", 770), ("killed", 273)]));
}

/// The trace is what makes the graph visible: `today` is the label stored, `graph` the graph's.
#[test]
fn today_is_the_stored_label() {
    let today = |file: &str, pair: Value| {
        let row = trace_lines()
            .into_iter()
            .find(|row| row["file"] == file && row["pair"] == pair);
        let row = row.unwrap_or_else(|| panic!("no row {file} {pair}"));
        (row["graph"].clone(), row["today"].clone())
    };
    // `default` above the storing `case`: the case runs first, so the old value is gone; stored `exact` today.
    assert_eq!(
        today("cases/default_before_case_store.js", json!(["x", 22, 5])),
        (json!("killed"), json!("exact"))
    );
    // A formal that one branch rewrites arrives where the other is taken; stored `killed` today.
    assert_eq!(
        today("cases/formal_default.js", json!(["y", 11, 3])),
        (json!("exact"), json!("killed"))
    );
    assert_eq!(
        today("cases/async_owner.js", json!(["x", 50, 5])),
        (json!("exact"), json!("exact"))
    );
}

#[test]
fn the_variable_changes_no_output_and_only_1_turns_it_on() {
    let run = run();
    assert!(run.plain.contains("cases/one_line_if.js"));
    assert_eq!(run.plain, run.traced);
    assert_eq!(run.plain, run.zero.0);
    assert!(!run.zero.1.lines().any(|line| line.starts_with('{')));
}

#[test]
fn round1_today_includes_published_fallbacks() {
    let repo = tempfile::tempdir().unwrap();
    let source = "function f<T>(p: T, n: T, r: T = n) {\n return p === undefined ? undefined : {p, n, r};\n}";
    std::fs::write(repo.path().join("fallback.ts"), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
        .arg(repo.path())
        .env("PRISM_JS_CFG_TRACE", "1")
        .env("PRISM_EDGES_BYTES", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stderr = String::from_utf8(out.stderr).unwrap();
    let byte = source.find("p: T").unwrap();
    let pair = json!(["p", byte, 2]);
    let row = stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|row| row["pair"] == pair)
        .unwrap_or_else(|| panic!("missing {pair}: {stderr}"));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let edge = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|edge| edge["from"]["start_byte"] == byte && edge["to"]["line"] == 2)
        .unwrap_or_else(|| panic!("missing edge for {pair}: {stdout}"));
    assert_eq!(edge["doubt"], "cfg_incomplete");
    assert_eq!(row["today"], edge["doubt"]);
}

#[test]
fn round1_today_marks_a_pruned_pair() {
    let repo = tempfile::tempdir().unwrap();
    let source = "const seen = [];\nfunction f() {\n  let x = 0;\n  switch (0) {\n    case 0: seen.push(x);\n    default: x = 1;\n    case 1: seen.push(x);\n  }\n}\nf();\nconsole.log(seen);\n";
    std::fs::write(repo.path().join("pruned.js"), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
        .arg(repo.path())
        .env("PRISM_JS_CFG_TRACE", "1")
        .env("PRISM_EDGES_BYTES", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let byte = source.find("x = 1").unwrap();
    let pair = json!(["x", byte, 5]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let row = stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|row| row["pair"] == pair)
        .unwrap_or_else(|| panic!("missing {pair}: {stderr}"));
    assert!(!stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .any(|row| {
            row["from"]["file"] == "pruned.js"
                && row["from"]["start_byte"] == byte
                && row["to"]["line"] == 5
        }));
    assert_eq!(row["today"], "no_edge");
}

fn check_nested_today(source: &str, read_line: usize, today: &str) {
    use petgraph::visit::EdgeRef;
    use prism::{
        ast::ParsedFile,
        cpg::{CodePropertyGraph, CpgEdge, CpgNode},
        languages::Language,
    };

    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("nested.js"), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
        .arg(repo.path())
        .env("PRISM_JS_CFG_TRACE", "1")
        .env("PRISM_EDGES_BYTES", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let byte = source.find("x = 1").unwrap();
    let pair = json!(["x", byte, read_line]);
    let start = source.find("() =>").unwrap();
    let end = source.find("};").unwrap() + 1;
    let span = json!([start, end]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    let row = stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|row| row["owner"] == span && row["pair"] == pair)
        .unwrap_or_else(|| panic!("missing arrow pair {pair}: {stderr}"));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut dump: Vec<_> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|edge| edge["from"]["start_byte"] == byte && edge["to"]["line"] == read_line)
        .map(|edge| {
            json!([
                edge["to"]["start_byte"],
                edge["to"]["end_byte"],
                edge["doubt"].as_str().unwrap_or("exact"),
            ])
        })
        .collect();
    // The CLI dump omits owners. Bind its byte spans and labels to the same CPG edges.
    let file = ParsedFile::parse("nested.js", source, Language::JavaScript).unwrap();
    let cpg = CodePropertyGraph::build(&BTreeMap::from([("nested.js".into(), file)]));
    let mut published = BTreeMap::new();
    let mut projection = Vec::new();
    for edge in cpg.graph.edge_references() {
        if let (
            CpgEdge::DataFlow(label),
            CpgNode::Variable {
                function,
                function_start_line,
                start_byte,
                ..
            },
            CpgNode::Variable {
                line,
                start_byte: read_start,
                end_byte: read_end,
                ..
            },
        ) = (
            edge.weight(),
            cpg.node(edge.source()),
            cpg.node(edge.target()),
        ) {
            if *start_byte == byte && *line == read_line {
                let label = label.doubt_spelling().unwrap_or("exact");
                assert!(published
                    .insert((function.as_str(), *function_start_line), label)
                    .is_none());
                projection.push(json!([read_start, read_end, label]));
            }
        }
    }
    dump.sort_by_key(Value::to_string);
    projection.sort_by_key(Value::to_string);
    assert_eq!(dump, projection);
    assert_eq!(published.remove(&("outer", 1)), Some("sameline"));
    let arrow_label = published.remove(&("inner", 2)).unwrap_or("no_edge");
    assert!(published.is_empty(), "{published:?}");
    assert_eq!(arrow_label, today);
    assert_eq!(row["today"], arrow_label, "{row}");
}

#[test]
fn today_uses_the_nested_arrows_exact_edge() {
    check_nested_today(
        "function outer() {\n  const inner = () => {\n    let x = 1;\n    return x;\n  };\n  return inner();\n}\n",
        4,
        "exact",
    );
}

#[test]
fn today_marks_a_nested_arrows_pruned_edge() {
    check_nested_today(
        "function outer() {\n  const inner = () => {\n    let x = 0;\n    switch (0) {\n      case 0: use(x);\n      default: x = 1;\n      case 1: use(x);\n    }\n  };\n  return inner();\n}\n",
        5,
        "no_edge",
    );
}
