//! CLI diff input acquisition (`--diff <PATH|->`, `--git [REV]`, `--staged`)
//! and upfront single-algorithm parameter validation.

use crate::algorithms::conditioned_slice::Condition;
use crate::api::AlgorithmParams;
use anyhow::{Context, Result};
use prism::diff::DiffInput;
use prism::slice::SlicingAlgorithm;
use std::collections::BTreeSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use std::process::Command;

/// Resolved diff source selected by CLI flags.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffSource<'a> {
    /// `--diff -`: read unified diff or JSON diff spec from standard input.
    Stdin,
    /// `--diff <PATH>`: read unified diff or JSON diff spec from disk.
    File(&'a Path),
    /// `--git [REV]` and/or `--staged`: invoke `git -C <repo> diff ...`.
    Git {
        repo: &'a Path,
        rev: Option<&'a str>,
        staged: bool,
    },
}

/// Resolve and validate the requested diff source before reading files or invoking Git.
pub fn resolve_diff_source<'a>(
    repo: &'a Path,
    diff: Option<&'a Path>,
    git: Option<&'a str>,
    staged: bool,
) -> Result<DiffSource<'a>> {
    if let Some(path) = diff {
        if git.is_some() || staged {
            anyhow::bail!("--diff cannot be combined with --git or --staged");
        }
        if path == Path::new("-") {
            return Ok(DiffSource::Stdin);
        }
        return Ok(DiffSource::File(path));
    }

    if git.is_some() || staged {
        if let Some(rev) = git {
            validate_git_revision(rev)?;
        }
        return Ok(DiffSource::Git {
            repo,
            rev: git,
            staged,
        });
    }

    anyhow::bail!("--diff (or --git / --staged) is required")
}

/// Reject empty or option-like (`-…`) revision tokens so `--git` cannot inject
/// flags into `git diff`.
pub fn validate_git_revision(rev: &str) -> Result<()> {
    if rev.is_empty() || rev.starts_with('-') {
        anyhow::bail!(
            "Invalid --git revision {:?}: revision must not be empty or start with '-'",
            rev
        );
    }
    Ok(())
}

/// Acquire the diff text from `--diff <PATH|->`, `--git [REV]`, or `--staged`.
pub fn read_diff_text(
    repo: &Path,
    diff: Option<&Path>,
    git: Option<&str>,
    staged: bool,
) -> Result<String> {
    let source = resolve_diff_source(repo, diff, git, staged)?;
    match source {
        DiffSource::Stdin => read_diff_from_source(source, &mut std::io::stdin().lock()),
        _ => read_diff_from_source(source, &mut Cursor::new(&[])),
    }
}

/// Testable core of [`read_diff_text`] taking an explicit `stdin` reader.
pub fn read_diff_from_source(source: DiffSource<'_>, stdin: &mut dyn Read) -> Result<String> {
    match source {
        DiffSource::Stdin => {
            let mut buf = String::new();
            stdin
                .read_to_string(&mut buf)
                .context("Failed to read diff from stdin")?;
            if buf.trim().is_empty() {
                anyhow::bail!("Diff input from stdin is empty");
            }
            Ok(buf)
        }
        DiffSource::File(path) => {
            fs::read_to_string(path).with_context(|| format!("Failed to read diff: {:?}", path))
        }
        DiffSource::Git { repo, rev, staged } => run_git_diff(repo, rev, staged),
    }
}

fn run_git_diff(repo: &Path, rev: Option<&str>, staged: bool) -> Result<String> {
    if let Some(rev) = rev {
        validate_git_revision(rev)?;
    }
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotePath=false"])
        .arg("-C")
        .arg(repo)
        .args([
            "diff",
            "--relative",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]);
    if staged {
        cmd.arg("--cached");
    }
    if let Some(rev) = rev {
        cmd.arg(rev);
    }
    cmd.arg("--");

    let output = cmd
        .output()
        .with_context(|| format!("Failed to execute git diff in {:?}", repo))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            anyhow::bail!("git diff exited with {}", output.status);
        }
        anyhow::bail!("git diff failed ({}): {}", output.status, detail);
    }
    let diff_text =
        String::from_utf8(output.stdout).context("git diff output is not valid UTF-8")?;
    verify_git_snapshot_matches_worktree(repo, rev, staged, &diff_text)?;
    Ok(diff_text)
}

/// Extract the right-hand target commit when `rev` uses range notation (`A..B`,
/// `A...B`, `X^!`, `X^-`). Single revisions (`HEAD`, `main`, `HEAD~1`) return
/// `None` because `git diff <commit> --` compares `<commit>` against the live
/// working tree on disk.
fn range_target_revision(rev: &str) -> Option<&str> {
    if let Some((_, rhs)) = rev.split_once("...") {
        return Some(if rhs.is_empty() { "HEAD" } else { rhs });
    }
    if let Some((_, rhs)) = rev.split_once("..") {
        return Some(if rhs.is_empty() { "HEAD" } else { rhs });
    }
    if let Some(lhs) = rev.strip_suffix("^!") {
        if !lhs.is_empty() {
            return Some(lhs);
        }
    }
    if let Some((lhs, n)) = rev.rsplit_once("^-") {
        if !lhs.is_empty() && (n.is_empty() || n.bytes().all(|b| b.is_ascii_digit())) {
            return Some(lhs);
        }
    }
    None
}

