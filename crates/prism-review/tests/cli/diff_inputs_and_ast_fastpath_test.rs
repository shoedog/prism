//! Integration tests for Q3 (`--diff -`, `--git [REV]`, `--staged`, upfront
//! single-algorithm flag validation) and F3 (AST-only fast path skipping CPG
//! construction and cache I/O, plus fail-closed split-API guards).

use super::schema_support::{check_against_schema, contract_schema};
use assert_cmd::Command;
use predicates::prelude::*;
use prism::slice::{SliceConfig, SlicingAlgorithm};
use prism_review::api::{
    build_context, load_review_inputs, review, run_algorithm, run_algorithm_authorized, run_review,
    run_review_authorized, AlgorithmParams, ReviewAuthority, ReviewOptions,
};
use prism_review::output::try_to_callers_output;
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
        .args(["-c", "commit.gpgsign=false"])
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
    run_git(repo, &["config", "commit.gpgsign", "false"]);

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
fn stdin_diff_dash_matches_file_diff_and_rejects_empty_stdin_on_review_and_targets() {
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

    // Empty stdin (`--diff - < /dev/null`) must fail closed on both `prism` and `prism targets`.
    prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "-",
            "--algorithm",
            "absence",
        ])
        .write_stdin("")
        .assert()
        .failure()
        .stderr(predicate::str::contains("Diff input from stdin is empty"));

    prism_cmd()
        .args([
            "targets",
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "-",
            "--algorithm",
            "absence",
        ])
        .write_stdin("   \n  ")
        .assert()
        .failure()
        .stderr(predicate::str::contains("Diff input from stdin is empty"));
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
    let scratch = TempDir::new().unwrap();

    // Commit 1b: add a second tracked file `other.py` so unstaged edits in `other.py` can sit
    // alongside cleanly staged edits in `app.py`.
    fs::write(repo.join("other.py"), "def ok():\n    return 1\n").unwrap();
    run_git(repo, &["add", "other.py"]);
    run_git(repo, &["commit", "-m", "add other.py"]);

    // Commit 2: add an unreleased open() on line 5 of `app.py` so `git diff HEAD~1` has a finding.
    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    return f\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);
    run_git(repo, &["commit", "-m", "add leak"]);

    // Verify `--git HEAD~1` and `--git HEAD~1..HEAD` match explicit `git diff HEAD~1` file byte-for-byte.
    let patch_out = StdCommand::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "HEAD~1", "--"])
        .output()
        .unwrap();
    let patch_path = scratch.path().join("head1.patch");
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

    for rev_spec in ["HEAD~1", "HEAD~1..HEAD"] {
        let from_git_rev = prism_cmd()
            .args([
                "--repo",
                repo.to_str().unwrap(),
                "--git",
                rev_spec,
                "--algorithm",
                "absence",
                "--format",
                "json",
            ])
            .output()
            .unwrap();
        assert!(
            from_git_rev.status.success(),
            "stderr for {rev_spec}: {}",
            String::from_utf8_lossy(&from_git_rev.stderr)
        );
        assert_eq!(from_git_rev.stdout, from_file.stdout);
    }

    // Historical range `HEAD~2..HEAD~1` where working tree (at HEAD) differs from `HEAD~1` on
    // `app.py` must fail closed instead of analyzing HEAD's lines with HEAD~1's line numbers.
    //Wait: HEAD~2..HEAD~1 touched `other.py` (unchanged at HEAD), so let's make Commit 3 modify
    // `app.py` and test `HEAD~2..HEAD~1` (which touched `app.py`)!
    fs::write(
        repo.join("app.py"),
        "# shifted header\ndef compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    f.close()\n    return None\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);
    run_git(repo, &["commit", "-m", "close leak in commit 3"]);

    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "HEAD~2..HEAD~1",
            "--algorithm",
            "absence",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "differ from target revision \"HEAD~1\"",
        ));

    // Stage a new function `staged_leak` in `app.py`, while making an unstaged edit in `other.py`.
    fs::write(
        repo.join("app.py"),
        "# shifted header\ndef compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    f.close()\n    return None\n\ndef staged_leak():\n    s = open('staged.txt')\n    return s\n",
    )
    .unwrap();
    run_git(repo, &["add", "app.py"]);

    fs::write(
        repo.join("other.py"),
        "def ok():\n    return 1\n\ndef unstaged_leak():\n    u = open('unstaged.txt')\n    return u\n",
    )
    .unwrap();

    // `--staged` sees `staged_leak` in `app.py` and NOT `unstaged_leak` in `other.py`.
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
    assert!(
        staged_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&staged_out.stderr)
    );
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

    // `prism targets` with `--git` validates against targets.schema.json.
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
        target_symbols.contains(&"staged_leak") && target_symbols.contains(&"unstaged_leak"),
        "unexpected target symbols: {target_symbols:?}"
    );

    // Now edit `staged_leak` IN PLACE in `app.py` (fixing the leak only in the working tree while
    // the leaky version remains staged in the index). `--staged` MUST fail closed rather than
    // silently analyzing the working-tree fix and reporting zero findings!
    fs::write(
        repo.join("app.py"),
        "# shifted header\ndef compute(x):\n    y = x + 1\n    return y\n\ndef leak():\n    f = open('data.txt')\n    f.close()\n    return None\n\ndef staged_leak():\n    s = open('staged.txt')\n    s.close()\n    return None\n",
    )
    .unwrap();

    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--staged",
            "--algorithm",
            "absence",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "staged file(s) (app.py) also have unstaged working-tree edits",
        ));
}

