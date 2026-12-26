//! #1256 slice 2a through MCP `taint_reaches`: the value a closure reads is found, and an
//! edit that replaces it inside the closure removes the answer. The CLI test
//! `nav_closure_reads_test` pins the same answer.

use assert_cmd::Command;
use serde_json::{json, Value};

// Node: eval gets the input.
const CAPTURED: &str = "function page(input) {\n  const q = input;\n  const run = () => {\n    eval(q);\n  };\n  run();\n}\n";
// Node: eval gets "safe".
const REPLACED: &str = "function page(input) {\n  const q = input;\n  const run = () => {\n    const q = \"safe\";\n    eval(q);\n  };\n  run();\n}\n";

fn call(repo: &std::path::Path, sink_line: usize) -> Value {
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"closures","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"taint_reaches","arguments":{
            "format": "canonical_json",
            "verbosity": "detailed",
            "sources": [{"kind":"loc","file":"a.js","line":2}],
            "sinks": [{"kind":"loc","file":"a.js","line":sink_line}]
        }}}),
    ];
    let stdin = messages
        .iter()
        .map(|m| format!("{m}\n"))
        .collect::<String>();
    let output = Command::cargo_bin("prism-mcp")
        .unwrap()
        .args(["--repo"])
        .arg(repo)
        .args(["--eager", "--no-cache"])
        .write_stdin(stdin)
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let response = stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["id"] == 2)
        .expect("tools/call response");
    assert_eq!(response["result"]["isError"], false, "{response}");
    serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

/// The witness edges as `(from line, to line, kind)`.
fn witness(evidence: &Value) -> Vec<(u64, u64, String)> {
    let Some(nodes) = evidence["graph"]["nodes"].as_array() else {
        return Vec::new();
    };
    let line = |at: &Value| {
        nodes[at.as_u64().unwrap() as usize]["location"]["start_line"]
            .as_u64()
            .unwrap()
    };
    evidence["graph"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let kind = edge["kind"].as_str().unwrap().to_string();
            (line(&edge["from"]), line(&edge["to"]), kind)
        })
        .collect()
}

#[test]
fn mcp_taint_reaches_a_closure_read_and_drops_it_after_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.js"), CAPTURED).unwrap();
    let captured = call(dir.path(), 4);
    assert_eq!(captured["reasoning"]["reachability"], "Reached");
    assert_eq!(
        witness(&captured),
        [
            (2, 2, "AssignmentPropagation".to_string()),
            (2, 4, "DataFlow".to_string()),
        ]
    );

    std::fs::write(dir.path().join("a.js"), REPLACED).unwrap();
    let replaced = call(dir.path(), 5);
    assert_eq!(replaced["reasoning"]["reachability"], "NotReached");
    assert_eq!(witness(&replaced), []);
}