/// Ensure the working-tree files that `load_review_inputs` will read from disk
/// match the right-hand snapshot of the diff (`index` for `--staged`, or `<B>`
/// for range revisions like `--git A..B`), preventing silent line-number skew.
fn verify_git_snapshot_matches_worktree(
    repo: &Path,
    rev: Option<&str>,
    staged: bool,
    diff_text: &str,
) -> Result<()> {
    if diff_text.trim().is_empty() {
        return Ok(());
    }
    let target_rev = if staged {
        None
    } else {
        match rev.and_then(range_target_revision) {
            Some(rhs) => {
                validate_git_revision(rhs)?;
                Some(rhs)
            }
            None => return Ok(()),
        }
    };

    let parsed = DiffInput::parse_unified_diff(diff_text);
    let anchors = prism::diff::deletion_anchors(diff_text);
    let mut paths: BTreeSet<&str> = parsed.files.iter().map(|f| f.file_path.as_str()).collect();
    for file in anchors.keys() {
        paths.insert(file.as_str());
    }
    if paths.is_empty() {
        return Ok(());
    }

    let mut check = Command::new("git");
    check.arg("-C").arg(repo).args([
        "diff",
        "--relative",
        "--no-ext-diff",
        "--no-textconv",
        "--quiet",
    ]);
    if let Some(rhs) = target_rev {
        check.arg(rhs);
    }
    check.arg("--");
    for path in &paths {
        check.arg(path);
    }
    let out = check
        .output()
        .with_context(|| format!("Failed to verify git working-tree snapshot in {:?}", repo))?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(1) => {
            let sample = paths.iter().copied().take(3).collect::<Vec<_>>().join(", ");
            if staged {
                anyhow::bail!(
                    "Cannot analyze --staged diff because staged file(s) ({sample}) also have unstaged working-tree edits; source analysis reads files from --repo on disk (stage or stash unstaged edits to those files first)"
                );
            }
            let raw_rev = rev.unwrap_or("range");
            let rhs = target_rev.unwrap_or("HEAD");
            anyhow::bail!(
                "Cannot analyze '--git {raw_rev}' because working-tree file(s) ({sample}) differ from target revision {rhs:?}; source analysis reads files from --repo on disk (checkout {rhs:?} or clean working-tree edits first)"
            );
        }
        _ => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            anyhow::bail!(
                "git diff snapshot verification failed ({}): {}",
                out.status,
                stderr.trim()
            );
        }
    }
}

/// Validate algorithm-specific required flags for a single-algorithm CLI run
/// before reading diff input, scanning the repository, or building the CPG.
///
/// Multi-algorithm runs deliberately skip this upfront bail so that individual
/// algorithm errors (`errors[]`) continue to be collected per algorithm while
/// sibling algorithms still execute.
pub fn validate_single_algorithm_cli_params(
    algorithm: SlicingAlgorithm,
    params: &AlgorithmParams,
) -> Result<()> {
    params
        .taint_context
        .validate()
        .map_err(|error| anyhow::anyhow!("invalid taint-context options: {error}"))?;

    match algorithm {
        SlicingAlgorithm::Chop => {
            let source = params
                .chop_source
                .as_ref()
                .context("--chop-source required for chop algorithm")?;
            let sink = params
                .chop_sink
                .as_ref()
                .context("--chop-sink required for chop algorithm")?;
            let _ = crate::api::run::parse_file_line(source)?;
            let _ = crate::api::run::parse_file_line(sink)?;
        }
        SlicingAlgorithm::ConditionedSlice => {
            let cond_str = params
                .condition
                .as_ref()
                .context("--condition required for conditioned algorithm")?;
            Condition::parse(cond_str)
                .with_context(|| format!("Failed to parse condition: {}", cond_str))?;
        }
        SlicingAlgorithm::DeltaSlice => {
            let _ = params
                .old_repo
                .as_ref()
                .context("--old-repo required for delta algorithm")?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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

        // Direct construction of DiffSource::Git still validates at subprocess boundary.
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

        // Empty or whitespace-only stdin fails closed.
        let mut ws = Cursor::new(b"   \n\t  " as &[u8]);
        let stdin_err = read_diff_from_source(DiffSource::Stdin, &mut ws).unwrap_err();
        assert!(stdin_err.to_string().contains("empty"));
    }

    #[test]
    fn read_diff_from_stdin_reader_and_range_target_extraction() {
        let mut cursor = Cursor::new(b"--- a/x.py\n+++ b/x.py\n@@ -1 +1 @@\n-a\n+b\n");
        let text = read_diff_from_source(DiffSource::Stdin, &mut cursor).unwrap();
        assert!(text.contains("+++ b/x.py"));

        assert_eq!(range_target_revision("HEAD"), None);
        assert_eq!(range_target_revision("HEAD~1"), None);
        assert_eq!(range_target_revision("main..feat"), Some("feat"));
        assert_eq!(range_target_revision("main.."), Some("HEAD"));
        assert_eq!(range_target_revision("main...feat"), Some("feat"));
        assert_eq!(range_target_revision("main..."), Some("HEAD"));
        assert_eq!(range_target_revision("abc123^!"), Some("abc123"));
        assert_eq!(range_target_revision("abc123^-"), Some("abc123"));
        assert_eq!(range_target_revision("abc123^-2"), Some("abc123"));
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
}
