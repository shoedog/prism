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
    run_with(diff, format, &[])
}

fn run_with(diff: &str, format: &str, extra: &[&str]) -> Value {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("app.js"), APP).unwrap();
    let path = tmp.path().join("change.diff");
    fs::write(&path, diff).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(tmp.path()).arg("--diff").arg(&path);
    cmd.args(["--algorithm", "taint", "--format", format]);
    cmd.args(extra);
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

/// `--files` chooses what is reviewed, not which deleted lines count for it.
#[test]
fn a_deleted_file_that_files_leaves_out_keeps_the_sink() {
    let diff = deleting(GUARD, "+++ /dev/null");
    let doc = run_with(&diff, "json", &["--files", "app.js"]);
    assert_eq!(at_sink(&doc), [("taint_sink", "warning")], "{doc}");
}

/// The snapshot check of `--git` and `--staged` has no file to check for a deleted one.
#[test]
fn a_deleted_file_in_a_git_diff_keeps_the_sink() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    let git = |args: &[&str]| {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C").arg(repo);
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
        cmd.args(["-c", "commit.gpgsign=false"]).args(args);
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
    };
    git(&["init", "-q"]);
    let before = APP.replace("  const v = '1.0.1';\n", "");
    fs::write(repo.join("app.js"), before).unwrap();
    fs::write(repo.join("guarded.js"), format!("{GUARD}\n")).unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    fs::write(repo.join("app.js"), APP).unwrap();
    fs::remove_file(repo.join("guarded.js")).unwrap();
    git(&["add", "-A"]);
    for source in [&["--git", "HEAD"][..], &["--staged"][..]] {
        let mut cmd = crate::prism_bin().unwrap();
        cmd.arg("--repo").arg(repo).args(source);
        cmd.args(["--algorithm", "taint", "--format", "json"]);
        let out = cmd.output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{source:?} {stderr}");
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(at_sink(&doc), [("taint_sink", "warning")], "{doc}");
    }
}
