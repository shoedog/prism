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
            out.matches("Go: recorded paths to 2 frontier lines include a return from one of several possible methods").count(),
            1,
            "missing Go return frontier note in {format}: {out}"
        );
        let control = go_return_frontier(dir.path(), "app.go:12", format);
        assert!(!control.contains("frontier lines include"), "{control}");
    }

    let one_line = GO_MULTI_RETURN.replace(
        "cmd := i.M()\n    exec.Command(cmd)",
        "cmd := i.M(); exec.Command(cmd)",
    );
    std::fs::write(dir.path().join("app.go"), one_line).unwrap();
    let out = go_return_frontier(dir.path(), "app.go:7", "json");
    assert_eq!(out.matches("Go: recorded paths to 1 frontier line include a return from one of several possible methods").count(), 1, "{out}");
    assert!(!out.contains("frontier lines include"), "{out}");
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
fn go_multi_return_walk_warning_in_text_and_json() {
    let source = GO_MULTI_RETURN.replace(
        "exec.Command(cmd)",
        "exec.Command(cmd)\n    other := i.M()\n    exec.Command(other)",
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    let expected = "Go: returns from 2 calls were left out because the selected analysis does not follow these returns, first at app.go:12 (M)";
    let mut warnings = Vec::new();
    for format in ["text", "json"] {
        let out = crate::prism_bin()
            .unwrap()
            .env("PRISM_TAINT_WALK_PROOFS_REAL", "off")
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(dir.path())
            .args(["--source", "app.go:7", "--format", format])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let body = String::from_utf8(out.stdout).unwrap();
        let messages: Vec<String> = if format == "json" {
            let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
            doc["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|warning| warning["message"].as_str().unwrap().to_owned())
                .collect()
        } else {
            body.lines()
                .filter_map(|line| line.trim().strip_prefix("! SkippedPath: "))
                .map(str::to_owned)
                .collect()
        };
        warnings.push(messages);
    }
    assert_eq!(
        warnings,
        [vec![expected], vec![expected]],
        "text and JSON warnings"
    );
}

#[test]
fn go_multi_return_frontier_ignores_bare_condition_and_return_calls() {
    let source = r#"package m

type W interface{ Write(b string) int }
type A struct{}
type B struct{}

func (A) Write(b string) int {
    n := len(b)
    return n
}
func (B) Write(b string) int { return 0 }
func use(w W, s string) int {
    w.Write(s)
    if w.Write(s) > 0 {
        return w.Write(s)
    }
    k := w.Write(s)
    return k
}
"#;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.go"), source).unwrap();
    for format in ["text", "json"] {
        let out = go_return_frontier(dir.path(), "m.go:8", format);
        assert!(out.contains("recorded paths to"), "{out}");
        assert!(!out.contains("left out"), "{out}");
    }
}

#[test]
fn go_multi_return_skips_warnings_for_values_that_do_not_return() {
    let source = over_limit_go_source().replace(
        "return input",
        "unused := input\n    _ = unused\n    return \"safe\"",
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    let out = go_return_frontier(dir.path(), "app.go:7", "text");
    assert!(
        !out.contains("! "),
        "unrelated body value got an omission: {out}"
    );
}

#[test]
fn go_multi_return_counts_calls_once_with_first_example() {
    let source = over_limit_go_source().replace(
        "exec.Command(cmd)",
        "exec.Command(cmd)\n    other := i.M()\n    exec.Command(other)",
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    let out = go_return_frontier(dir.path(), "app.go:7", "text");
    assert_eq!(
        out.matches("! ").count(),
        1,
        "expected one Go omission: {out}"
    );
    assert!(out.contains("Go: 2 calls take a result from one of more than 5 possible methods and were not followed, first at app.go:12 (M, 6 methods)"), "{out}");
}

#[test]
fn go_multi_return_partial_names_the_method_and_reason() {
    let source = GO_MULTI_RETURN
        .replace("M() string", "M() (string, error)")
        .replace("return input", "return input, nil")
        .replace("return \"true\"", "return other()")
        .replace("cmd :=", "cmd, _ :=")
        + "func other() (string, error) { return \"true\", nil }\n";
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), source).unwrap();
    let out = go_return_frontier(dir.path(), "app.go:7", "text");
    assert!(
        out.contains("first at app.go:12 (B.M: result of another call)"),
        "missing the method and skipped return form: {out}"
    );
    let caller_only = go_return_frontier(dir.path(), "app.go:12", "text");
    assert!(
        !caller_only.contains("! "),
        "visiting the assignment alone reported an omission: {caller_only}"
    );
}

#[test]
fn go_multi_return_nav_does_not_repeat_a_crossing_limit_as_a_boundary() {
    let source = r#"package p
type I interface { M() string }
type A struct{}
type B struct{}
func origin() string {
    seed := "one"
    return seed
}
func relay() string {
    value := origin()
    return value
}
func (A) M() string {
    value := relay()
    return value
}
func (B) M() string { return "safe" }
func run(i I) {
    result := i.M()
    _ = result
}
"#;
    let dir = tempfile::tempdir().unwrap();
    for receiver in ["I", "A"] {
        std::fs::write(
            dir.path().join("app.go"),
            source.replace("run(i I)", &format!("run(i {receiver})")),
        )
        .unwrap();
        let out = go_return_frontier(dir.path(), "app.go:6", "text");
        let omission = "Go: returns from 1 call were left out because Prism reached its limit on steps between functions, first at app.go:19 (M)";
        let boundary = "taint reached a cross-function boundary at result";
        assert_eq!(
            out.matches(omission).count(),
            usize::from(receiver == "I"),
            "{out}"
        );
        assert_eq!(
            out.matches(boundary).count(),
            usize::from(receiver == "A"),
            "{out}"
        );
    }
}

#[test]
fn go_multi_return_nav_witness_names_empty_and_wrong_arity_alternatives() {
    let original = "return \"true\"";
    for (body, expected) in [
        (original, None),
        ("panic(\"stopped\")", Some("no return statement found")),
        (
            "return \"true\", nil",
            Some("number of returned values could not be matched to the assignment"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = GO_MULTI_RETURN.replace(original, body);
        std::fs::write(dir.path().join("app.go"), source).unwrap();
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
        let evidence: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(evidence["reasoning"]["reachability"], "Reached", "{body}");
        let warnings = evidence["warnings"].as_array().unwrap();
        assert!(
            warnings.iter().any(|warning| warning["message"]
                .as_str()
                .unwrap()
                .contains("Go interface return via `A.M`")),
            "{body}"
        );
        let omissions: Vec<_> = warnings
            .iter()
            .filter(|warning| warning["kind"] == "SkippedPath")
            .map(|warning| warning["message"].as_str().unwrap())
            .collect();
        let expected: Vec<_> = expected.into_iter().map(|reason| format!(
            "Go: at 1 call some of the possible methods return their value in a form that prism does not follow, first at app.go:12 (B.M: {reason})"
        )).collect();
        assert_eq!(omissions, expected, "{body}");
    }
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
fn go_multi_return_nav_warns_when_reached_site_has_six_targets() {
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
    assert!(
        doc["warnings"].as_array().unwrap().iter().any(|warning| {
            warning["message"].as_str().is_some_and(|message| {
                message.contains("more than 5 possible methods") && message.contains("M, 6 methods")
            })
        }),
        "missing over-cap warning: {doc}"
    );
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
