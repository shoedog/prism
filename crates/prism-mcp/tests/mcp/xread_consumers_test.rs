use assert_cmd::Command;
use serde_json::{json, Value};

#[test]
fn xread_consumer_target_graphs() {
    for (path, prefix, suffix, offset) in [
        ("a.h", "", "", 0),
        ("a.cpp", "", "", 0),
        ("A.java", "class A {\n", "}\n", 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(path),format!("{prefix}int f(int x) {{\n int y=x;\n int z=0;\n sink(y);\n sink(z);\n return y;\n}}\n{suffix}")).unwrap();
        for (sink, reached) in [(4, true), (5, false)] {
            let messages = [
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"xread","version":"0"}}}),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"taint_reaches","arguments":{"sources":[{"kind":"loc","file":path,"line":2+offset}],"sinks":[{"kind":"loc","file":path,"line":sink+offset}],"verbosity":"detailed"}}}),
            ];
            let stdin = messages
                .iter()
                .map(|m| format!("{m}\n"))
                .collect::<String>();
            let output = Command::cargo_bin("prism-mcp")
                .unwrap()
                .env("PRISM_MCP_STRUCTURED_CONTENT", "always")
                .args(["--eager", "--no-cache", "--repo"])
                .arg(dir.path())
                .write_stdin(stdin)
                .assert()
                .success()
                .get_output()
                .clone();
            let response = String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find(|v| v["id"] == 2)
                .unwrap();
            assert_eq!(response["result"]["isError"], false, "{response}");
            let payload = &response["result"]["structuredContent"];
            assert!(payload.is_object(), "canonical Evidence: {response}");
            let verdict = payload["reasoning"]["reachability"]
                .as_str()
                .expect("reachability verdict");
            assert_eq!(verdict == "Reached", reached, "{path}: {payload}");
            if reached {
                assert!(!payload["graph"]["edges"].as_array().unwrap().is_empty());
            }
        }
    }
}
