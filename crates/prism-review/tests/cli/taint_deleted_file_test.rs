//! #1165 point 1: the words of the lines of a deleted file count in the diff dependence of a sink.

use serde_json::Value;
use std::fs;
use tempfile::TempDir;

const APP: &str = "const { exec } = require('child_process');
const app = require('express')();

function runTool(req, res) {
  exec(req.query.c);
  res.end();
}

app.get('/run', runTool);
app.get('/version', (req, res) => {
  const v = '1.0.1';
  res.end();
});
";

/// Adds line 11 in another handler.
const ELSEWHERE: &str = "diff --git a/app.js b/app.js
--- a/app.js
+++ b/app.js
@@ -10,3 +10,4 @@ app.get('/run', runTool);
 app.get('/version', (req, res) => {
+  const v = '1.0.1';
   res.end();
 });
";

/// Deletes `guarded.js`, whose only line is `line`, under the header `plus`.
fn deleting(line: &str, plus: &str) -> String {
    format!(
        "{ELSEWHERE}diff --git a/guarded.js b/guarded.js\ndeleted file mode 100644\n\
         --- a/guarded.js\n{plus}\n@@ -1 +0,0 @@\n-{line}\n"
    )
}

fn run(diff: &str, format: &str) -> Value {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("app.js"), APP).unwrap();
    let path = tmp.path().join("change.diff");
    fs::write(&path, diff).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(tmp.path()).arg("--diff").arg(&path);
    cmd.args(["--algorithm", "taint", "--format", format]);
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// `(category, severity)` of the findings at the `exec` line.
fn at_sink(doc: &Value) -> Vec<(&str, &str)> {
    let findings = doc["findings"].as_array().unwrap().iter();
    findings
        .filter(|f| f["line"] == 5)
        .map(|f| {
            (
                f["category"].as_str().unwrap(),
                f["severity"].as_str().unwrap(),
            )
        })
        .collect()
}

const GUARD: &str = "app.use('/run', requireAdmin(runTool));";

#[test]
fn a_deleted_file_that_names_the_handler_keeps_the_sink() {
    for plus in [
        "+++ /dev/null",
        "+++ /dev/null\t1970-01-01 00:00:00.000000000 +0000",
        // A header prism cannot read as a path: its deleted lines count as well.
        "+++ \"b/guarded.js",
    ] {
        let diff = deleting(GUARD, plus);
        let doc = run(&diff, "json");
        assert_eq!(at_sink(&doc), [("taint_sink", "warning")], "{plus}\n{doc}");
        let doc = run(&diff, "review");
        assert_eq!(at_sink(&doc), [("taint_sink", "warning")], "{plus}\n{doc}");
    }
}

#[test]
fn a_deleted_file_that_does_not_name_the_handler_does_not() {
    let other = deleting("app.use('/other', requireAdmin(other));", "+++ /dev/null");
    for diff in [ELSEWHERE, other.as_str()] {
        let doc = run(diff, "json");
        let preexisting = [("taint_sink_preexisting", "suggestion")];
        assert_eq!(at_sink(&doc), preexisting, "{doc}");
    }
}
