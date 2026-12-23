//! Integration tests for Q3 (`--diff -`, `--git [REV]`, `--staged`, upfront
//! single-algorithm flag validation) and F3 (AST-only fast path skipping CPG
//! construction and cache I/O).

use super::schema_support::{check_against_schema, contract_schema};
use assert_cmd::Command;
use predicates::prelude::*;
use prism::slice::{SliceConfig, SlicingAlgorithm};
use prism_review::api::{review, AlgorithmParams, ReviewOptions};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use tempfile::TempDir;

fn prism_cmd() -> Command {
    crate::prism_bin().unwrap()
}

fn dir_is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).unwrap().next().is_none()
}

fn run_git(repo: &Path, args: &[&str]) {
    let out = StdCommand::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git must execute");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_git_repo() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    run_git(repo, &["init"]);
    run_git(repo, &["config", "user.email", "test@example.com"]);
    run_git(repo, &["config", "user.name", "Prism Test"]);

    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    y = x + 1\n    return y\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);
    run_git(repo, &["commit", "-m", "initial"]);
    tmp
}

#[test]
fn stdin_diff_dash_matches_file_diff_on_review_and_targets() {
    let diff_bytes = fs::read(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .join("tests/fixtures/targets/diff.json"),
    )
    .unwrap();

    // Top-level `prism --diff -`
    let expected_review = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(expected_review.status.success());

    let actual_review = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "-",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .write_stdin(diff_bytes.clone())
        .output()
        .unwrap();
    assert!(
        actual_review.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&actual_review.stderr)
    );
    assert_eq!(actual_review.stdout, expected_review.stdout);

    // `prism targets --diff -`
    let expected_targets = prism_cmd()
        .args([
            "targets",
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence",
        ])
        .output()
        .unwrap();
    assert!(expected_targets.status.success());

    let actual_targets = prism_cmd()
        .args([
            "targets",
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "-",
            "--algorithm",
            "absence",
        ])
        .write_stdin(diff_bytes)
        .output()
        .unwrap();
    assert!(
        actual_targets.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&actual_targets.stderr)
    );
    assert_eq!(actual_targets.stdout, expected_targets.stdout);
}

#[test]
fn dot_slash_dash_reads_literal_file_named_dash_not_stdin() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("a.py"), "def f(x):\n    return x + 1\n").unwrap();
    let literal_dash = dir.path().join("-");
    fs::write(
        &literal_dash,
        r#"{"files":[{"file_path":"a.py","modify_type":"Modified","diff_lines":[2]}]}"#,
    )
    .unwrap();

    let out = prism_cmd()
        .current_dir(dir.path())
        .args([
            "--repo",
            ".",
            "--diff",
            "./-",
            "--algorithm",
            "thin",
            "--format",
            "json",
        ])
        .write_stdin("THIS IS NOT VALID DIFF OR JSON")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["slices"].as_array().unwrap().len(), 1);
}

