use super::*;
use std::io::ErrorKind;
use tempfile::TempDir;

const FILE: &str = "sample.py";
const BASE: &str = "x = 1\n";
const TARGET: &str = "x = 2\n";
const TARGET_OID: &str = "407de3068e7b5950585d5abed9776d104235a85d";

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=Prism Test",
            "-c",
            "user.email=prism@example.test",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn repo_with_base() -> TempDir {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();
    git(
        repo,
        &[
            "init",
            "--quiet",
            "--template=",
            "--initial-branch=base-branch",
            "--object-format=sha1",
        ],
    );
    fs::write(repo.join(FILE), BASE).unwrap();
    git(repo, &["add", "--", FILE]);
    git(repo, &["commit", "--quiet", "-m", "base"]);
    dir
}

fn patch(path: &str, metadata: &str) -> String {
    format!(
        "diff --git a/{path} b/{path}\n{metadata}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-{BASE}+{TARGET}"
    )
}

fn target_patch(path: &str) -> String {
    patch(path, &format!("index 1111111..{TARGET_OID} 100644"))
}

#[test]
fn no_revision_selects_index_or_worktree_and_empty_diff_needs_no_sources() {
    let dir = repo_with_base();
    for staged in [false, true] {
        let got = acquire_git_diff(dir.path(), None, staged, None).unwrap();
        assert!(got.diff_text.is_empty());
        assert_eq!(got.expected_blob_sha256, Some(BTreeMap::new()));
        assert!(matches!(
            (staged, got.snapshot_kind),
            (false, Some(SnapshotKind::Worktree)) | (true, Some(SnapshotKind::Staged))
        ));
    }
}

#[test]
fn worktree_and_index_diffs_use_the_requested_baseline() {
    let dir = repo_with_base();
    let repo = dir.path();
    git(repo, &["tag", "base"]);
    fs::write(repo.join(FILE), "x = 10\n").unwrap();
    git(repo, &["commit", "--quiet", "-am", "intermediate"]);
    fs::write(repo.join(FILE), TARGET).unwrap();
    git(repo, &["add", "--", FILE]);

    for staged in [false, true] {
        let got = acquire_git_diff(repo, Some("base"), staged, None).unwrap();
        assert!(got.diff_text.contains(&format!("-{BASE}+{TARGET}")));
        assert!(matches!(
            (staged, got.snapshot_kind),
            (false, Some(SnapshotKind::Worktree)) | (true, Some(SnapshotKind::Staged))
        ));
        assert_eq!(
            got.expected_blob_sha256,
            Some(BTreeMap::from([(
                FILE.into(),
                Sha256::digest(TARGET).into()
            )]))
        );
    }
}

#[test]
fn symmetric_range_compares_the_merge_base_to_the_right_tip() {
    let dir = repo_with_base();
    let repo = dir.path();
    let base = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["switch", "--quiet", "-c", "left"]);
    fs::write(repo.join(FILE), "x = 99\n").unwrap();
    git(repo, &["commit", "--quiet", "-am", "left change"]);
    git(repo, &["switch", "--quiet", "-c", "right", &base]);
    fs::write(repo.join(FILE), TARGET).unwrap();
    git(repo, &["commit", "--quiet", "-am", "right change"]);

    let raw_rev = "left...right";
    let plan = resolve_git_diff_plan(repo, Some(raw_rev), false).unwrap();
    let GitDiffPlan::Range {
        left_sha,
        right_sha,
        raw_rev: planned_rev,
        target_label,
    } = plan
    else {
        panic!("expected a resolved two-commit range");
    };
    assert_eq!(left_sha, base);
    assert_eq!(right_sha, git(repo, &["rev-parse", "right"]));
    assert_eq!(planned_rev, raw_rev);
    assert_eq!(target_label, "right");
    let got = acquire_git_diff(repo, Some(raw_rev), false, None).unwrap();
    assert!(got.diff_text.contains(&format!("-{BASE}+{TARGET}")));
    assert_eq!(
        got.expected_blob_sha256,
        Some(BTreeMap::from([(
            FILE.into(),
            Sha256::digest(TARGET).into()
        )]))
    );
}

