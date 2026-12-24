//! CLI diff input acquisition (`--diff <PATH|->`, `--git [REV]`, `--staged`),
//! Git snapshot-to-source verification, and upfront single-algorithm validation.

#[path = "diff_source_git.rs"]
mod git_snapshot;

use crate::algorithms::conditioned_slice::Condition;
use crate::api::AlgorithmParams;
use anyhow::{Context, Result};
use prism::slice::SlicingAlgorithm;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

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

/// Acquired diff text together with pinned SHA-256 digests of the target snapshot
/// blobs so the CLI can verify the exact `String` buffers handed to `ParsedFile::parse`.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct AcquiredDiff {
    pub diff_text: String,
    pub(super) expected_blob_sha256: Option<BTreeMap<String, [u8; 32]>>,
    pub(super) snapshot_kind: Option<SnapshotKind>,
}

#[derive(Debug, Clone)]
pub(super) enum SnapshotKind {
    Worktree,
    Staged,
    Range {
        raw_rev: String,
        target_label: String,
    },
}

impl AcquiredDiff {
    /// Verify that every parsed source file in `sources` matches the exact target
    /// blob bytes from the Git snapshot that produced [`Self::diff_text`].
    pub fn verify_loaded_sources(&self, sources: &BTreeMap<String, String>) -> Result<()> {
        let Some(expected) = &self.expected_blob_sha256 else {
            return Ok(());
        };
        let mut mismatched = Vec::new();
        for (path, content) in sources {
            let actual: [u8; 32] = Sha256::digest(content.as_bytes()).into();
            if expected.get(path.as_str()) != Some(&actual) {
                mismatched.push(path.as_str());
            }
        }
        if mismatched.is_empty() {
            return Ok(());
        }
        git_snapshot::bail_snapshot_mismatch(
            self.snapshot_kind
                .as_ref()
                .unwrap_or(&SnapshotKind::Worktree),
            &mismatched,
        )
    }
}

/// Parse `--files a,b` into the exact `HashSet<String>` used by both snapshot
/// verification and `ReviewOptions::files_filter`.
pub fn parse_files_filter(raw: Option<&str>) -> Option<HashSet<String>> {
    raw.map(|files| files.split(',').map(|s| s.trim().to_string()).collect())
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
/// flags into `git diff` or `git rev-parse`.
pub fn validate_git_revision(rev: &str) -> Result<()> {
    if rev.is_empty() || rev.starts_with('-') {
        anyhow::bail!(
            "Invalid --git revision {:?}: revision must not be empty or start with '-'",
            rev
        );
    }
    Ok(())
}

/// Acquire diff text and snapshot blob digests, narrowed by `--files` (`files_filter`).
pub fn acquire_diff(
    repo: &Path,
    diff: Option<&Path>,
    git: Option<&str>,
    staged: bool,
    files_filter: Option<&HashSet<String>>,
) -> Result<AcquiredDiff> {
    let source = resolve_diff_source(repo, diff, git, staged)?;
    match source {
        DiffSource::Stdin => {
            acquire_diff_from_source(source, &mut std::io::stdin().lock(), files_filter)
        }
        _ => acquire_diff_from_source(source, &mut Cursor::new(&[]), files_filter),
    }
}

/// Testable core of [`acquire_diff`] taking an explicit `stdin` reader.
pub fn acquire_diff_from_source(
    source: DiffSource<'_>,
    stdin: &mut dyn Read,
    files_filter: Option<&HashSet<String>>,
) -> Result<AcquiredDiff> {
    match source {
        DiffSource::Stdin => {
            let mut buf = String::new();
            stdin
                .read_to_string(&mut buf)
                .context("Failed to read diff from stdin")?;
            if buf.trim().is_empty() {
                anyhow::bail!("Diff input from stdin is empty");
            }
            reject_combined_merge_diff(&buf)?;
            Ok(AcquiredDiff {
                diff_text: buf,
                expected_blob_sha256: None,
                snapshot_kind: None,
            })
        }
        DiffSource::File(path) => {
            let buf = fs::read_to_string(path)
                .with_context(|| format!("Failed to read diff: {:?}", path))?;
            reject_combined_merge_diff(&buf)?;
            Ok(AcquiredDiff {
                diff_text: buf,
                expected_blob_sha256: None,
                snapshot_kind: None,
            })
        }
        DiffSource::Git { repo, rev, staged } => {
            git_snapshot::acquire_git_diff(repo, rev, staged, files_filter)
        }
    }
}

/// Acquire the diff text from `--diff <PATH|->`, `--git [REV]`, or `--staged`.
pub fn read_diff_text(
    repo: &Path,
    diff: Option<&Path>,
    git: Option<&str>,
    staged: bool,
) -> Result<String> {
    Ok(acquire_diff(repo, diff, git, staged, None)?.diff_text)
}

/// Testable core of [`read_diff_text`] taking an explicit `stdin` reader.
pub fn read_diff_from_source(source: DiffSource<'_>, stdin: &mut dyn Read) -> Result<String> {
    Ok(acquire_diff_from_source(source, stdin, None)?.diff_text)
}

pub(super) fn reject_combined_merge_diff(diff_text: &str) -> Result<()> {
    if prism::diff::contains_combined_merge_diff(diff_text) {
        anyhow::bail!(
            "Combined merge diffs ('diff --cc' / '@@@') are not supported; generate a two-tree unified diff instead"
        );
    }
    Ok(())
}

/// Validate algorithm-specific required flags for a single-algorithm CLI run
/// before reading diff input, scanning the repository, or building the CPG.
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
#[path = "diff_source_tests.rs"]
mod tests;
