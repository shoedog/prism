/// Trivial same-function source->sink: `user` (line 2) flows into `value` and
/// reaches `sink(value)` (line 4) within one function, so `reasoning.reachability`
/// must be `"Reached"` in `--format json` output. Mirrors the library-level
/// fixture in tests/reasoning/taint_reaches_test.rs.
#[test]
fn taint_reaches_reports_reachability_in_json() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.py"),
        "def f():\n    user = input()\n    value = user\n    sink(value)\n",
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source", "app.py:2", "--sink", "app.py:4", "--format", "json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["reasoning"]["reachability"], "Reached");
}

const GO_MULTI_RETURN: &str = r#"package p
import "os/exec"
type I interface { M() string }
type A struct{}
type B struct{}
func (A) M() string {
    input := "untrusted command"
    return input
}
func (B) M() string { return "true" }
func run(i I) {
    cmd := i.M()
    exec.Command(cmd)
}
"#;

const GO_WRAPPED_COMPETITION: &str = r#"package p
import "os/exec"
type I interface { M() string }
type A struct{}
type B struct{}
func (A) M() string {
    a := "iface"
    return a
}
func (B) M() string { return "" }
func Run(i I, cond bool) {
    old := "command"
    d1 := old
    d2 := d1
    y := i.M()
    if cond {
        y = string(
            d2,
        )
    }
    exec.Command(y)
}
"#;

#[test]
fn go_multi_return_nav_witness_in_text_and_json() {
    // When i holds A, input reaches cmd and is passed as the executable name.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), GO_MULTI_RETURN).unwrap();
    for format in ["json", "text"] {
        let out = crate::prism_bin()
            .unwrap()
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(dir.path())
            .args([
                "--source",
                "app.go:7",
                "--sink",
                "app.go:13",
                "--format",
                format,
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let body = String::from_utf8(out.stdout).unwrap();
        if format == "json" {
            let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                doc["reasoning"]["reachability"], "Reached",
                "missing Go interface return witness"
            );
        }
        assert!(
            body.contains("one of 2 possible targets"),
            "missing target count in {format}: {body}"
        );
    }
}

#[test]
fn go_multi_return_frontier_marks_distinct_lines() {
    let dir = tempfile::tempdir().unwrap();
    // Line 13 has three reached items that should count as one line.
    let source = GO_MULTI_RETURN.replace("exec.Command(cmd)", "alias := cmd; exec.Command(alias)");
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    for format in ["text", "json"] {
        let out = go_return_frontier(dir.path(), "app.go:7", format);
        assert_eq!(
            out.matches("Go interface return on the recorded paths to app.go:12, app.go:13")
                .count(),
            1,
            "missing Go return frontier note in {format}: {out}"
        );
        assert_eq!(out.matches("one of 2 possible targets").count(), 1, "{out}");
        let control = go_return_frontier(dir.path(), "app.go:12", format);
        assert!(!control.contains("one of 2 possible targets"), "{control}");
        assert!(
            !control.contains("Go interface return on the recorded paths"),
            "{control}"
        );
    }

    let one_line = GO_MULTI_RETURN.replace(
        "cmd := i.M()\n    exec.Command(cmd)",
        "cmd := i.M(); exec.Command(cmd)",
    );
    std::fs::write(dir.path().join("app.go"), one_line).unwrap();
    let out = go_return_frontier(dir.path(), "app.go:7", "json");
    assert_eq!(
        out.matches("Go interface return on the recorded paths to app.go:12")
            .count(),
        1,
        "{out}"
    );
    assert!(!out.contains("and 1 more"), "{out}");
}

#[test]
fn go_multi_return_frontier_caps_location_list() {
    let dir = tempfile::tempdir().unwrap();
    let source = GO_MULTI_RETURN.replace(
        "exec.Command(cmd)",
        "a := cmd\n    b := a\n    c := b\n    d := c\n    e := d\n    exec.Command(e)",
    );
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    let json = go_return_frontier(dir.path(), "app.go:7", "json");
    assert!(
        json.contains("app.go:12, app.go:13, app.go:14, app.go:15, app.go:16 and 2 more"),
        "{json}"
    );
}

fn go_return_frontier(repo: &std::path::Path, seed: &str, format: &str) -> String {
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(repo)
        .args(["--source", seed, "--format", format])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn go_multi_return_review_witness() {
    // When i holds A, the changed value in its body reaches exec.Command in run.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), GO_MULTI_RETURN).unwrap();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.go","modify_type":"Modified","diff_lines":[7,13]}]}"#,
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(&diff)
        .args([
            "--algorithm",
            "taint",
            "--taint-source",
            "app.go:7",
            "--taint-return-flow",
            "--format",
            "review",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let body = String::from_utf8(out.stdout).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(
        doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["category"] == "taint_sink"),
        "missing Go return-flow review finding: {body}"
    );
    assert!(
        body.contains("one of 2 possible targets"),
        "missing target count in review: {body}"
    );
}

fn with_over_limit_targets(source: &str, method: &str) -> String {
    use std::fmt::Write;
    let mut source = source.to_owned();
    for i in 0..4 {
        writeln!(
            source,
            "type Extra{i} struct{{}}\nfunc (Extra{i}) {method}() string {{ return \"true\" }}"
        )
        .unwrap();
    }
    source
}

#[test]
fn go_multi_return_site_with_six_targets_is_counted() {
    // With i holding A, the body-local input would reach cmd but the whole set is omitted.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.go"),
        with_over_limit_targets(GO_MULTI_RETURN, "M"),
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source",
            "app.go:7",
            "--sink",
            "app.go:13",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["reasoning"]["reachability"], "NotReached");
    let stats = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "call-stats", "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        stats.status.success(),
        "{}",
        String::from_utf8_lossy(&stats.stderr)
    );
    let stats: serde_json::Value = serde_json::from_slice(&stats.stdout).unwrap();
    assert_eq!(
        stats["return_flow"]["return_flow_skipped_go_target_limit"],
        1
    );
    assert_eq!(stats["return_flow"]["return_flow_skipped_mixed"], 0);
}

/// Frontier mode (no --sink): the query must still run and the top-level
/// aggregate reachability stays `null` (frontier mode has no sink to aggregate
/// against) -- this is the CLI's analogue of the frontier_mode() reasoning path.
#[test]
fn taint_reaches_frontier_mode_omits_reachability() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.py"),
        "def f():\n    user = input()\n    sink(user)\n",
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args(["--source", "app.py:2", "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["reasoning"]["reachability"].is_null());
}

/// Malformed `--source` spec (missing `:line`) must be a clean CLI error, not a
/// panic.
#[test]
fn taint_reaches_rejects_malformed_source_spec() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.py"), "def f():\n    pass\n").unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args(["--source", "not-a-location", "--format", "json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("file:line")
            || String::from_utf8_lossy(&out.stdout).contains("file:line"),
        "stdout: {} stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// F3 (codex MAJOR): the CLI seed parser must normalize a `./`-prefixed
/// relative path exactly like the MCP loc-seed parser does
/// (`mcp::input::normalize_file_arg`) so `./app.py:2` resolves the same
/// function-relative variable as the bare `app.py:2` used in
/// `taint_reaches_reports_reachability_in_json` above, instead of missing the
/// `session.repo.files` lookup (keyed by normalized repo-relative paths) and
/// failing with an unsupported-file error.
#[test]
fn taint_reaches_normalizes_dot_slash_prefixed_source_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.py"),
        "def f():\n    user = input()\n    value = user\n    sink(value)\n",
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source",
            "./app.py:2",
            "--sink",
            "./app.py:4",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["reasoning"]["reachability"], "Reached");
}

