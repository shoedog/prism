//! #891: a cross-file `free_single` call from a JS-family caller reports NameOnly. The demotion
//! changes only the reported call-resolution grade: the navigation score of the call edge and
//! the `call-stats` grade counters. Every DataFlow edge and its label is main's (each expected
//! `dfg-stats --edges` line below is the merge base's output for the fixture).

use std::path::Path;

const LIB: &str = "function id(v) {\n  sink(v);\n}\n";
const APP: &str = "function run(input) {\n  id(input);\n}\n";

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    dir
}

fn nav(repo: &Path, args: &[&str]) -> String {
    let out = crate::prism_bin()
        .unwrap()
        .arg("nav")
        .arg("--no-cache")
        .arg(args[0])
        .arg("--repo")
        .arg(repo)
        .args(&args[1..])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// `(name, score, resolution kind)` of every item of a `callers`/`callees` query.
fn scores(repo: &Path, query: &str, symbol: &str) -> Vec<(String, f64, String)> {
    let json: serde_json::Value =
        serde_json::from_str(&nav(repo, &[query, "--symbol", symbol, "--format", "json"])).unwrap();
    json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let kind = item["why"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|why| why["Resolution"]["kind"].as_str())
                .unwrap_or("-");
            (
                item["symbol"]["Function"]["name"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                item["score"].as_f64().unwrap(),
                kind.to_string(),
            )
        })
        .collect()
}

fn call_stats(repo: &Path) -> serde_json::Value {
    serde_json::from_str(&nav(repo, &["call-stats"])).unwrap()
}

/// `dfg-stats --edges` lines (edges only, no summary line).
fn edges(repo: &Path) -> Vec<String> {
    nav(repo, &["dfg-stats", "--edges"])
        .lines()
        .filter(|line| line.starts_with("{\"from\""))
        .map(str::to_string)
        .collect()
}

fn edge(from: (&str, usize, &str, &str), to: (&str, usize, &str, &str), label: &str) -> String {
    let end = |(file, line, path, access): (&str, usize, &str, &str)| {
        let (base, fields) = match path.split_once('.') {
            Some((base, field)) => (base, format!("[\"{field}\"]")),
            None => (path, "[]".to_string()),
        };
        format!(
            "{{\"file\":\"{file}\",\"line\":{line},\"path\":{{\"base\":\"{base}\",\"fields\":{fields}}},\"access\":\"{access}\"}}"
        )
    };
    let (confidence, doubt) = match label {
        "exact" => ("exact", "null".to_string()),
        doubt => ("nameonly", format!("\"{doubt}\"")),
    };
    format!(
        "{{\"from\":{},\"to\":{},\"confidence\":\"{confidence}\",\"doubt\":{doubt}}}",
        end(from),
        end(to)
    )
}

#[test]
fn a_demoted_call_reports_name_only_in_navigation() {
    let dir = repo(&[("lib.js", LIB), ("app.js", APP)]);
    assert_eq!(
        scores(dir.path(), "callees", "run"),
        [("id".to_string(), 0.6, "free_single".to_string())]
    );
    assert_eq!(
        scores(dir.path(), "callers", "id"),
        [("run".to_string(), 0.6, "free_single".to_string())]
    );
    // Control: an import-proven call of the same callee stays Exact.
    let lib = "export function id(v) {\n  sink(v);\n}\n";
    let app = "import { id } from './lib.js';\nexport function run(input) {\n  id(input);\n}\n";
    let dir = repo(&[("lib.js", lib), ("app.js", app)]);
    let [(name, score, _)] = scores(dir.path(), "callees", "run").try_into().unwrap();
    assert_eq!((name.as_str(), score), ("id", 1.0));
}

#[test]
fn a_demoted_call_counts_name_only_in_call_stats_and_its_labels_are_mains() {
    let dir = repo(&[("lib.js", LIB), ("app.js", APP)]);
    let stats = call_stats(dir.path());
    assert_eq!(stats["kind_nameonly"]["free_single"], 1, "{stats:#}");
    assert!(
        stats["kind_exact"].get("free_single").is_none(),
        "{stats:#}"
    );
    // Main's DataFlow labels: the argument edge stays Exact.
    let labels = &stats["dfg_labels"];
    assert_eq!(
        (
            labels["dfg_label_exact"].as_u64(),
            labels["dfg_label_nameonly_call"].as_u64()
        ),
        (Some(3), Some(0)),
        "{labels:#}"
    );
}

