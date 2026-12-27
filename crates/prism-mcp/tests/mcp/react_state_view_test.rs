//! #1256 through MCP `taint_reaches`: the way through a React state carries its mark in the
//! canonical JSON and in concise Markdown, also when the answer is clipped. The CLI test
//! `nav_react_state_test` pins the same marks.

use assert_cmd::Command;
use serde_json::{json, Value};

const GOAL: &str = "import { useState } from \"react\";
export function Page() {
  const [x, setX] = useState({ text: \"\" });
  const run = (e) => {
    const v = e.target.value;
    setX({ text: v });
  };
  document.write(x.text);
  return <input onChange={run} />;
}
";

/// The tool result of one call on the goal program.
fn call(arguments: Value) -> String {
    call_on(GOAL, arguments)
}

fn call_on(source: &str, arguments: Value) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jsx"), source).unwrap();
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"state","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"taint_reaches","arguments":arguments}}),
    ];
    let stdin = messages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect::<String>();
    let output = Command::cargo_bin("prism-mcp")
        .unwrap()
        .args(["--repo"])
        .arg(dir.path())
        .args(["--eager", "--no-cache"])
        .write_stdin(stdin)
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let response = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["id"] == 2)
        .expect("tools/call response");
    assert_eq!(response["result"]["isError"], false, "{response}");
    response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn loc(line: usize) -> Value {
    json!({"kind":"loc","file":"a.jsx","line":line})
}

fn arguments(sinks: &[usize], format: &str, verbosity: &str, max_results: usize) -> Value {
    let mut arguments = json!({
        "format": format,
        "verbosity": verbosity,
        "max_results": max_results,
        "sources": [loc(5)],
    });
    if !sinks.is_empty() {
        arguments["sinks"] = sinks.iter().map(|&line| loc(line)).collect();
    }
    arguments
}

#[test]
fn a_clipped_and_compacted_witness_keeps_the_mark() {
    // Two sink lines and one result: the source detail is compacted.
    let text = call(arguments(&[8, 6], "canonical_json", "concise", 1));
    let evidence: Value = serde_json::from_str(&text).unwrap();
    let sinks = evidence["reasoning"]["per_sink"].as_array().unwrap();
    assert_eq!(sinks.len(), 1, "{evidence}");
    assert!(evidence["graph"].is_null());
    let source = &sinks[0]["sources"][0];
    assert_eq!(source["through_state"], true, "{evidence}");

    let text = call(arguments(&[8, 6], "agent_markdown", "concise", 1));
    assert!(text.contains("Reached (through React state)"), "{text}");
    assert!(text.contains("Through React state"), "{text}");
}

#[test]
fn a_frontier_and_its_witness_edges_show_the_step() {
    let text = call(arguments(&[], "agent_markdown", "concise", 50));
    let marked: Vec<_> = text
        .lines()
        .filter(|line| line.contains("(through React state)"))
        .collect();
    assert_eq!(marked.len(), 2, "{text}");

    let text = call(arguments(&[], "canonical_json", "detailed", 50));
    let evidence: Value = serde_json::from_str(&text).unwrap();
    let marked = evidence["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["why"][0]["Reasoning"]["TaintedBy"]["through_state"] == true)
        .count();
    assert_eq!(marked, 2, "{evidence}");

    let text = call(arguments(&[8], "agent_markdown", "detailed", 50));
    assert!(text.contains("· StateUpdate"), "{text}");
    assert!(!text.contains("Unknown witness edge"), "{text}");
}

#[test]
fn review_round_one_mcp_cut_keeps_the_ordinary_frontier_first() {
    let source = GOAL.replace(
        "    setX",
        "    const a = v;\n    const b = a;\n    console.log(b);\n    setX",
    );
    let ordinary = source.replace("setX({ text: v });", "log({ text: v });");
    let query = |program, max| {
        serde_json::from_str::<Value>(&call_on(
            program,
            arguments(&[], "canonical_json", "detailed", max),
        ))
        .unwrap()
    };
    let baseline = query(&ordinary, 50);
    let expected = baseline["items"].as_array().unwrap();
    assert!(expected.len() > 3, "{baseline}");
    let full = query(&source, 50);
    assert!(full["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| { row["why"][0]["Reasoning"]["TaintedBy"]["through_state"] == true }));
    // The two programs differ in the setter's name, so bytes are left out of the comparison.
    let places = |answer: &Value| -> Vec<(Value, Value, Value)> {
        let rows = answer["items"].as_array().unwrap();
        rows.iter()
            .map(|row| {
                let read = &row["symbol"]["Variable"];
                let line = &row["location"]["start_line"];
                (line.clone(), read["path"].clone(), read["access"].clone())
            })
            .collect()
    };
    let cut = query(&source, expected.len());
    assert_eq!(places(&cut), places(&baseline));
}
