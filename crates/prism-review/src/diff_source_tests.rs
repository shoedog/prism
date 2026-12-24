use super::git_snapshot::display_range_target;
use super::*;

#[test]
fn resolve_diff_source_stdin_file_and_git_modes() {
    let repo = Path::new(".");
    assert_eq!(
        resolve_diff_source(repo, Some(Path::new("-")), None, false).unwrap(),
        DiffSource::Stdin
    );
    assert_eq!(
        resolve_diff_source(repo, Some(Path::new("./-")), None, false).unwrap(),
        DiffSource::File(Path::new("./-"))
    );
    assert_eq!(
        resolve_diff_source(repo, None, Some("HEAD"), false).unwrap(),
        DiffSource::Git {
            repo,
            rev: Some("HEAD"),
            staged: false,
        }
    );
    assert_eq!(
        resolve_diff_source(repo, None, None, true).unwrap(),
        DiffSource::Git {
            repo,
            rev: None,
            staged: true,
        }
    );
    assert_eq!(
        resolve_diff_source(repo, None, Some("main"), true).unwrap(),
        DiffSource::Git {
            repo,
            rev: Some("main"),
            staged: true,
        }
    );
}

#[test]
fn resolve_diff_source_and_public_reader_reject_flag_like_git_rev_and_empty_stdin() {
    let repo = Path::new(".");
    assert!(resolve_diff_source(repo, None, Some("--output=/tmp/x"), false).is_err());
    assert!(resolve_diff_source(repo, None, Some(""), false).is_err());
    assert!(resolve_diff_source(repo, Some(Path::new("a.diff")), Some("HEAD"), false).is_err());
    assert!(resolve_diff_source(repo, Some(Path::new("a.diff")), None, true).is_err());
    assert!(resolve_diff_source(repo, None, None, false).is_err());

    let mut empty = Cursor::new(b"" as &[u8]);
    let direct_err = read_diff_from_source(
        DiffSource::Git {
            repo,
            rev: Some("--output=/tmp/x"),
            staged: false,
        },
        &mut empty,
    )
    .unwrap_err();
    assert!(direct_err.to_string().contains("Invalid --git revision"));

    let mut ws = Cursor::new(b"   \n\t  " as &[u8]);
    let stdin_err = read_diff_from_source(DiffSource::Stdin, &mut ws).unwrap_err();
    assert!(stdin_err.to_string().contains("empty"));
}

#[test]
fn read_diff_from_stdin_rejects_combined_merge_diff_and_displays_range_labels() {
    let mut cursor = Cursor::new(b"--- a/x.py\n+++ b/x.py\n@@ -1 +1 @@\n-a\n+b\n");
    let text = read_diff_from_source(DiffSource::Stdin, &mut cursor).unwrap();
    assert!(text.contains("+++ b/x.py"));

    let mut combined = Cursor::new(
        b"diff --cc x.py\nindex 1111111,2222222..3333333\n--- a/x.py\n+++ b/x.py\n@@@ -1,1 -1,1 +1,1 @@@\n++merged\n",
    );
    let err = read_diff_from_source(DiffSource::Stdin, &mut combined).unwrap_err();
    assert!(err.to_string().contains("Combined merge diffs"));

    assert_eq!(
        display_range_target("main..feat", "abcdef1234567890"),
        "feat"
    );
    assert_eq!(display_range_target("main..", "abcdef1234567890"), "HEAD");
    assert_eq!(
        display_range_target("main...feat", "abcdef1234567890"),
        "feat"
    );
    assert_eq!(
        display_range_target("abc123^!", "abcdef1234567890"),
        "abc123"
    );
    assert_eq!(
        display_range_target("abc123^-2", "abcdef1234567890"),
        "abc123"
    );
    assert_eq!(
        display_range_target("HEAD^{/a..b}..HEAD", "abcdef1234567890"),
        "abcdef123456"
    );
}

#[test]
fn upfront_single_algorithm_validation_catches_missing_and_malformed_flags() {
    let params = AlgorithmParams::default();
    assert!(
        validate_single_algorithm_cli_params(SlicingAlgorithm::Chop, &params)
            .unwrap_err()
            .to_string()
            .contains("--chop-source")
    );
    assert!(
        validate_single_algorithm_cli_params(SlicingAlgorithm::ConditionedSlice, &params)
            .unwrap_err()
            .to_string()
            .contains("--condition")
    );
    assert!(
        validate_single_algorithm_cli_params(SlicingAlgorithm::DeltaSlice, &params)
            .unwrap_err()
            .to_string()
            .contains("--old-repo")
    );

    let mut bad_chop = AlgorithmParams::default();
    bad_chop.chop_source = Some(":3".into());
    bad_chop.chop_sink = Some("a.py:3".into());
    assert!(validate_single_algorithm_cli_params(SlicingAlgorithm::Chop, &bad_chop).is_err());

    let mut good_chop = AlgorithmParams::default();
    good_chop.chop_source = Some("a.py:1".into());
    good_chop.chop_sink = Some("a.py:3".into());
    assert!(validate_single_algorithm_cli_params(SlicingAlgorithm::Chop, &good_chop).is_ok());
}

#[test]
fn loaded_sources_must_match_the_captured_worktree_snapshot() {
    let original = "x = 2\n";
    let acquired = AcquiredDiff {
        diff_text: String::new(),
        expected_blob_sha256: Some(BTreeMap::from([(
            "sample.py".into(),
            Sha256::digest(original).into(),
        )])),
        snapshot_kind: Some(SnapshotKind::Worktree),
    };
    let mut sources = BTreeMap::from([("sample.py".into(), original.into())]);
    acquired.verify_loaded_sources(&sources).unwrap();

    sources.insert("sample.py".into(), "x = 3\n".into());
    let error = acquired.verify_loaded_sources(&sources).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Cannot analyze --git diff because working-tree file(s) (sample.py) changed on disk while loading sources; re-run prism on a stable working tree"
    );
}

#[test]
fn public_diff_reader_returns_the_named_file_verbatim() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("review.patch");
    let patch = "--- a/sample.py\n+++ b/sample.py\n@@ -1 +1 @@\n-x = 1\n+x = 2\n";
    fs::write(&path, patch).unwrap();

    assert_eq!(
        read_diff_text(dir.path(), Some(&path), None, false).unwrap(),
        patch
    );
    let missing = dir.path().join("missing.patch");
    assert_eq!(
        read_diff_text(dir.path(), Some(&missing), None, false)
            .unwrap_err()
            .to_string(),
        format!("Failed to read diff: {missing:?}")
    );
}

#[test]
fn upfront_validation_names_bad_context_options_and_conditions() {
    let mut params = AlgorithmParams::default();
    params.taint_context.depth = 0;
    assert_eq!(
        validate_single_algorithm_cli_params(SlicingAlgorithm::Taint, &params)
            .unwrap_err()
            .to_string(),
        "invalid taint-context options: depth must be in 1..=4"
    );

    params.taint_context = Default::default();
    params.condition = Some("x".into());
    assert_eq!(
        validate_single_algorithm_cli_params(SlicingAlgorithm::ConditionedSlice, &params)
            .unwrap_err()
            .to_string(),
        "Failed to parse condition: x"
    );
}
