//! True `taint_sink` findings after a JS constant-true loop under `--min-confidence exact` (#1096 round 3, #797). The
//! loop holds a kill that writes nothing to the tainted value; the flow is `exact` through the loop's header exit,
//! which goes only when every kill in the statement is on the accept list of `js_loops/exit_cert.rs`.
use super::min_confidence_test::command_output;
use serde_json::Value;

/// The `taint_sink` results of `source`, changed on `line`.
fn sinks(source: &str, line: usize) -> usize {
    let extra = ["--resolution", "scoped", "--min-confidence", "exact"];
    let files = [("a.js", source)];
    let output = command_output(&files, "a.js", line, "taint", Some("sarif"), false, &extra);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{error}");
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    let results = doc["runs"][0]["results"].as_array().unwrap();
    let sink = |r: &&Value| {
        r["ruleId"]
            .as_str()
            .is_some_and(|id| id.contains("taint_sink"))
    };
    results.iter().filter(sink).count()
}

#[test]
fn test_javascript_exact_taint_sink_after_a_computed_member_write() {
    let source = "function handler(req, res, q) {\n  const job = {};\n  job.cmd = req.body.cmd;\n  while (true) {\n    const row = q.shift();\n    job[row.id] = row.value;\n    if (!q.length) {\n      break;\n    }\n  }\n  exec(job.cmd);\n}\n";
    assert_eq!(sinks(source, 3), 1);
}

#[test]
fn test_javascript_exact_taint_sink_after_a_bare_var() {
    let source = "function handler(req, res, q) {\n  while (true) {\n    var last;\n    const line = q.shift();\n    if (!line) {\n      break;\n    }\n    last = req.body.cmd + line;\n  }\n  exec(last);\n}\n";
    assert_eq!(sinks(source, 8), 1);
}

#[test]
fn test_javascript_exact_taint_sink_after_a_callback_with_its_own_name() {
    let var = "function handler(req, res, q) {\n  let cmd = req.body.cmd;\n  while (true) {\n    q.each(function (row) { var cmd = row.id; log(cmd); });\n    if (!q.length) {\n      break;\n    }\n  }\n  exec(cmd);\n}\n";
    assert_eq!(sinks(var, 2), 1);
    let formal = "function handler(req, res, q) {\n  let cmd = req.body.cmd;\n  while (true) {\n    q.each((cmd) => { cmd = cmd.trim(); log(cmd); });\n    if (!q.length) {\n      break;\n    }\n  }\n  exec(cmd);\n}\n";
    assert_eq!(sinks(formal, 2), 1);
}
