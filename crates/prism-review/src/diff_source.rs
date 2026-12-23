//! CLI diff input acquisition (`--diff <PATH|->`, `--git [REV]`, `--staged`)
//! and upfront single-algorithm parameter validation.

use crate::algorithms::conditioned_slice::Condition;
use crate::api::AlgorithmParams;
use anyhow::{Context, Result};
use prism::slice::SlicingAlgorithm;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

/// Resolved diff source selected by CLI flags.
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
    read_diff_from_source(source, &mut std::io::stdin().lock())
}

/// Testable core of [`read_diff_text`] taking an explicit `stdin` reader.
pub fn read_diff_from_source(source: DiffSource<'_>, stdin: &mut dyn Read) -> Result<String> {
    match source {
        DiffSource::Stdin => {
            let mut buf = String::new();
            stdin
                .read_to_string(&mut buf)
                .context("Failed to read diff from stdin")?;
            Ok(buf)
        }
        DiffSource::File(path) => {
            fs::read_to_string(path).with_context(|| format!("Failed to read diff: {:?}", path))
        }
        DiffSource::Git { repo, rev, staged } => run_git_diff(repo, rev, staged),
    }
}

fn run_git_diff(repo: &Path, rev: Option<&str>, staged: bool) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).args([
        "diff",
        "--no-ext-diff",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ]);
    if staged {
        cmd.arg("--cached");
    }
    if let Some(rev) = rev {
        cmd.arg(rev);
    }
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
    Ok(String::from_utf8(output.stdout)
        .unwrap_or_else(|err| String::from_utf8_lossy(&err.into_bytes()).into_owned()))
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
            validate_file_line(source)?;
            validate_file_line(sink)?;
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

fn validate_file_line(s: &str) -> Result<()> {
    let parts: Vec<&str> = s.rsplitn(2, ':').collect();
    if parts.len() != 2 || parts[1].is_empty() {
        anyhow::bail!("Expected file:line format, got: {}", s);
    }
    let _: usize = parts[0]
        .parse()
        .with_context(|| format!("Invalid line number: {}", parts[0]))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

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
    fn resolve_diff_source_rejects_flag_like_git_rev_and_conflicts() {
        let repo = Path::new(".");
        assert!(resolve_diff_source(repo, None, Some("--output=/tmp/x"), false).is_err());
        assert!(resolve_diff_source(repo, None, Some(""), false).is_err());
        assert!(resolve_diff_source(repo, Some(Path::new("a.diff")), Some("HEAD"), false).is_err());
        assert!(resolve_diff_source(repo, Some(Path::new("a.diff")), None, true).is_err());
        assert!(resolve_diff_source(repo, None, None, false).is_err());
    }

    #[test]
    fn read_diff_from_stdin_reader() {
        let mut cursor = Cursor::new(b"--- a/x.py\n+++ b/x.py\n@@ -1 +1 @@\n-a\n+b\n");
        let text = read_diff_from_source(DiffSource::Stdin, &mut cursor).unwrap();
        assert!(text.contains("+++ b/x.py"));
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
        bad_chop.chop_source = Some("no_line_number".into());
        bad_chop.chop_sink = Some("a.py:3".into());
        assert!(validate_single_algorithm_cli_params(SlicingAlgorithm::Chop, &bad_chop).is_err());

        let mut good_chop = AlgorithmParams::default();
        good_chop.chop_source = Some("a.py:1".into());
        good_chop.chop_sink = Some("a.py:3".into());
        assert!(validate_single_algorithm_cli_params(SlicingAlgorithm::Chop, &good_chop).is_ok());
    }
}
