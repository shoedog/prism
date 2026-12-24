//! Round-2 regression tests for PR #1159:
//! - Literal Git pathspec characters (`:(literal)service.py`, `wild*card.py`) in snapshot verification
//! - Regular-file enforcement rejecting staged/worktree/diff symlinks (`module.py -> shared.py`)
//! - Git revision resolution (`HEAD^{/feat...i.perf}`, `HEAD^..@`, 2-parent merge `M^@`)
//! - Explicit rejection of combined merge diffs (`<merge>^!` and `diff --cc` / `@@@`)
//! - `--files` narrowing snapshot verification on both `prism` and `prism targets`
//! - POSIX `diff -u` timestamped headers preserving real `b/` directories
//! - True C-quoted Git headers (`\t` and `\\` in filename under `-c core.quotePath=false`)
//! - `--compile-commands` build-warning preservation on the AST-only fast path

use super::schema_support::{check_against_schema, contract_schema};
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

#[cfg(unix)]
#[test]
fn pathspec_magic_and_glob_filenames_are_verified_literally_without_pathspec_expansion() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // 1. A file literally named `:(literal)service.py`: if snapshot verification passed filenames
    //    to git as pathspecs, git would inspect `service.py` (which is clean) instead of the
    //    actual `:(literal)service.py` file!
    let magic_name = ":(literal)service.py";
    fs::write(
        repo.join(magic_name),
        "def staged_leak():\n    f = open('x.txt')\n    return f\n",
    )
    .unwrap();
    run_git(repo, &["--literal-pathspecs", "add", "--", magic_name]);

    // Mutate `:(literal)service.py` unstaged on disk while `service.py` stays clean.
    fs::write(
        repo.join(magic_name),
        "def staged_leak():\n    f = open('x.txt')\n    f.close()\n    return None\n",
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
            "staged file(s) (:(literal)service.py) also have unstaged working-tree edits",
        ));

    // Restore `:(literal)service.py` to match the staged blob -> `--staged` must now succeed.
    fs::write(
        repo.join(magic_name),
        "def staged_leak():\n    f = open('x.txt')\n    return f\n",
    )
    .unwrap();
    let ok = prism_cmd()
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
        ok.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let doc: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(doc["findings"][0]["file"], magic_name);

    // 2. A staged file containing `*` (`wild*card.py`) must not fail when an unrelated tracked file
    //    matching the glob (`wild_other_card.py`) has unstaged edits.
    fs::write(repo.join("wild_other_card.py"), "x = 1\n").unwrap();
    run_git(repo, &["add", "wild_other_card.py"]);
    run_git(repo, &["commit", "-m", "commit magic and wild_other_card"]);

    fs::write(
        repo.join("wild*card.py"),
        "def glob_leak():\n    g = open('g.txt')\n    return g\n",
    )
    .unwrap();
    run_git(repo, &["--literal-pathspecs", "add", "--", "wild*card.py"]);
    // Unstaged edit in `wild_other_card.py` matches `wild*card.py` if treated as a glob!
    fs::write(repo.join("wild_other_card.py"), "x = 2\n").unwrap();

    let glob_ok = prism_cmd()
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
        glob_ok.status.success(),
        "glob filename must not match sibling edits: {}",
        String::from_utf8_lossy(&glob_ok.stderr)
    );
    let glob_doc: Value = serde_json::from_slice(&glob_ok.stdout).unwrap();
    assert_eq!(glob_doc["findings"][0]["file"], "wild*card.py");
}

#[cfg(unix)]
#[test]
fn staged_and_diff_symlinks_are_rejected_and_never_follow_link_target() {
    use std::os::unix::fs::symlink;

    let tmp = init_git_repo();
    let repo = tmp.path();

    fs::write(
        repo.join("shared.py"),
        "def target_leak():\n    f = open('secret.txt')\n    return f\n",
    )
    .unwrap();
    fs::write(repo.join("module.py"), "def old():\n    return 0\n").unwrap();
    run_git(repo, &["add", "shared.py", "module.py"]);
    run_git(
        repo,
        &["commit", "-m", "add regular module.py and shared.py"],
    );

    // Replace regular `module.py` with symlink `module.py -> shared.py` and stage it cleanly.
    fs::remove_file(repo.join("module.py")).unwrap();
    symlink("shared.py", repo.join("module.py")).unwrap();
    run_git(repo, &["add", "module.py"]);

    // `prism --staged` must refuse the non-regular symlink target rather than parsing `shared.py`.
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
        .stderr(predicate::str::contains("non-regular file mode \"120000\""));

    // Even a raw unified diff (`--diff -`) pointing at `module.py` on disk must refuse to follow
    // the symlink in `load_review_inputs`.
    let manual_patch = "--- a/module.py\n+++ b/module.py\n@@ -1 +1,2 @@\n def target_leak():\n+    f = open('secret.txt')\n";
    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            "-",
            "--algorithm",
            "absence",
        ])
        .write_stdin(manual_patch)
        .assert()
        .failure()
        .stderr(predicate::str::contains("is not a regular file"));
}