#[test]
fn staged_rejects_two_dot_and_both_symmetric_range_plans() {
    let dir = repo_with_base();
    let repo = dir.path();
    fs::write(repo.join(FILE), TARGET).unwrap();
    git(repo, &["commit", "--quiet", "-am", "second"]);
    let unrelated = git(repo, &["commit-tree", "HEAD^{tree}", "-m", "unrelated"]);

    for raw_rev in [
        "HEAD^..HEAD",
        "HEAD^...HEAD",
        &format!("{unrelated}...HEAD"),
    ] {
        assert_eq!(
            acquire_git_diff(repo, Some(raw_rev), true, None)
                .unwrap_err()
                .to_string(),
            format!("--staged cannot be combined with a commit range ('--git {raw_rev}')")
        );
    }
}

#[test]
fn negative_only_revision_has_no_target_commit() {
    let dir = repo_with_base();
    assert_eq!(
        acquire_git_diff(dir.path(), Some("^HEAD"), false, None)
            .unwrap_err()
            .to_string(),
        "git diff failed: revision \"^HEAD\" does not resolve to a target commit"
    );
}

#[test]
fn empty_parent_shorthand_labels_fall_back_to_the_target_oid() {
    for raw_rev in ["^!", "^-", "HEAD^-text"] {
        assert_eq!(display_range_target(raw_rev, TARGET_OID), "407de3068e7b");
    }
}

#[test]
fn command_launch_errors_identify_the_git_operation() {
    let repo = Path::new("invalid\0repo");
    for (rev, operation) in [(Some("HEAD"), "rev-parse"), (None, "diff")] {
        let error = acquire_git_diff(repo, rev, false, None).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("Failed to execute git {operation} in {repo:?}")
        );
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            ErrorKind::InvalidInput
        );
    }

    let error =
        verify_git_targets_against_disk(repo, &target_patch(FILE), None, &SnapshotKind::Staged)
            .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("Failed to spawn git cat-file --batch in {repo:?}")
    );
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn paths_must_be_relative_without_parent_traversal() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();
    let absolute = repo.join(FILE);
    fs::write(&absolute, TARGET).unwrap();
    assert!(matches!(
        read_regular_worktree_bytes(repo, "./sample.py").unwrap(),
        DiskFileRead::Regular(bytes) if bytes == TARGET.as_bytes()
    ));
    for (path, reason) in [
        ("", "is not a safe repository-relative path"),
        (
            absolute.to_str().unwrap(),
            "is not a safe repository-relative path",
        ),
        (
            "../sample.py",
            "contains disallowed path traversal component",
        ),
    ] {
        let read = read_regular_worktree_bytes(repo, path).unwrap();
        assert!(
            matches!(read, DiskFileRead::NonRegular(message) if message == format!(
                "diff path {path:?} {reason}"
            ))
        );
    }
}

#[test]
fn worktree_snapshot_rejects_a_file_as_parent_and_a_directory_as_target() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();
    let parent = repo.join("parent");
    fs::write(&parent, TARGET).unwrap();
    fs::create_dir(repo.join(FILE)).unwrap();

    for (path, reason) in [
        (
            "parent/sample.py",
            format!("parent component {parent:?} of \"parent/sample.py\" is not a directory"),
        ),
        (FILE, format!("{FILE:?} is not a regular file")),
    ] {
        let error = verify_git_targets_against_disk(
            repo,
            &target_patch(path),
            None,
            &SnapshotKind::Worktree,
        )
        .unwrap_err();
        assert_eq!(error.to_string(), format!("Cannot analyze diff: {reason}"));
    }
}

#[cfg(unix)]
#[test]
fn worktree_snapshot_rejects_symlink_even_when_referent_matches() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();
    fs::write(repo.join("real.py"), TARGET).unwrap();
    std::os::unix::fs::symlink("real.py", repo.join(FILE)).unwrap();

    let error =
        verify_git_targets_against_disk(repo, &target_patch(FILE), None, &SnapshotKind::Worktree)
            .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Cannot analyze diff: \"sample.py\" is a symbolic link; only regular files are supported"
    );
}