#[test]
fn git_flag_handles_subdir_repo_quoted_paths_textconv_and_ambiguous_or_filename_revs() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // 1. Filename passed to `--git app.py` must be rejected by git (via `--` separator), never
    //    silently accepted as a pathspec filter.
    prism_cmd()
        .args(["--repo", repo.to_str().unwrap(), "--git", "app.py"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("git diff failed"));

    // 2. A branch named `test` alongside a directory named `test/` must resolve cleanly as a
    //    revision thanks to the trailing `--`.
    run_git(repo, &["branch", "test"]);
    fs::create_dir_all(repo.join("test")).unwrap();
    fs::write(
        repo.join("test/mod.py"),
        "def sub_leak():\n    h = open('sub.txt')\n    return h\n",
    )
    .unwrap();
    run_git(repo, &["add", "test/mod.py"]);

    let branch_vs_dir = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "test",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        branch_vs_dir.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&branch_vs_dir.stderr)
    );
    let b_json: Value = serde_json::from_slice(&branch_vs_dir.stdout).unwrap();
    assert!(!b_json["findings"].as_array().unwrap().is_empty());

    // 3. Subdirectory `--repo <repo>/test --git test` must use `--relative` paths (`mod.py`)
    //    rather than doubling `test/test/mod.py`, while ignoring changes outside `test/`.
    fs::write(
        repo.join("app.py"),
        "def compute(x):\n    f = open('root.txt')\n    return f\n",
    )
    .unwrap();
    let subdir = repo.join("test");
    let sub_out = prism_cmd()
        .args([
            "--repo",
            subdir.to_str().unwrap(),
            "--git",
            "test",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        sub_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&sub_out.stderr)
    );
    let sub_json: Value = serde_json::from_slice(&sub_out.stdout).unwrap();
    let sub_files: Vec<&str> = sub_json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["file"].as_str())
        .collect();
    assert!(
        !sub_files.is_empty() && sub_files.iter().all(|&f| f == "mod.py"),
        "expected only relative mod.py findings in subdir review, got {sub_files:?}"
    );

    // 4. Non-ASCII filename (`café.py`) with `--git --files café.py` + benign line-shifting
    //    `textconv` driver configured in `.gitattributes` (neutralized by `--no-textconv` and
    //    `-c core.quotePath=false`).
    run_git(repo, &["checkout", "--", "app.py"]);
    run_git(repo, &["commit", "-m", "commit test/mod.py"]);

    fs::write(repo.join(".gitattributes"), "*.py diff=shift\n").unwrap();
    run_git(
        repo,
        &[
            "config",
            "diff.shift.textconv",
            "sh -c 'printf \"#1\\n#2\\n#3\\n\"; cat \"$1\"' --",
        ],
    );
    fs::write(repo.join("café.py"), "def ok():\n    return 1\n").unwrap();
    run_git(repo, &["add", ".gitattributes", "café.py"]);
    run_git(repo, &["commit", "-m", "add café.py and textconv"]);

    fs::write(
        repo.join("café.py"),
        "def ok():\n    f = open('cafe.txt')\n    return f\n",
    )
    .unwrap();

    for subcmd in [false, true] {
        let mut cmd = prism_cmd();
        if subcmd {
            cmd.arg("targets");
        }
        cmd.args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "--files",
            "café.py",
            "--algorithm",
            "absence",
        ]);
        if !subcmd {
            cmd.args(["--format", "json"]);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "subcmd={subcmd} stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        if subcmd {
            assert_eq!(doc["targets"][0]["site"]["file"], "café.py");
            assert_eq!(doc["targets"][0]["site"]["line"], 2);
        } else {
            assert_eq!(doc["findings"][0]["file"], "café.py");
            assert_eq!(doc["findings"][0]["line"], 2);
        }
    }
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
        &[
            "--algorithm",
            "chop",
            "--chop-source",
            ":7",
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
fn ast_only_algorithms_skip_cpg_build_and_split_api_guards_fail_closed() {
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

    // 5. Library API: `ReviewOptions::skip_cpg = true` works for AST-only and rejects CPG
    //    algorithms across `review()`, `run_algorithm`, `run_algorithm_authorized`, `run_review`,
    //    `run_review_authorized`, and `try_to_callers_output` (even when `inputs` had `skip_cpg = false`
    //    and only `build_context` had `skip_cpg = true`).
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("a.py"),
        "def callee():\n    f = open('x')\n    return f\n\ndef caller():\n    return callee()\n",
    )
    .unwrap();
    let diff_json = r#"{"files":[{"file_path":"a.py","modify_type":"Modified","diff_lines":[2]}]}"#;
    let mut skip_opts = ReviewOptions::new(tmp.path());
    skip_opts.skip_cpg = true;

    let ok_outcome = review(
        &skip_opts,
        diff_json,
        &[SlicingAlgorithm::AbsenceSlice],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    )
    .unwrap();
    assert!(!ok_outcome.run.findings.is_empty());

    let err_outcome = review(
        &skip_opts,
        diff_json,
        &[SlicingAlgorithm::LeftFlow],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    );
    assert!(err_outcome
        .err()
        .unwrap()
        .to_string()
        .contains("skip_cpg cannot be used with CPG-dependent algorithm"));

    // Split API: full `inputs` (`skip_cpg = false`), skipped `build_context` (`skip_cpg = true`),
    // plus populated control (`full_built`) proving a real caller exists when CPG is built.
    let full_opts = ReviewOptions::new(tmp.path());
    let full_inputs = load_review_inputs(&full_opts, diff_json).unwrap();
    let full_built = build_context(&full_inputs, &full_opts).unwrap();
    let populated_callers = try_to_callers_output(&full_built.ctx, &full_inputs.diff, 2).unwrap();
    assert_eq!(populated_callers.callers[0].callers.len(), 1);

    let skipped_built = build_context(&full_inputs, &skip_opts).unwrap();
    assert!(skipped_built.ctx.is_cpg_skipped());
    assert!(try_to_callers_output(&skipped_built.ctx, &full_inputs.diff, 2).is_err());

    // `run_algorithm` & `run_algorithm_authorized` fail closed on CPG-dependent algorithm AND
    // when fallback `SliceConfig::default()` (`LeftFlow`) would dispatch a CPG algorithm.
    assert!(run_algorithm(
        SlicingAlgorithm::LeftFlow,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm_authorized(
        SlicingAlgorithm::Taint,
        &skipped_built.ctx,
        ReviewAuthority::capture(&full_inputs),
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm(
        SlicingAlgorithm::AbsenceSlice,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default(), // default config.algorithm == LeftFlow (CPG-dependent fallback)
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm(
        SlicingAlgorithm::AbsenceSlice,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::AbsenceSlice),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_ok());

    // `run_review` & `run_review_authorized` record errors for CPG-dependent algorithms while
    // letting AST-only siblings run cleanly.
    let mixed_run = run_review(
        &skipped_built.ctx,
        &full_inputs,
        &[SlicingAlgorithm::AbsenceSlice, SlicingAlgorithm::EchoSlice],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    );
    assert_eq!(mixed_run.errors.len(), 1);
    assert_eq!(mixed_run.errors[0].algorithm, "EchoSlice");
    assert!(!mixed_run.findings.is_empty());

    let mixed_auth = run_review_authorized(
        &skipped_built.ctx,
        ReviewAuthority::capture(&full_inputs),
        &[SlicingAlgorithm::AbsenceSlice, SlicingAlgorithm::Taint],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    );
    assert_eq!(mixed_auth.errors.len(), 1);
    assert_eq!(mixed_auth.errors[0].algorithm, "Taint");
    assert!(!mixed_auth.findings.is_empty());
}
