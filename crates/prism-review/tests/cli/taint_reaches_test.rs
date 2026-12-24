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
        let control = go_return_frontier(dir.path(), "app.go:12", format);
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

fn over_limit_go_source() -> String {
    use std::fmt::Write;
    let mut source = GO_MULTI_RETURN.to_owned();
    for i in 0..4 {
        writeln!(
            source,
            "type Extra{i} struct{{}}\nfunc (Extra{i}) M() string {{ return \"true\" }}"
        )
        .unwrap();
    }
    source
}

#[test]
fn go_multi_return_site_with_six_targets_is_counted() {
    // With i holding A, the body-local input would reach cmd but the whole set is omitted.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), over_limit_go_source()).unwrap();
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