#[cfg(unix)]
#[test]
fn stat_failure_names_the_path_that_could_not_be_checked() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("x".repeat(4096));
    let error = match read_regular_worktree_bytes(
        dir.path(),
        path.file_name().unwrap().to_str().unwrap(),
    ) {
        Err(error) => error,
        Ok(_) => panic!("an overlong path component must fail stat"),
    };
    assert_eq!(error.to_string(), format!("Failed to stat {path:?}"));
}

#[test]
fn vanished_worktree_target_is_reported_as_an_oid_mismatch() {
    let dir = TempDir::new().unwrap();
    let error = verify_git_targets_against_disk(
        dir.path(),
        &target_patch(FILE),
        None,
        &SnapshotKind::Worktree,
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Cannot analyze --git diff because working-tree file(s) (sample.py) under --repo do not match Git's diff target OID (file changed during diff capture, or Git's worktree/filter differs from --repo)"
    );
}

#[test]
fn staged_snapshot_reports_missing_and_nonregular_targets() {
    let dir = repo_with_base();
    let repo = dir.path();
    fs::write(repo.join(FILE), TARGET).unwrap();
    git(repo, &["add", "--", FILE]);
    fs::remove_file(repo.join(FILE)).unwrap();

    let error = acquire_git_diff(repo, None, true, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Cannot analyze --staged diff because staged file(s) (sample.py) also have unstaged working-tree edits; source analysis reads files from --repo on disk (stage or stash unstaged edits to those files first)"
    );

    fs::create_dir(repo.join(FILE)).unwrap();
    let error = acquire_git_diff(repo, None, true, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Cannot analyze diff: \"sample.py\" is not a regular file"
    );
}

#[test]
fn selected_targets_require_a_mode_and_valid_oid() {
    let dir = TempDir::new().unwrap();
    let cases = [
        (
            format!("--- a/{FILE}\n+++ b/{FILE}\n@@ -1 +1 @@\n-{BASE}+{TARGET}"),
            "missing patch metadata for \"sample.py\"".to_owned(),
        ),
        (
            patch(FILE, &format!("index 1111111..{TARGET_OID}")),
            "missing destination file mode for \"sample.py\"".to_owned(),
        ),
        (
            patch(FILE, "index 1111111..0000000 100644"),
            "invalid target blob OID \"0000000\" for \"sample.py\"".to_owned(),
        ),
        (
            patch(FILE, "index 1111111..xyz 100644"),
            "invalid target blob OID \"\" for \"sample.py\"".to_owned(),
        ),
    ];
    for (diff, reason) in cases {
        let error =
            verify_git_targets_against_disk(dir.path(), &diff, None, &SnapshotKind::Worktree)
                .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("git diff snapshot verification failed: {reason}")
        );
        let excluded = verify_git_targets_against_disk(
            dir.path(),
            &diff,
            Some(&HashSet::from(["other.py".into()])),
            &SnapshotKind::Worktree,
        )
        .unwrap();
        assert!(excluded.is_empty());
    }
}

#[test]
fn batch_verification_rejects_missing_blob_even_if_disk_bytes_match_patch() {
    let dir = repo_with_base();
    let repo = dir.path();
    fs::write(repo.join(FILE), TARGET).unwrap();
    // The new bytes are on disk, but the Git object was never staged or committed.
    let error =
        verify_git_targets_against_disk(repo, &target_patch(FILE), None, &SnapshotKind::Staged)
            .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("git cat-file --batch returned unexpected header \"{TARGET_OID} missing\" for {FILE:?} (expected blob {TARGET_OID})")
    );
}

#[test]
fn batch_verification_reports_eof_before_target_header() {
    let dir = TempDir::new().unwrap();
    let missing_repo = dir.path().join("missing");
    let error = verify_git_targets_against_disk(
        &missing_repo,
        &target_patch(FILE),
        None,
        &SnapshotKind::Staged,
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "git cat-file --batch terminated unexpectedly while reading \"sample.py\""
    );
}
