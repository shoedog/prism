//! Round-3 regression tests for PR #1159 (`gpt-6.2-sol` findings):
//! 1. Worktree raw-byte comparison against `--full-index` Git blob OIDs (`GIT_WORK_TREE` mismatch)
//! 2. Unrelated-history `A...B` preserving Git's `no merge base` failure instead of `^@` fallback
//! 3. `git diff --no-prefix` rename/copy from `a/service.py` to `b/service.py` with decoy root `service.py`
//! 4. Bare `@@@ -` combined hunk appended after a completed ordinary `@@ ` hunk

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use tempfile::TempDir;

fn prism_cmd() -> Command {
    crate::prism_bin().unwrap()
}

fn run_git(repo: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn init_git_repo() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    run_git(repo, &["init"]);
    run_git(repo, &["config", "user.email", "test@example.com"]);
    run_git(repo, &["config", "user.name", "Prism Test"]);
    run_git(repo, &["config", "commit.gpgsign", "false"]);

    fs::write(repo.join("service.py"), "def clean():\n    return 1\n").unwrap();
    run_git(repo, &["add", "service.py"]);
    run_git(repo, &["commit", "-m", "initial"]);
    tmp
}

#[test]
fn worktree_diff_rejects_mismatched_disk_bytes_when_git_and_loader_diverge() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // Alternate directory passed via `GIT_WORK_TREE` so `git diff` computes hunk coordinates and
    // blob OIDs from `alt_wt/service.py` while Prism's source loader reads `repo/service.py`.
    let alt_wt = TempDir::new().unwrap();
    fs::write(
        alt_wt.path().join("service.py"),
        "def clean():\n    f = open('alt.txt')\n    return f\n",
    )
    .unwrap();

    for subcmd in [false, true] {
        let mut cmd = prism_cmd();
        if subcmd {
            cmd.arg("targets");
        }
        cmd.env("GIT_WORK_TREE", alt_wt.path()).args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "--algorithm",
            "absence",
        ]);
        cmd.assert().failure().stderr(predicate::str::contains(
            "do not match Git's diff target OID",
        ));
    }
}

#[test]
fn symmetric_three_dot_across_unrelated_histories_fails_with_no_merge_base() {
    let tmp = init_git_repo();
    let repo = tmp.path();
    let base_sha = run_git(repo, &["rev-parse", "HEAD"]);

    // Create an unrelated root commit on an orphan branch modifying `service.py`.
    run_git(repo, &["checkout", "--orphan", "unrelated"]);
    fs::write(
        repo.join("service.py"),
        "def orphan_leak():\n    f = open('orphan.txt')\n    return f\n",
    )
    .unwrap();
    run_git(repo, &["add", "service.py"]);
    run_git(repo, &["commit", "-m", "orphan root ^@"]);
    let orphan_sha = run_git(repo, &["rev-parse", "HEAD"]);

    // Two-dot `base..orphan` on the matching `orphan` checkout succeeds as a valid control.
    let two_dot = format!("{base_sha}..{orphan_sha}");
    let control = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            &two_dot,
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        control.status.success(),
        "two-dot control failed: {}",
        String::from_utf8_lossy(&control.stderr)
    );
    let control_doc: Value = serde_json::from_slice(&control.stdout).unwrap();
    assert!(!control_doc["findings"].as_array().unwrap().is_empty());

    // Three-dot `base...orphan` (and search expressions ending in literal `^@`) have NO merge base
    // and must fail with Git's error rather than misclassifying `(2, 0)` as a `^@` parent range.
    for three_dot in [
        format!("{base_sha}...{orphan_sha}"),
        format!("{base_sha}...:/orphan root \\^@"),
    ] {
        prism_cmd()
            .args([
                "--repo",
                repo.to_str().unwrap(),
                "--git",
                &three_dot,
                "--algorithm",
                "absence",
            ])
            .assert()
            .failure()
            .stderr(predicate::str::contains("no merge base"));
    }
}

#[test]
fn no_prefix_rename_from_a_to_b_binds_to_real_b_directory_and_rejects_appended_combined_hunk() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // Root `service.py` stays clean as a decoy; move `a/service.py` -> `b/service.py` with a leak.
    fs::create_dir_all(repo.join("a")).unwrap();
    fs::write(
        repo.join("a/service.py"),
        "a = 1\nb = 2\nc = 3\nd = 4\ndef moved(x):\n    y = x + 1\n    return y\n",
    )
    .unwrap();
    run_git(repo, &["add", "a/service.py"]);
    run_git(repo, &["commit", "-m", "add a/service.py"]);

    fs::create_dir_all(repo.join("b")).unwrap();
    fs::remove_file(repo.join("a/service.py")).unwrap();
    fs::write(
        repo.join("b/service.py"),
        "a = 1\nb = 2\nc = 3\nd = 4\ndef moved(x):\n    f = open('moved.txt')\n    return f\n",
    )
    .unwrap();
    run_git(repo, &["add", "-A"]);

    let no_prefix_patch = run_git(repo, &["diff", "--cached", "-M20%", "--no-prefix"]);
    assert!(
        no_prefix_patch.contains("rename to b/service.py")
            && no_prefix_patch.contains("--- a/service.py")
            && no_prefix_patch.contains("+++ b/service.py"),
        "unexpected --no-prefix rename patch:\n{no_prefix_patch}"
    );

    let out = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            "-",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .write_stdin(format!("{no_prefix_patch}\n"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = doc["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    assert!(
        findings.iter().all(|f| f["file"] == "b/service.py"),
        "expected findings on b/service.py, not decoy root service.py: {findings:?}"
    );

    // Appending a bare `@@@ -` combined hunk after a completed ordinary hunk must fail closed.
    let hybrid_combined = format!("{no_prefix_patch}\n@@@ -1,1 -1,1 +1,1 @@@\n++x = 1\n");
    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            "-",
            "--algorithm",
            "absence",
        ])
        .write_stdin(hybrid_combined)
        .assert()
        .failure()
        .stderr(predicate::str::contains("Combined merge diffs"));

    // Standard `git diff --no-index -- old.py service.py` emits `--- a/old.py` and `+++ b/service.py`
    // without `rename to` and must still strip the synthetic `b/` prefix (even with `b/service.py` on disk).
    fs::write(repo.join("old_clean.py"), "def old():\n    return 0\n").unwrap();
    fs::write(
        repo.join("service.py"),
        "def target_leak():\n    f = open('noindex.txt')\n    return f\n",
    )
    .unwrap();
    let no_index_out = StdCommand::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "--no-index", "--", "old_clean.py", "service.py"])
        .output()
        .unwrap();
    assert_eq!(no_index_out.status.code(), Some(1));
    let no_index_patch = String::from_utf8(no_index_out.stdout).unwrap();
    assert!(
        no_index_patch.contains("--- a/old_clean.py")
            && no_index_patch.contains("+++ b/service.py")
            && !no_index_patch.contains("rename to")
    );

    let no_index_res = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            "-",
            "--files",
            "service.py",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .write_stdin(no_index_patch)
        .output()
        .unwrap();
    assert!(
        no_index_res.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&no_index_res.stderr)
    );
    let no_index_doc: Value = serde_json::from_slice(&no_index_res.stdout).unwrap();
    let no_index_findings = no_index_doc["findings"].as_array().unwrap();
    assert!(!no_index_findings.is_empty());
    assert!(no_index_findings.iter().all(|f| f["file"] == "service.py"));
}