#[test]
fn git_revisions_handle_dotted_search_selectors_at_alias_merge_parents_and_reject_combined_bang() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // Commit with `...` and `.` inside its commit message so `HEAD^{/feat...i.perf}` exercises
    // dotted revision selectors that are single commits, NOT `A...B` ranges!
    fs::write(repo.join("service.py"), "def clean():\n    return 2\n").unwrap();
    run_git(repo, &["add", "service.py"]);
    run_git(repo, &["commit", "-m", "feat...i.perf: base commit"]);
    let default_branch = run_git(repo, &["rev-parse", "--abbrev-ref", "HEAD"]);

    // Side branch modifying `side.py`
    run_git(repo, &["checkout", "-b", "side"]);
    fs::write(
        repo.join("side.py"),
        "def side_leak():\n    s = open('side.txt')\n    return s\n",
    )
    .unwrap();
    run_git(repo, &["add", "side.py"]);
    run_git(repo, &["commit", "-m", "side change"]);
    let side_sha = run_git(repo, &["rev-parse", "HEAD"]);

    // Main branch modifying `service.py` and merging `side` (creating a real 2-parent merge M).
    run_git(repo, &["checkout", &default_branch]);
    fs::write(
        repo.join("service.py"),
        "def clean():\n    m = open('main.txt')\n    return m\n",
    )
    .unwrap();
    run_git(repo, &["add", "service.py"]);
    run_git(repo, &["commit", "-m", "main change"]);

    run_git(repo, &["merge", "--no-ff", "side", "-m", "merge side"]);
    let merge_sha = run_git(repo, &["rev-parse", "HEAD"]);

    // 1. Single-commit dotted search selector `HEAD^{/feat...i.perf}` must NOT split on `...`.
    let dotted = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "HEAD^{/feat...i.perf}",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        dotted.status.success(),
        "dotted search selector failed: {}",
        String::from_utf8_lossy(&dotted.stderr)
    );
    let dotted_doc: Value = serde_json::from_slice(&dotted.stdout).unwrap();
    let dotted_files: std::collections::BTreeSet<&str> = dotted_doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["file"].as_str())
        .collect();
    assert_eq!(
        dotted_files,
        std::collections::BTreeSet::from(["service.py", "side.py"])
    );

    // 2. `@` endpoint in `HEAD^..@` resolves cleanly and matches the current working tree.
    let at_range = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            "HEAD^..@",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        at_range.status.success(),
        "HEAD^..@ failed: {}",
        String::from_utf8_lossy(&at_range.stderr)
    );

    // 3. 2-parent merge `<merge>^@` diffs parent1 -> parent2 (`side_sha`). At `merge_sha`,
    //    `service.py` on disk differs from `side_sha` (where `service.py` was `"return 2"`),
    //    so `<merge>^@` MUST fail snapshot verification when `service.py` is selected!
    let at_parents_rev = format!("{merge_sha}^@");
    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            &at_parents_rev,
            "--algorithm",
            "absence",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("differ from target revision"));

    // Checking out `side_sha` makes the working tree match parent2, so `<merge>^@` now succeeds!
    run_git(repo, &["checkout", "-q", &side_sha]);
    let at_parents_ok = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            &at_parents_rev,
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        at_parents_ok.status.success(),
        "M^@ on matching parent2 checkout failed: {}",
        String::from_utf8_lossy(&at_parents_ok.stderr)
    );
    run_git(repo, &["checkout", "-q", &default_branch]);

    // 4. Merge `<merge>^!` (combined diff) must be rejected explicitly, while `<merge>^-` (2-tree
    //    diff against first parent) succeeds cleanly!
    let bang_rev = format!("{merge_sha}^!");
    prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            &bang_rev,
            "--algorithm",
            "absence",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Combined merge diff"));

    let minus_rev = format!("{merge_sha}^-");
    let minus_ok = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--git",
            &minus_rev,
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        minus_ok.status.success(),
        "M^- failed: {}",
        String::from_utf8_lossy(&minus_ok.stderr)
    );
}