/// Main's edges of the demoted call `id(input)`: the fixed slot into the formal is Exact.
#[test]
fn a_demoted_calls_argument_edge_is_mains() {
    let dir = repo(&[("lib.js", LIB), ("app.js", APP)]);
    assert_eq!(
        edges(dir.path()),
        [
            edge(
                ("app.js", 1, "input", "def"),
                ("app.js", 2, "input", "use"),
                "exact"
            ),
            edge(
                ("app.js", 2, "input", "use"),
                ("lib.js", 1, "v", "def"),
                "exact"
            ),
            edge(
                ("lib.js", 1, "v", "def"),
                ("lib.js", 2, "v", "use"),
                "exact"
            ),
        ]
    );
}

/// Sol round 6: beside an argument-follow call `cb(other)` of the same callee, main publishes
/// the demoted call's fixed slot Exact and the argument-follow edge `call_nameonly`.
#[test]
fn a_demoted_call_beside_an_argument_follow_call_keeps_mains_labels() {
    let lib = "export function id(v) {\n  sink(v);\n}\n";
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb, other) {\n  \
        id(input); cb(other);\n}\nexport function start(input, other) {\n  \
        run(input, callback, other);\n}\n";
    let dir = repo(&[("lib.js", lib), ("app.js", app)]);
    let crossing: Vec<String> = edges(dir.path())
        .into_iter()
        .filter(|line| line.contains("\"to\":{\"file\":\"lib.js\""))
        .filter(|line| line.contains("\"from\":{\"file\":\"app.js\""))
        .collect();
    assert_eq!(
        crossing,
        [
            edge(
                ("app.js", 3, "input", "use"),
                ("lib.js", 1, "v", "def"),
                "exact"
            ),
            edge(
                ("app.js", 3, "other", "use"),
                ("lib.js", 1, "v", "def"),
                "call_nameonly"
            ),
        ]
    );
}

/// Sol round 6: a literal leaf of a demoted call into the callee's read keeps main's label.
#[test]
fn a_demoted_literal_leaf_keeps_mains_label() {
    let lib = "export function id(opts) {\n  sink(opts.type);\n}\n";
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb) {\n  \
        id({ type: input }); cb();\n}\nexport function start(input) {\n  run(input, callback);\n}\n";
    let dir = repo(&[("lib.js", lib), ("app.js", app)]);
    assert!(
        edges(dir.path()).contains(&edge(
            ("app.js", 3, "input", "use"),
            ("lib.js", 2, "opts.type", "use"),
            "exact"
        )),
        "{:#?}",
        edges(dir.path())
    );
}

const BOTH_CHANGED: &str = "\
diff --git a/lib.js b/lib.js
--- a/lib.js
+++ b/lib.js
@@ -1,3 +1,3 @@
 function id(v) {
-  return v;
+  sink(v);
 }
diff --git a/app.js b/app.js
--- a/app.js
+++ b/app.js
@@ -1,3 +1,3 @@
 function run(input) {
-  id(0);
+  id(input);
 }
";

/// The grade of every finding of a scoped Membrane review at `floor`.
fn membrane_grades(repo: &Path, floor: &str) -> Vec<String> {
    let diff = repo.join("change.patch");
    std::fs::write(&diff, BOTH_CHANGED).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(repo)
        .arg("--diff")
        .arg(&diff)
        .args(["--algorithm", "membraneslice", "--resolution", "scoped"])
        .args(["--min-confidence", floor, "--format", "sarif"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    json["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| {
            let of = |key: &str| result["properties"][key].as_str().unwrap().to_string();
            format!("{} {}", of("function_name"), of("confidence"))
        })
        .collect()
}

/// A review finding whose evidence is the demoted call edge is NameOnly: kept by default and
/// dropped by `--min-confidence exact`. The import-proven call keeps its Exact finding.
#[test]
fn a_finding_from_a_demoted_call_is_name_only_in_review() {
    let dir = repo(&[("lib.js", LIB), ("app.js", APP)]);
    assert_eq!(membrane_grades(dir.path(), "nameonly"), ["run nameonly"]);
    assert!(membrane_grades(dir.path(), "exact").is_empty());

    let lib = "export function id(v) {\n  sink(v);\n}\n";
    let app = "import { id } from './lib.js';\nexport function run(input) {\n  id(input);\n}\n";
    let dir = repo(&[("lib.js", lib), ("app.js", app)]);
    assert_eq!(membrane_grades(dir.path(), "exact"), ["run exact"]);
}