/// F3: line `0` must be rejected at CLI seed-parse time (matching the MCP
/// loc-seed parser's eager `line < 1` check in `mcp::input::parse_seed`)
/// rather than being accepted at parse and only failing later, deep inside
/// `resolve_loc`, as `QueryError::LocationOutOfRange`. Asserting the message
/// does NOT mention "out of range" pins that this is now caught at the
/// earlier layer.
#[test]
fn taint_reaches_rejects_line_zero_at_parse() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.py"), "def f():\n    pass\n").unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args(["--source", "app.py:0", "--format", "json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("at least 1"),
        "expected a clear min-line message; stderr: {stderr}"
    );
    assert!(
        !stderr.contains("out of range"),
        "line 0 must be rejected at parse time, not resolve_loc; stderr: {stderr}"
    );
}

/// F3: repeated `--source`/`--sink` flags must all be parsed and passed
/// through, not just the first (or last) occurrence. `reasoning.source_count`
/// directly reflects the number of resolved source seeds.
#[test]
fn taint_reaches_parses_repeated_source_and_sink_flags() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.py"),
        "def f():\n    user = input()\n    other = input()\n    sink(user)\n    sink(other)\n",
    )
    .unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source", "app.py:2", "--source", "app.py:3", "--sink", "app.py:4", "--sink",
            "app.py:5", "--format", "json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["reasoning"]["source_count"], 2);
    assert_eq!(v["reasoning"]["per_sink"].as_array().unwrap().len(), 2);
}