#[test]
fn files_filter_narrows_snapshot_verification_on_review_and_targets() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    fs::write(
        repo.join("selected.py"),
        "def sel_leak():\n    f = open('sel.txt')\n    return f\n",
    )
    .unwrap();
    fs::write(
        repo.join("other.py"),
        "def oth_leak():\n    g = open('oth.txt')\n    return g\n",
    )
    .unwrap();
    run_git(repo, &["add", "selected.py", "other.py"]);

    // Modify ONLY `other.py` unstaged after staging both files.
    fs::write(repo.join("other.py"), "def oth_leak():\n    return 0\n").unwrap();

    // Unfiltered `--staged` must fail closed naming `other.py`.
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
        .stderr(predicate::str::contains("other.py"));

    // `--staged --files selected.py` must succeed on BOTH `prism` and `prism targets`!
    let rev_ok = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--staged",
            "--files",
            "selected.py",
            "--algorithm",
            "absence",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        rev_ok.status.success(),
        "prism --staged --files selected.py failed: {}",
        String::from_utf8_lossy(&rev_ok.stderr)
    );
    let rev_doc: Value = serde_json::from_slice(&rev_ok.stdout).unwrap();
    let rev_findings = rev_doc["findings"].as_array().unwrap();
    assert!(!rev_findings.is_empty());
    assert!(rev_findings.iter().all(|f| f["file"] == "selected.py"));

    let tgt_ok = prism_cmd()
        .args([
            "targets",
            "--repo",
            repo.to_str().unwrap(),
            "--staged",
            "--files",
            "selected.py",
            "--algorithm",
            "absence",
        ])
        .output()
        .unwrap();
    assert!(
        tgt_ok.status.success(),
        "prism targets --staged --files selected.py failed: {}",
        String::from_utf8_lossy(&tgt_ok.stderr)
    );
    let tgt_doc: Value = serde_json::from_slice(&tgt_ok.stdout).unwrap();
    check_against_schema(&tgt_doc, &contract_schema("targets.schema.json"));
    let tgt_rows = tgt_doc["targets"].as_array().unwrap();
    assert!(!tgt_rows.is_empty());
    assert!(tgt_rows.iter().all(|t| t["site"]["file"] == "selected.py"));
}

#[test]
fn posix_timestamped_diff_binds_to_real_b_directory_and_ast_fastpath_warns_on_bad_compile_commands()
{
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    fs::create_dir_all(repo.join("b")).unwrap();

    // Root `module.py` has NO issues; real `b/module.py` has an unclosed `open()` on line 2.
    fs::write(repo.join("module.py"), "def root_ok():\n    return 42\n").unwrap();
    fs::write(
        repo.join("b/module.py"),
        "def sub_leak():\n    f = open('sub.txt')\n    return f\n",
    )
    .unwrap();

    let posix_patch = "\
--- b/module.py.orig\t2026-12-23 03:01:00.000000000 -0700
+++ b/module.py\t2026-12-23 03:02:00.000000000 -0700
@@ -1,2 +1,3 @@
 def sub_leak():
+    f = open('sub.txt')
     return f
";
    let missing_cc = repo.join("missing-compile-commands.json");

    let out = prism_cmd()
        .args([
            "--repo",
            repo.to_str().unwrap(),
            "--diff",
            "-",
            "--algorithm",
            "absence",
            "--compile-commands",
            missing_cc.to_str().unwrap(),
            "--format",
            "json",
        ])
        .write_stdin(posix_patch)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Warning: failed to load type database:"),
        "AST-only fast path must still warn on explicit missing --compile-commands; stderr={stderr:?}"
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = doc["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    assert!(
        findings.iter().all(|f| f["file"] == "b/module.py"),
        "expected all findings on b/module.py, got {findings:?}"
    );
}

#[cfg(unix)]
#[test]
fn c_quoted_filename_with_tab_and_backslash_decodes_added_lines_and_deletion_anchors() {
    let tmp = init_git_repo();
    let repo = tmp.path();

    // Even with `-c core.quotePath=false`, Git MUST C-quote paths containing `\t` or `\\`.
    let rel_dir = "dir\twith_tab";
    let rel_file = "dir\twith_tab/q\\file.py";
    fs::create_dir_all(repo.join(rel_dir)).unwrap();
    fs::write(
        repo.join(rel_file),
        "def first():\n    return 1\n\n@guard\ndef second():\n    return 2\n",
    )
    .unwrap();
    run_git(repo, &["--literal-pathspecs", "add", "--", rel_file]);
    run_git(repo, &["commit", "-m", "add tab+backslash filename"]);

    // Modify with an added leak in `first` AND a pure decorator deletion above `second`.
    fs::write(
        repo.join(rel_file),
        "def first():\n    f = open('q.txt')\n    return f\n\ndef second():\n    return 2\n",
    )
    .unwrap();

    // Verify raw git diff actually C-quotes this filename under `-c core.quotePath=false`.
    let raw_patch = run_git(
        repo,
        &[
            "-c",
            "core.quotePath=false",
            "diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--",
        ],
    );
    assert!(
        raw_patch.contains("+++ \"b/dir\\twith_tab/q\\\\file.py\""),
        "expected C-quoted +++ header in git diff, got:\n{raw_patch}"
    );
    let anchors = prism::diff::deletion_anchors(&raw_patch);
    let file_anchors = anchors
        .get(rel_file)
        .expect("deletion_anchors must decode C-quoted path");
    assert!(
        !file_anchors.next_definition.is_empty(),
        "expected deleted @guard next_definition anchor, got {file_anchors:?}"
    );

    // Run `prism --git` end-to-end on the C-quoted file.
    let out = prism_cmd()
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
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["findings"][0]["file"], rel_file);
    assert_eq!(doc["findings"][0]["line"], 2);
}