#[test]
fn git_and_staged_flags_slice_working_tree_index_and_revision_on_review_and_targets() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // Commit 2: add an unreleased open() on line 5 so `git diff HEAD~1` has a real finding.
    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    return f\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);
    run_git(repo, &["commit", "-m", "add leak"]);

    // Verify `--git HEAD~1` matches explicit `git diff HEAD~1` file byte-for-byte.
    let patch_out = StdCommand::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "HEAD~1"])
        .output()
        .unwrap();
    let patch_path = repo.join("head1.patch");
    fs::write(&patch_path, &patch_out.stdout).unwrap();

    let from_file = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            patch_path.to_str().unwrap(),
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(from_file.status.success());

    let from_git_rev = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "HEAD~1",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        from_git_rev.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&from_git_rev.stderr)
    );
    assert_eq!(from_git_rev.stdout, from_file.stdout);
    fs::remove_file(&patch_path).unwrap();

    // Stage a new function `staged_leak`, then add an unstaged function `unstaged_leak`.
    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    return f\n\ndef staged_leak():\n    s = open('staged.txt')\n    return s\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);

    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    return f\n\ndef staged_leak():\n    s = open('staged.txt')\n    return s\n\ndef unstaged_leak():\n    u = open('unstaged.txt')\n    return u\n",
    )
    .unwrap();

    // `--staged` sees `staged_leak` (line 10) and NOT `unstaged_leak` (line 14).
    let staged_out = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--staged",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(staged_out.status.success());
    let staged_json: Value = serde_json::from_slice(&staged_out.stdout).unwrap();
    let staged_fns: Vec<&str> = staged_json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["function_name"].as_str())
        .collect();
    assert!(
        staged_fns.contains(&"staged_leak") && !staged_fns.contains(&"unstaged_leak"),
        "expected only staged_leak in --staged findings, got {staged_fns:?}"
    );

    // `--git` (default HEAD) sees BOTH `staged_leak` and `unstaged_leak`.
    let git_head_out = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(git_head_out.status.success());
    let head_json: Value = serde_json::from_slice(&git_head_out.stdout).unwrap();
    let head_fns: Vec<&str> = head_json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["function_name"].as_str())
        .collect();
    assert!(
        head_fns.contains(&"staged_leak") && head_fns.contains(&"unstaged_leak"),
        "expected both staged_leak and unstaged_leak in --git findings, got {head_fns:?}"
    );

    // `--staged --git HEAD~1` sees `leak` AND `staged_leak`, but NOT `unstaged_leak`.
    let staged_head1_out = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--staged",
            "--git",
            "HEAD~1",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(staged_head1_out.status.success());
    let staged_h1_json: Value = serde_json::from_slice(&staged_head1_out.stdout).unwrap();
    let staged_h1_fns: Vec<&str> = staged_h1_json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["function_name"].as_str())
        .collect();
    assert!(
        staged_h1_fns.contains(&"leak")
            && staged_h1_fns.contains(&"staged_leak")
            && !staged_h1_fns.contains(&"unstaged_leak"),
        "unexpected --staged --git HEAD~1 findings: {staged_h1_fns:?}"
    );

    // `prism targets` with `--git` and `--staged` validates against targets.schema.json.
    let targets_git = prism_cmd()
        .args([
            "targets",
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "--algorithm",
            "absence",
        ])
        .output()
        .unwrap();
    assert!(
        targets_git.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&targets_git.stderr)
    );
    let targets_doc: Value = serde_json::from_slice(&targets_git.stdout).unwrap();
    check_against_schema(&targets_doc, &contract_schema("targets.schema.json"));
    let target_symbols: Vec<&str> = targets_doc["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["site"]["symbol"].as_str())
        .collect();
    assert!(
        target_symbols.contains(&"staged_leak")
            && target_symbols.contains(&"unstaged_leak")
            && !target_symbols.contains(&"leak"),
        "unexpected target symbols: {target_symbols:?}"
    );
}

