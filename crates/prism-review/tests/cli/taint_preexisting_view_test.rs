//! #622 D1 end to end: how a pre-existing `taint_sink` is shown in every output format, and what a
//! deletion-only hunk of a unified diff does.

use serde_json::Value;
use std::fs;
use tempfile::TempDir;

const APP: &str = "const express = require('express');
const { exec } = require('child_process');
const app = express();
app.get('/run', (req, res) => {
  const c = req.query.c;
  exec(c);
  res.end();
});

app.get('/version', (req, res) => {
  const v = '1.0.1';
  res.end();
});
";

/// Adds line 11 in the other handler.
const ELSEWHERE: &str = "--- a/app.js
+++ b/app.js
@@ -10,3 +10,4 @@
 app.get('/version', (req, res) => {
+  const v = '1.0.1';
   res.end();
 });
";

fn run(diff: &str, extra: &[&str]) -> (Value, String) {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("app.js"), APP).unwrap();
    let path = dir.join("change.diff");
    fs::write(&path, diff).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(dir).arg("--diff").arg(&path);
    cmd.args(["--algorithm", "taint"]).args(extra);
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stderr}");
    (serde_json::from_slice(&out.stdout).unwrap(), stderr)
}

/// `(category, severity)` of the findings at the sink line.
fn at_sink(doc: &Value) -> Vec<(String, String)> {
    doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["line"] == 6)
        .map(|f| {
            let text = |key: &str| f[key].as_str().unwrap().to_string();
            (text("category"), text("severity"))
        })
        .collect()
}

fn json_sink(diff: &str) -> (String, String) {
    let found = at_sink(&run(diff, &["--format", "json"]).0);
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

fn preexisting() -> (String, String) {
    ("taint_sink_preexisting".into(), "suggestion".into())
}

fn diff_dependent() -> (String, String) {
    ("taint_sink".into(), "warning".into())
}

#[test]
fn review_hides_and_counts_a_preexisting_sink() {
    let (doc, _) = run(ELSEWHERE, &["--format", "review"]);
    assert!(at_sink(&doc).is_empty(), "{doc}");
    assert_eq!(doc["findings_below_floor"], 1, "{doc}");
    let extra = ["--format", "review", "--review-min-severity", "suggestion"];
    let (doc, _) = run(ELSEWHERE, &extra);
    assert_eq!(at_sink(&doc), [preexisting()], "{doc}");
    assert!(doc.get("findings_below_floor").is_none(), "{doc}");
}

#[test]
fn sarif_reports_a_preexisting_sink_as_a_described_note() {
    let (doc, _) = run(ELSEWHERE, &["--format", "sarif"]);
    let run = &doc["runs"][0];
    let results = run["results"].as_array().unwrap();
    let sink: Vec<&Value> = results
        .iter()
        .filter(|r| r["properties"]["category"] == "taint_sink_preexisting")
        .collect();
    assert_eq!(sink.len(), 1, "{doc}");
    assert_eq!(sink[0]["level"], "note", "{doc}");
    let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
    let rule = rules.iter().find(|r| r["id"] == sink[0]["ruleId"]).unwrap();
    assert!(rule.to_string().contains("no line of the diff"), "{rule}");
}

#[test]
fn targets_keep_a_preexisting_sink_with_the_sink_mapping() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("app.js"), APP).unwrap();
    let diff = tmp.path().join("change.diff");
    fs::write(&diff, ELSEWHERE).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("targets").arg("--repo").arg(tmp.path());
    cmd.arg("--diff").arg(&diff).args(["--algorithm", "taint"]);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let targets = doc["targets"].as_array().unwrap();
    let sink = targets.iter().find(|t| t["site"]["line"] == 6).unwrap();
    assert_eq!(sink["category"], "taint_sink_preexisting", "{sink}");
    assert_eq!(sink["severity"], "suggestion", "{sink}");
    assert_eq!(
        sink["expected"]["property"], "not_reached_by_taint",
        "{sink}"
    );
}

/// A deletion-only hunk leaves no added line; its anchor stands for it.
fn with_deletion(old: &str, new: &str, context: [&str; 2]) -> String {
    let [before, after] = context;
    format!("{ELSEWHERE}@@ -{old} +{new} @@\n{before}-  check(req);\n{after}")
}

#[test]
fn deletion_in_the_handler_keeps_the_sink() {
    // Control before the category exists: a guard removed between the source and the sink.
    let context = ["   const c = req.query.c;\n", "   exec(c);\n"];
    assert_eq!(
        json_sink(&with_deletion("5,3", "5,2", context)),
        diff_dependent()
    );
    // The same hunk without context lines, as `git diff -U0` writes it.
    assert_eq!(
        json_sink(&with_deletion("6,1", "5,0", ["", ""])),
        diff_dependent()
    );
}

#[test]
fn deletion_elsewhere_does_not_keep_the_sink() {
    let context = ["   const v = '1.0.1';\n", "   res.end();\n"];
    let diff = with_deletion("11,3", "11,2", context);
    assert_eq!(json_sink(&diff), preexisting());
}

/// The function that was removed stood before the handler: its own blank line closes the hunk, so
/// the handler below is untouched.
#[test]
fn a_whole_function_deleted_above_the_handler_does_not_keep_the_sink() {
    let diff = format!(
        "{ELSEWHERE}@@ -3,6 +3,2 @@\n const app = express();\n-function old() {{\n-  return 1;\n-}}\n-\n app.get('/run', (req, res) => {{\n"
    );
    assert_eq!(json_sink(&diff), preexisting());
}

/// A guard line removed directly above the handler (a decorator, a wrapper) touches the handler.
#[test]
fn a_line_deleted_directly_above_the_handler_keeps_the_sink() {
    let context = [
        " const app = express();\n",
        " app.get('/run', (req, res) => {\n",
    ];
    assert_eq!(
        json_sink(&with_deletion("3,3", "3,2", context)),
        diff_dependent()
    );
}
