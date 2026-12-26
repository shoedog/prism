//! #1245: which calls the taint sinks take from a module, through the binary, and the same findings
//! cold, from the cache, and after a partial rebuild.

#[path = "../../src/algorithms/taint/js_ts/binding_programs.rs"]
mod programs;

use serde_json::Value;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// A diff that adds every line of every file.
fn adding(files: &[(&str, &str)]) -> String {
    files
        .iter()
        .map(|(name, source)| {
            let lines: String = source.lines().map(|line| format!("+{line}\n")).collect();
            format!(
                "diff --git a/{name} b/{name}\nnew file mode 100644\n--- /dev/null\n+++ b/{name}\n\
                 @@ -0,0 +1,{} @@\n{lines}",
                source.lines().count()
            )
        })
        .collect()
}

/// Writes the files and returns the `taint` findings of a diff that adds them.
fn findings(repo: &Path, files: &[(&str, &str)], cache: Option<&Path>) -> Vec<Value> {
    for (name, source) in files {
        fs::write(repo.join(name), source).unwrap();
    }
    let outside = TempDir::new().unwrap();
    let diff = outside.path().join("change.diff");
    fs::write(&diff, adding(files)).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(repo).arg("--diff").arg(&diff);
    cmd.args(["--algorithm", "taint", "--format", "json"]);
    match cache {
        Some(dir) => cmd.arg("--cache-dir").arg(dir),
        None => cmd.arg("--no-cache"),
    };
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let document: Value = serde_json::from_slice(&out.stdout).unwrap();
    document["findings"].as_array().unwrap().clone()
}

fn has_sink(findings: &[Value], file: &str) -> bool {
    findings
        .iter()
        .any(|f| f["category"] == "taint_sink" && f["file"] == file)
}

#[test]
fn module_binding_programs_have_their_sink() {
    let mut wrong = Vec::new();
    for &(name, source, sink) in programs::PROGRAMS {
        let extensions: &[&str] = if programs::TS_ONLY.contains(&name) {
            &["ts", "tsx"]
        } else {
            &["js", "ts", "tsx"]
        };
        for extension in extensions {
            let repo = TempDir::new().unwrap();
            let file = format!("app.{extension}");
            let found = findings(repo.path(), &[(&file, source)], None);
            if has_sink(&found, &file) != sink {
                wrong.push(format!("{name} ({extension}): {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn program(name: &str) -> &'static str {
    let found = programs::PROGRAMS.iter().find(|program| program.0 == name);
    found.unwrap().1
}

#[test]
fn cache_hit_and_partial_rebuild_find_the_same() {
    let repo = TempDir::new().unwrap();
    let cache = TempDir::new().unwrap();
    let second = program("second_declarator");
    let yaml = program("bare_yaml_load");
    let check = |yaml: &str, stage: &str| {
        let files = [("first.js", second), ("second.js", yaml)];
        let cached = findings(repo.path(), &files, Some(cache.path()));
        assert!(has_sink(&cached, "first.js"), "{stage}: {cached:?}");
        assert!(has_sink(&cached, "second.js"), "{stage}: {cached:?}");
        assert_eq!(cached, findings(repo.path(), &files, None), "{stage}");
    };
    check(yaml, "cold");
    assert!(
        fs::read_dir(cache.path()).unwrap().next().is_some(),
        "nothing was cached"
    );
    check(yaml, "warm");
    check(&format!("{yaml}const added = 1;\n"), "partial rebuild");
}