#[test]
fn git_flag_surfaces_errors_for_non_git_dir_and_bad_revisions() {
    let non_git = TempDir::new().unwrap();
    fs::write(non_git.path().join("a.py"), "x = 1\n").unwrap();

    prism_cmd()
        .args(["--repo", non_git.path().to_str().unwrap(), "--git"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("git diff failed"));

    // Option-injection revision `--git=-o` must be rejected cleanly.
    let git_repo = init_git_repo();
    prism_cmd()
        .args([
            "--repo",
            git_repo.path().to_str().unwrap(),
            "--git=--output=/tmp/should-not-write",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid --git revision"));
}

#[test]
fn upfront_single_algorithm_validation_fails_before_building_cpg_cache() {
    let cache = TempDir::new().unwrap();
    let cases: &[&[&str]] = &[
        &["--algorithm", "chop"],
        &[
            "--algorithm",
            "chop",
            "--chop-source",
            "malformed_location",
            "--chop-sink",
            "calc.py:7",
        ],
        &["--algorithm", "conditioned"],
        &["--algorithm", "delta"],
    ];

    for extra in cases {
        let mut cmd = prism_cmd();
        cmd.args([
            "--repo",
            "tests/fixtures/python",
            "--diff",
            "tests/fixtures/python/calc.diff",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .args(*extra);
        let out = cmd.output().unwrap();
        assert!(
            !out.status.success(),
            "expected upfront failure for {extra:?}"
        );
        assert!(
            dir_is_empty(cache.path()),
            "CPG cache must not be built before validating required flags for {extra:?}"
        );
    }

    // Multi-algorithm runs preserve per-algorithm error recording while running siblings.
    let multi = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence,delta",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(multi.status.success());
    let doc: Value = serde_json::from_slice(&multi.stdout).unwrap();
    assert_eq!(doc["errors"].as_array().unwrap().len(), 1);
    assert_eq!(doc["errors"][0]["algorithm"], "DeltaSlice");
    assert!(!doc["all_findings"].as_array().unwrap().is_empty());
}

#[test]
fn ast_only_algorithms_skip_cpg_build_and_cache_on_review_targets_and_api() {
    let cache = TempDir::new().unwrap();

    // 1. Single AST-only algorithm (`thin`) skips CPG build and leaves cache_dir empty.
    let thin_out = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/nav_compat",
            "--diff",
            "tests/fixtures/nav_compat/d.json",
            "--algorithm",
            "thin",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(thin_out.status.success());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only `thin` run must not build or persist a CPG cache"
    );

    // 2. Multi-algorithm AST-only suite (`absence,contract,symmetry`) skips CPG build.
    let multi_ast = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence,contract,symmetry",
            "--format",
            "json",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(multi_ast.status.success());
    let multi_doc: Value = serde_json::from_slice(&multi_ast.stdout).unwrap();
    assert!(!multi_doc["all_findings"].as_array().unwrap().is_empty());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only multi-algorithm run must not build or persist a CPG cache"
    );

    // 3. `prism targets` with AST-only algorithms (`absence,contract,symmetry`) skips CPG build.
    let targets_ast = prism_cmd()
        .args([
            "targets",
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence,contract,symmetry",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(targets_ast.status.success());
    let targets_doc: Value = serde_json::from_slice(&targets_ast.stdout).unwrap();
    check_against_schema(&targets_doc, &contract_schema("targets.schema.json"));
    assert!(!targets_doc["targets"].as_array().unwrap().is_empty());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only `prism targets` run must not build or persist a CPG cache"
    );

    // 4. Control: `--format callers` DOES require the CPG even if `--algorithm thin` is set.
    let callers_out = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/nav_compat",
            "--diff",
            "tests/fixtures/nav_compat/d.json",
            "--algorithm",
            "thin",
            "--format",
            "callers",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(callers_out.status.success());
    assert!(
        !dir_is_empty(cache.path()),
        "`--format callers` must still build the CPG and populate --cache-dir"
    );

    // 5. Library API: `ReviewOptions::skip_cpg = true` works for AST-only and rejects CPG algorithms.
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("a.py"),
        "def read():\n    f = open('x')\n    return f\n",
    )
    .unwrap();
    let diff_json = r#"{"files":[{"file_path":"a.py","modify_type":"Modified","diff_lines":[2]}]}"#;
    let mut opts = ReviewOptions::new(tmp.path());
    opts.skip_cpg = true;

    let ok_outcome = review(
        &opts,
        diff_json,
        &[SlicingAlgorithm::AbsenceSlice],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    )
    .unwrap();
    assert!(!ok_outcome.run.findings.is_empty());

    let err_outcome = review(
        &opts,
        diff_json,
        &[SlicingAlgorithm::LeftFlow],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    );
    assert!(err_outcome.is_err());
    assert!(err_outcome
        .err()
        .unwrap()
        .to_string()
        .contains("skip_cpg cannot be used with CPG-dependent algorithm"));
}