#[test]
fn go_multi_return_review_keeps_existing_findings() {
    use serde_json::Value;
    let source = r#"package main

import "os/exec"

func origin(i I, raw string) {
	cmd := raw
	handler(i, cmd)
}

type I interface{ M() string }
type A struct{}
type B struct{}

func (A) M() string {
	s := "from_iface"
	return s
}
func (B) M() string { return "" }

func handler(i I, cmd string) {
	x := i.M()
	exec.Command(cmd, x)
}
"#;
    let preexisting = r#"package p
import ("os/exec"; "net/http")
type I interface { M() string }
type A struct{}
type B struct{}
func entry(i I, r *http.Request) {
    old := r.FormValue("q")
    run(i, old)
}
func (A) M() string {
    s := "new"
    return s
}
func (B) M() string { return "" }
func run(i I, old string) {
    y := i.M()
    cmd := old + y
    exec.Command("sh", "-c", cmd)
}
"#;
    let fingerprint = preexisting
        .replace(r#"import ("os/exec"; "net/http")"#, r#"import "os/exec""#)
        .replace(
            r#"func entry(i I, r *http.Request) {
    old := r.FormValue("q")
    run(i, old)
}"#,
            "\n\n\n",
        );
    let entry = r#"package p
func entry(i I) {
    old := "old"
    run(i, old)
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let diff = dir.path().join("review.json");
    let file = dir.path().join("app.go");
    let run = |source: &str, format: &str, context: &str, floor: &str| {
        std::fs::write(&file, source).unwrap();
        let out = crate::prism_bin()
            .unwrap()
            .arg("--repo")
            .arg(dir.path())
            .arg("--diff")
            .arg(&diff)
            .args([
                "--algorithm",
                "taint",
                "--taint-return-flow",
                "--format",
                format,
                "--taint-context",
                context,
                "--min-confidence",
                floor,
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let document: Value = serde_json::from_slice(&out.stdout).unwrap();
        match format {
            "sarif" => document["runs"][0]["results"].as_array().unwrap().clone(),
            _ => document["findings"].as_array().unwrap().clone(),
        }
    };
    for (source, side_file, lines, expected) in [
        (
            source,
            None,
            &[6, 15][..],
            "from line 6 reaches sink at line 22",
        ),
        (
            preexisting,
            None,
            &[11][..],
            "sink at line 18 (pre-existing",
        ),
        (
            fingerprint.as_str(),
            Some(entry),
            &[11][..],
            "from entry.go:3 reaches sink at line 18",
        ),
        (
            GO_WRAPPED_COMPETITION,
            None,
            &[7, 12][..],
            "from line 12 reaches sink at line 21",
        ),
        (GO_MULTI_RETURN, None, &[7][..], ""),
    ] {
        let mut files = vec![serde_json::json!({
            "file_path": "app.go", "modify_type": "Modified", "diff_lines": lines,
        })];
        if let Some(entry) = side_file {
            std::fs::write(dir.path().join("entry.go"), entry).unwrap();
            files.push(serde_json::json!({
                "file_path": "entry.go", "modify_type": "Modified", "diff_lines": [3],
            }));
        }
        std::fs::write(&diff, serde_json::json!({"files": files}).to_string()).unwrap();
        // Keep ordinary return flow active in both runs.
        let off = with_over_limit_targets(source, "M");
        for (format, context, floor) in [
            ("json", "off", "nameonly"),
            ("sarif", "off", "nameonly"),
            ("sarif", "imports", "nameonly"),
            ("sarif", "imports", "exact"),
        ] {
            let base = run(&off, format, context, floor);
            let more = run(source, format, context, floor);
            if floor == "nameonly" {
                if expected.is_empty() {
                    assert!(base.is_empty(), "{base:?}");
                    assert!(
                        more.iter().any(|f| f.to_string().contains("reaches sink")
                            && f.to_string().contains("one of 2 possible targets")),
                        "{more:?}"
                    );
                } else {
                    assert!(
                        base.iter().any(|f| f.to_string().contains(expected)),
                        "{base:?}"
                    );
                }
            }
            for finding in &base {
                assert!(
                    more.contains(finding),
                    "{format}/{context}/{floor}: lost {finding}, got {more:?}"
                );
            }
        }
        if side_file.is_some() {
            std::fs::remove_file(dir.path().join("entry.go")).unwrap();
        }
    }

    // Based on review-r3/sol-programs/sanitize.py. Keep its source and sink lines.
    let guarded = r#"package example

import (
    "net/http"
    "os"
    "path/filepath"
    "strings"
)

type Path interface { Get() string }
type A struct{ request *http.Request }
type B struct{}
func (A) Tag() {}
func (a A) Get() string {
    unguarded := a.request.FormValue("destination")
    return unguarded
}
func (B) Get() string { return "/srv/safe/default" }

func handle(i Path, r *http.Request) {
    raw := r.FormValue("origin")
    guarded := filepath.Clean(raw)
    if !strings.HasPrefix(guarded, "/srv/safe/") {
        return
    }
    returned := i.Get()
    _ = os.Rename(guarded, returned)
}
"#;
    let singleton = guarded.replace("Get() string }", "Get() string; Tag() }");
    let guarded_only = guarded.replace(
        "os.Rename(guarded, returned)",
        "os.Rename(guarded, \"/srv/safe/default\")\n    println(returned)",
    );
    let both_guarded = guarded.replace(
        "    _ = os.Rename",
        "    returned = filepath.Clean(returned)\n    if !strings.HasPrefix(returned, \"/srv/safe/\") { return }\n    _ = os.Rename",
    );
    let neither_guarded = guarded.replace("HasPrefix(guarded,", "HasPrefix(\"/srv/safe/default\",");
    std::fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.go","modify_type":"Modified","diff_lines":[15]}]}"#,
    )
    .unwrap();
    for format in ["json", "sarif"] {
        let review = |source: &str| run(source, format, "off", "nameonly");
        let from_return = "from line 15 reaches sink at line 27";
        assert!(
            review(&singleton)
                .iter()
                .any(|finding| finding.to_string().contains(from_return)),
            "{format}: singleton should report {from_return}"
        );
        for (case, source, expect_sink) in [
            ("sanitized-only", guarded_only.as_str(), false),
            ("both sanitized", both_guarded.as_str(), false),
            ("neither sanitized", neither_guarded.as_str(), true),
        ] {
            let base = review(&with_over_limit_targets(source, "Get"));
            let more = review(source);
            for finding in &base {
                assert!(
                    more.contains(finding),
                    "{format}/{case}: lost {finding}, got {more:?}"
                );
            }
            if expect_sink {
                assert!(
                    base.iter()
                        .any(|f| f.to_string().contains("reaches sink at line 27")),
                    "{format}/{case}: {base:?}"
                );
                assert_eq!(
                    more.iter()
                        .filter(|f| f.to_string().contains("reaches sink at line 27"))
                        .count(),
                    1,
                    "{format}/{case}: {more:?}"
                );
            } else {
                assert!(base.is_empty(), "{format}/{case}: {base:?}");
                assert!(more.is_empty(), "{format}/{case}: {more:?}");
            }
        }
    }
}

#[test]
fn go_multi_return_frontier_keeps_the_existing_wrapped_witness() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app.go");
    let items = |source: &str| {
        std::fs::write(&app, source).unwrap();
        let output = crate::prism_bin()
            .unwrap()
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(dir.path())
            .args([
                "--source",
                "app.go:7",
                "--source",
                "app.go:12",
                "--format",
                "json",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        doc["items"].as_array().unwrap().clone()
    };
    let main = items(&with_over_limit_targets(GO_WRAPPED_COMPETITION, "M"));
    let both = items(GO_WRAPPED_COMPETITION);
    assert!(main.iter().any(|item| item["location"]["start_line"] == 21));
    assert!(both.len() > main.len());
    for item in main {
        assert!(both.contains(&item), "source or score changed: {item}");
    }
}

#[test]
fn go_multi_return_multi_review_uses_the_same_note_in_both_copies() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), GO_MULTI_RETURN).unwrap();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.go","modify_type":"Modified","diff_lines":[7]}]}"#,
    )
    .unwrap();
    for format in ["json", "review"] {
        let output = crate::prism_bin()
            .unwrap()
            .arg("--repo")
            .arg(dir.path())
            .arg("--diff")
            .arg(&diff)
            .args([
                "--algorithm",
                "taint,leftflow",
                "--taint-return-flow",
                "--format",
                format,
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let sink = |findings: &serde_json::Value| {
            findings
                .as_array()
                .unwrap()
                .iter()
                .find(|finding| finding["category"] == "taint_sink")
                .and_then(|finding| finding["description"].as_str())
                .unwrap()
                .to_owned()
        };
        let result = sink(&doc["results"][0]["findings"]);
        assert!(result.contains("one of 2 possible targets"), "{result}");
        assert_eq!(sink(&doc["all_findings"]), result);
    }
}

const GO_EMBEDDED_RETURN: &str = r#"package main
import ("net/http"; "os"; "os/exec")
type Repo interface { Get(x string) string; Extra() }
type Full struct{}
func (Full) Get(x string) string {
    y := os.Getenv("Q")
    return y
}
func (Full) Extra() {}
type base struct{}
func (base) Get(x string) string { return "c" }
type Wrapped struct{ base }
func (Wrapped) Extra() {}
type S struct{ Repo }
func H(s *S, w http.ResponseWriter, r *http.Request) {
    v := load(s)
    exec.Command("sh", "-c", v).Run()
}
func load(s *S) string {
    t := s.Get("a")
    return t
}
func main() {}
"#;

fn go_embedded_return_case(source: &str, changed: &str, sink: &str, warning: bool, reached: bool) {
    let line = |fragment: &str| {
        source
            .lines()
            .position(|line| line.contains(fragment))
            .unwrap()
            + 1
    };
    let source_line = line(changed);
    let sink_line = line(sink);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.go"), source).unwrap();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        serde_json::json!({"files":[{"file_path":"main.go","modify_type":"Modified","diff_lines":[source_line]}]}).to_string(),
    )
    .unwrap();
    let review = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(diff)
        .args([
            "--algorithm",
            "taint",
            "--taint-return-flow",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    let walk = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source",
            &format!("main.go:{source_line}"),
            "--sink",
            &format!("main.go:{sink_line}"),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    let json = |out: std::process::Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let review = json(review);
    let walk = json(walk);
    let has_warning = review["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["category"] == "taint_sink" && f["severity"] == "warning");
    assert_eq!(
        (has_warning, walk["reasoning"]["reachability"].as_str()),
        (
            warning,
            Some(if reached { "Reached" } else { "NotReached" })
        ),
        "review={review}\nwalk={walk}"
    );
    if warning {
        assert!(!walk.to_string().contains("possible targets"), "{walk}");
    }
}

#[test]
fn go_embedded_return_two_targets_keep_walk_and_warning() {
    go_embedded_return_case(GO_EMBEDDED_RETURN, "os.Getenv", "exec.Command", true, true);
}

#[test]
fn go_embedded_return_three_targets_keep_walk_and_warning() {
    let source = format!("{GO_EMBEDDED_RETURN}\ntype Other struct{{ Repo }}\nfunc (Other) Get(x string) string {{ return x }}\n");
    go_embedded_return_case(&source, "os.Getenv", "exec.Command", true, true);
}

#[test]
fn go_embedded_return_preserves_diff_dependence_beside_unchanged_source() {
    let source = GO_EMBEDDED_RETURN.replace(
        "v := load(s)",
        "in := r.FormValue(\"q\")\n    v := s.Get(in)",
    );
    go_embedded_return_case(&source, "os.Getenv", "exec.Command", true, true);
}

const GO_EMBEDDED_LIMIT: &str = r#"package main
import "os"
type API interface { Run() string; Ready() }
type Wrapped struct { API }
type Good struct{}
func (Good) Ready() {}
func (Good) Run() string {
    input := "example"
    return input
}
type A struct { API }
func (A) Run() string { return "a" }
type B struct { API }
func (B) Run() string { return "b" }
type C struct { API }
func (C) Run() string { return "c" }
type D struct { API }
func (D) Run() string { return "d" }
type E struct { API }
func (E) Run() string { return "e" }
func Consume(w Wrapped) {
    path := w.Run()
    f, err := os.Open(path)
    if err == nil { f.Close() }
}
func main() { Consume(Wrapped{Good{}}) }
"#;

#[test]
fn go_embedded_return_six_targets_keep_walk_and_warning() {
    go_embedded_return_case(GO_EMBEDDED_LIMIT, "input :=", "os.Open", true, true);
}

#[test]
fn go_embedded_return_five_targets_keep_walk_and_warning() {
    let source = GO_EMBEDDED_LIMIT.replace("(E) Run", "(E) Other");
    go_embedded_return_case(&source, "input :=", "os.Open", true, true);
}

#[test]
fn go_embedded_return_empty_or_multiple_direct_targets_stay_additive() {
    let empty = GO_EMBEDDED_RETURN
        .replace("func (Full) Extra() {}", "")
        .replace("type Full struct{}", "type Full struct{ Repo }");
    let two = format!("{GO_EMBEDDED_RETURN}\ntype Direct struct{{}}\nfunc (Direct) Extra() {{}}\nfunc (Direct) Get(x string) string {{ return x }}\n");
    let param = GO_EMBEDDED_RETURN.replace("s *S", "s Repo").replace(
        "type Wrapped struct{ base }",
        "type Wrapped struct{}\nfunc (Wrapped) Get(x string) string { return x }",
    );
    for source in [empty, two, param] {
        go_embedded_return_case(&source, "os.Getenv", "exec.Command", false, false);
    }
}
