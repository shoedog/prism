//! #1256 through the binary: the way through a React state is found cold, from a full cache hit
//! and after an edit of the import or of the setter, in JSON and in text. The review does not
//! take it. The MCP test `react_state_view_test` shows the same marks.

use serde_json::Value;
use std::path::Path;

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
const SEED: &str = "a.jsx:5";
const SINK: &str = "a.jsx:8";

/// The answer as printed, and whether the CPG came from the cache.
fn nav(dir: &Path, cache: Option<&Path>, sink: Option<&str>, format: &str) -> (String, bool) {
    let mut command = crate::prism_bin().unwrap();
    command.arg("nav");
    match cache {
        Some(cache) => command.arg("--cache-dir").arg(cache),
        None => command.arg("--no-cache"),
    };
    command.args(["taint-reaches", "--repo"]).arg(dir);
    command.args(["--source", SEED, "--format", format]);
    if let Some(sink) = sink {
        command.args(["--sink", sink]);
    }
    let out = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    let hit = cache.is_some() && !stderr.contains("nav cache:");
    (String::from_utf8(out.stdout).unwrap(), hit)
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn verdict(dir: &Path, cache: Option<&Path>) -> (Value, bool) {
    let (out, hit) = nav(dir, cache, Some(SINK), "json");
    (json(&out), hit)
}

#[test]
fn the_state_step_is_the_same_cold_from_the_cache_and_after_edits_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.jsx");
    std::fs::write(&file, GOAL).unwrap();

    let (cold, hit) = verdict(dir.path(), Some(cache.path()));
    assert!(!hit);
    assert_eq!(cold["reasoning"]["reachability"], "Reached");
    let source = &cold["reasoning"]["per_sink"][0]["sources"][0];
    assert_eq!(source["through_state"], true);
    let (warm, hit) = verdict(dir.path(), Some(cache.path()));
    assert!(hit);
    assert_eq!(warm, cold);
    assert_eq!(verdict(dir.path(), None).0, cold);

    // Only the import, then only the setter's argument: away, back, each as a clean build.
    for (from, to) in [
        ("from \"react\"", "from \"preact\""),
        ("setX({ text: v })", "setX({ text: 1 })"),
    ] {
        std::fs::write(&file, GOAL.replace(from, to)).unwrap();
        let (edited, hit) = verdict(dir.path(), Some(cache.path()));
        assert!(!hit, "{to}");
        assert_eq!(edited["reasoning"]["reachability"], "NotReached", "{to}");
        assert_eq!(edited, verdict(dir.path(), None).0, "{to}");

        std::fs::write(&file, GOAL).unwrap();
        let (back, hit) = verdict(dir.path(), Some(cache.path()));
        assert!(!hit, "{from}");
        assert_eq!(back, cold, "{from}");
    }
}

#[test]
fn the_mark_is_in_json_and_in_text_with_and_without_a_sink() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jsx"), GOAL).unwrap();
    let (frontier, _) = nav(dir.path(), None, None, "json");
    let frontier = json(&frontier);
    let marked: Vec<_> = frontier["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["why"][0]["Reasoning"]["TaintedBy"]["through_state"] == true)
        .map(|item| item["location"]["start_line"].as_u64().unwrap())
        .collect();
    assert_eq!(marked, [3, 8]);

    let (text, _) = nav(dir.path(), None, None, "text");
    let lines: Vec<_> = text
        .lines()
        .filter(|line| line.contains("(through React state)"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(
        lines.iter().all(|line| line.contains("tainted by")),
        "{text}"
    );

    let (text, _) = nav(dir.path(), None, Some(SINK), "text");
    assert!(text.contains("Reached (through React state)"), "{text}");
    assert!(text.contains("ReactStateUpdate"), "{text}");
}

#[test]
fn the_review_does_not_take_the_state_step() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.jsx"), GOAL).unwrap();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        r#"{"files":[{"file_path":"a.jsx","modify_type":"Modified","diff_lines":[5]}]}"#,
    )
    .unwrap();
    for context in ["off", "imports"] {
        let out = crate::prism_std()
            .args(["--no-cache", "--repo"])
            .arg(dir.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", "json"])
            .args(["--taint-context", context])
            .output()
            .unwrap();
        assert!(out.status.success());
        let review: Value = serde_json::from_slice(&out.stdout).unwrap();
        let findings = review["findings"].as_array().unwrap();
        assert!(findings.is_empty(), "{context}: {findings:?}");
    }
}
