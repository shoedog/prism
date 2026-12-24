//! Git revision resolution, `--full-index` diff execution, regular-file checks,
//! and streaming `git cat-file --batch` blob verification for [`super::acquire_diff`].

#[path = "git_blob_oid.rs"]
mod git_blob_oid;

use super::{reject_combined_merge_diff, validate_git_revision, AcquiredDiff, SnapshotKind};
use anyhow::{Context, Result};
use prism::diff::DiffInput;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path};
use std::process::{Command, Stdio};

enum GitDiffPlan {
    Worktree {
        base_commit: Option<String>,
    },
    Index {
        base_commit: Option<String>,
    },
    Range {
        left_sha: String,
        right_sha: String,
        raw_rev: String,
        target_label: String,
    },
    SymmetricMultiBase {
        raw_rev: String,
        target_label: String,
    },
}

pub(super) fn display_range_target(raw_rev: &str, right_sha: &str) -> String {
    if !raw_rev.contains('{') {
        if let Some((_, rhs)) = raw_rev.split_once("...") {
            return if rhs.is_empty() { "HEAD" } else { rhs }.to_owned();
        }
        if let Some((_, rhs)) = raw_rev.split_once("..") {
            return if rhs.is_empty() { "HEAD" } else { rhs }.to_owned();
        }
        if let Some(lhs) = raw_rev.strip_suffix("^!") {
            if !lhs.is_empty() {
                return lhs.to_owned();
            }
        }
        if let Some((lhs, n)) = raw_rev.rsplit_once("^-") {
            if !lhs.is_empty() && (n.is_empty() || n.bytes().all(|b| b.is_ascii_digit())) {
                return lhs.to_owned();
            }
        }
    }
    right_sha[..right_sha.len().min(12)].to_owned()
}

fn resolve_git_diff_plan(repo: &Path, rev: Option<&str>, staged: bool) -> Result<GitDiffPlan> {
    let Some(raw_rev) = rev else {
        return Ok(if staged {
            GitDiffPlan::Index { base_commit: None }
        } else {
            GitDiffPlan::Worktree { base_commit: None }
        });
    };
    validate_git_revision(raw_rev)?;

    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--revs-only", raw_rev, "--"])
        .output()
        .with_context(|| format!("Failed to execute git rev-parse in {:?}", repo))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            anyhow::bail!("git diff failed ({})", out.status);
        }
        anyhow::bail!("git diff failed ({}): {}", out.status, detail);
    }

    let text = String::from_utf8(out.stdout).context("git rev-parse output is not valid UTF-8")?;
    let mut pos = Vec::new();
    let mut neg = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(stripped) = line.strip_prefix('^') {
            neg.push(stripped.to_owned());
        } else {
            pos.push(line.to_owned());
        }
    }

    match (pos.len(), neg.len()) {
        (0, _) => anyhow::bail!(
            "git diff failed: revision {:?} does not resolve to a target commit",
            raw_rev
        ),
        (1, 0) => {
            let commit = pos.into_iter().next().unwrap();
            Ok(if staged {
                GitDiffPlan::Index {
                    base_commit: Some(commit),
                }
            } else {
                GitDiffPlan::Worktree {
                    base_commit: Some(commit),
                }
            })
        }
        (1, 1) => {
            if staged {
                anyhow::bail!(
                    "--staged cannot be combined with a commit range ('--git {}')",
                    raw_rev
                );
            }
            let right_sha = pos.into_iter().next().unwrap();
            let left_sha = neg.into_iter().next().unwrap();
            let target_label = display_range_target(raw_rev, &right_sha);
            Ok(GitDiffPlan::Range {
                left_sha,
                right_sha,
                raw_rev: raw_rev.to_owned(),
                target_label,
            })
        }
        (2, 0) if raw_rev.ends_with("^@") => {
            if staged {
                anyhow::bail!(
                    "--staged cannot be combined with a commit range ('--git {}')",
                    raw_rev
                );
            }
            let mut it = pos.into_iter();
            let left_sha = it.next().unwrap();
            let right_sha = it.next().unwrap();
            let target_label = display_range_target(raw_rev, &right_sha);
            Ok(GitDiffPlan::Range {
                left_sha,
                right_sha,
                raw_rev: raw_rev.to_owned(),
                target_label,
            })
        }
        (2, 0) => {
            // `A...B` across unrelated histories (or shallow history with no reachable merge-base)
            // emits `[B, A]` with zero negative commits; pass `raw_rev` through to `git diff` so
            // Git reports its native `no merge base` error rather than diffing `B -> A`.
            if staged {
                anyhow::bail!(
                    "--staged cannot be combined with a commit range ('--git {}')",
                    raw_rev
                );
            }
            let right_sha = pos.into_iter().next().unwrap();
            let target_label = display_range_target(raw_rev, &right_sha);
            Ok(GitDiffPlan::SymmetricMultiBase {
                raw_rev: raw_rev.to_owned(),
                target_label,
            })
        }
        (2, 1) => {
            // `git rev-parse --revs-only A...B` emits `B`, `A`, `^merge_base(A, B)`.
            if staged {
                anyhow::bail!(
                    "--staged cannot be combined with a commit range ('--git {}')",
                    raw_rev
                );
            }
            let right_sha = pos.into_iter().next().unwrap();
            let left_sha = neg.into_iter().next().unwrap();
            let target_label = display_range_target(raw_rev, &right_sha);
            Ok(GitDiffPlan::Range {
                left_sha,
                right_sha,
                raw_rev: raw_rev.to_owned(),
                target_label,
            })
        }
        (2, _) => {
            if staged {
                anyhow::bail!(
                    "--staged cannot be combined with a commit range ('--git {}')",
                    raw_rev
                );
            }
            let right_sha = pos.into_iter().next().unwrap();
            let target_label = display_range_target(raw_rev, &right_sha);
            Ok(GitDiffPlan::SymmetricMultiBase {
                raw_rev: raw_rev.to_owned(),
                target_label,
            })
        }
        _ => anyhow::bail!(
            "Combined merge diff '--git {}' is not supported; compare against a specific parent instead (for example '<merge>^1..<merge>' or '<merge>^-')",
            raw_rev
        ),
    }
}

pub(super) fn acquire_git_diff(
    repo: &Path,
    rev: Option<&str>,
    staged: bool,
    files_filter: Option<&HashSet<String>>,
) -> Result<AcquiredDiff> {
    let plan = resolve_git_diff_plan(repo, rev, staged)?;

    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotePath=false"])
        .arg("-C")
        .arg(repo)
        .args([
            "diff",
            "--full-index",
            "--relative",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]);

    let snapshot_kind = match &plan {
        GitDiffPlan::Worktree { base_commit } => {
            if let Some(c) = base_commit {
                cmd.arg(c);
            }
            SnapshotKind::Worktree
        }
        GitDiffPlan::Index { base_commit } => {
            cmd.arg("--cached");
            if let Some(c) = base_commit {
                cmd.arg(c);
            }
            SnapshotKind::Staged
        }
        GitDiffPlan::Range {
            left_sha,
            right_sha,
            raw_rev,
            target_label,
        } => {
            cmd.arg(left_sha).arg(right_sha);
            SnapshotKind::Range {
                raw_rev: raw_rev.clone(),
                target_label: target_label.clone(),
            }
        }
        GitDiffPlan::SymmetricMultiBase {
            raw_rev,
            target_label,
        } => {
            cmd.arg(raw_rev);
            SnapshotKind::Range {
                raw_rev: raw_rev.clone(),
                target_label: target_label.clone(),
            }
        }
    };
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
    reject_combined_merge_diff(&diff_text)?;

    let expected_blob_sha256 =
        verify_git_targets_against_disk(repo, &diff_text, files_filter, &snapshot_kind)?;

    Ok(AcquiredDiff {
        diff_text,
        expected_blob_sha256: Some(expected_blob_sha256),
        snapshot_kind: Some(snapshot_kind),
    })
}

enum DiskFileRead {
    Regular(Vec<u8>),
    Missing,
    NonRegular(String),
}

fn read_regular_worktree_bytes(repo: &Path, rel_path: &str) -> Result<DiskFileRead> {
    let rel = Path::new(rel_path);
    if rel_path.is_empty() || rel.is_absolute() {
        return Ok(DiskFileRead::NonRegular(format!(
            "diff path {:?} is not a safe repository-relative path",
            rel_path
        )));
    }
    let mut current = repo.to_path_buf();
    let mut comps = rel.components().peekable();
    while let Some(comp) = comps.next() {
        match comp {
            Component::CurDir => continue,
            Component::Normal(part) => current.push(part),
            _ => {
                return Ok(DiskFileRead::NonRegular(format!(
                    "diff path {:?} contains disallowed path traversal component",
                    rel_path
                )));
            }
        }
        let is_last = comps.peek().is_none();
        let meta = match fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(DiskFileRead::Missing),
            Err(e) => {
                return Err(e).with_context(|| format!("Failed to stat {:?}", current));
            }
        };
        if meta.file_type().is_symlink() {
            return Ok(DiskFileRead::NonRegular(format!(
                "{:?} is a symbolic link; only regular files are supported",
                rel_path
            )));
        }
        if !is_last && !meta.file_type().is_dir() {
            return Ok(DiskFileRead::NonRegular(format!(
                "parent component {:?} of {:?} is not a directory",
                current, rel_path
            )));
        }
        if is_last {
            if !meta.file_type().is_file() {
                return Ok(DiskFileRead::NonRegular(format!(
                    "{:?} is not a regular file",
                    rel_path
                )));
            }
            let mut file = match fs::File::open(&current) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(DiskFileRead::Missing);
                }
                Err(e) => return Err(e).with_context(|| format!("Failed to open {:?}", current)),
            };
            let fstat = file
                .metadata()
                .with_context(|| format!("Failed to stat open file {:?}", current))?;
            if !fstat.file_type().is_file() {
                return Ok(DiskFileRead::NonRegular(format!(
                    "{:?} is not a regular file",
                    rel_path
                )));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if (meta.dev(), meta.ino()) != (fstat.dev(), fstat.ino()) {
                    return Ok(DiskFileRead::NonRegular(format!(
                        "{:?} changed inode during verification",
                        rel_path
                    )));
                }
            }
            let mut bytes = Vec::with_capacity(fstat.len() as usize);
            file.read_to_end(&mut bytes)
                .with_context(|| format!("Failed to read {:?}", current))?;
            return Ok(DiskFileRead::Regular(bytes));
        }
    }
    Ok(DiskFileRead::Missing)
}

fn verify_git_targets_against_disk(
    repo: &Path,
    diff_text: &str,
    files_filter: Option<&HashSet<String>>,
    snapshot_kind: &SnapshotKind,
) -> Result<BTreeMap<String, [u8; 32]>> {
    if diff_text.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let parsed = DiffInput::parse_unified_diff(diff_text);
    let anchors = prism::diff::deletion_anchors(diff_text);
    let mut selected: BTreeSet<String> = parsed.files.into_iter().map(|f| f.file_path).collect();
    for path in anchors.into_keys() {
        selected.insert(path);
    }
    if let Some(filter) = files_filter {
        selected.retain(|p| filter.contains(p));
    }
    if selected.is_empty() {
        return Ok(BTreeMap::new());
    }

    let patch_targets = prism::diff::git_patch_targets(diff_text);
    let mut oid_queries: Vec<(String, String)> = Vec::with_capacity(selected.len());
    for path in &selected {
        let target = patch_targets.get(path.as_str()).with_context(|| {
            format!(
                "git diff snapshot verification failed: missing patch metadata for {:?}",
                path
            )
        })?;
        match target.mode.as_deref() {
            Some("100644" | "100755") => {}
            Some(other) => anyhow::bail!(
                "Cannot analyze diff for {:?}: target in Git diff has non-regular file mode {:?} (symlinks and submodules are not supported)",
                path,
                other
            ),
            None => anyhow::bail!(
                "git diff snapshot verification failed: missing destination file mode for {:?}",
                path
            ),
        }
        let oid = target.oid.as_deref().unwrap_or("");
        if oid.is_empty()
            || oid.bytes().all(|b| b == b'0')
            || !oid.bytes().all(|b| b.is_ascii_hexdigit())
        {
            anyhow::bail!(
                "git diff snapshot verification failed: invalid target blob OID {:?} for {:?}",
                oid,
                path
            );
        }
        oid_queries.push((path.clone(), oid.to_owned()));
    }

    let mut digests = BTreeMap::new();
    if matches!(snapshot_kind, SnapshotKind::Worktree) {
        let mut mismatched = Vec::new();
        for (path, expected_oid) in &oid_queries {
            match read_regular_worktree_bytes(repo, path)? {
                DiskFileRead::Regular(bytes) => {
                    if !git_blob_oid::matches_git_blob_oid(&bytes, expected_oid) {
                        mismatched.push(path.as_str());
                    } else {
                        digests.insert(path.clone(), Sha256::digest(&bytes).into());
                    }
                }
                DiskFileRead::Missing => mismatched.push(path.as_str()),
                DiskFileRead::NonRegular(reason) => {
                    anyhow::bail!("Cannot analyze diff: {}", reason);
                }
            }
        }
        if !mismatched.is_empty() {
            return bail_snapshot_mismatch(snapshot_kind, &mismatched);
        }
        return Ok(digests);
    }

    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Failed to spawn git cat-file --batch in {:?}", repo))?;

    let mut child_stdin = child.stdin.take().context("missing cat-file stdin")?;
    let child_stdout = child.stdout.take().context("missing cat-file stdout")?;

    let mut mismatched: Vec<String> = Vec::new();
    let queries_ref = oid_queries.as_slice();
    let stream_res: Result<()> = std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> std::io::Result<()> {
            let mut buf = std::io::BufWriter::new(&mut child_stdin);
            for (_, oid) in queries_ref {
                writeln!(buf, "{oid}")?;
            }
            buf.flush()?;
            drop(buf);
            drop(child_stdin);
            Ok(())
        });

        let read_res: Result<()> = (|| {
            let mut reader = BufReader::new(child_stdout);
            let mut header = String::new();
            for (path, expected_oid) in queries_ref {
                header.clear();
                let n = reader
                    .read_line(&mut header)
                    .context("Failed reading git cat-file --batch header")?;
                if n == 0 {
                    anyhow::bail!(
                        "git cat-file --batch terminated unexpectedly while reading {:?}",
                        path
                    );
                }
                let trimmed = header.trim_end_matches(&['\r', '\n'][..]);
                let mut parts = trimmed.split_whitespace();
                let got_oid = parts.next().unwrap_or("");
                let kind = parts.next().unwrap_or("");
                let size_str = parts.next().unwrap_or("");
                if kind != "blob" || parts.next().is_some() {
                    anyhow::bail!(
                        "git cat-file --batch returned unexpected header {:?} for {:?} (expected blob {})",
                        trimmed,
                        path,
                        expected_oid
                    );
                }
                let size: usize = size_str.parse().with_context(|| {
                    format!("invalid blob size {:?} from git cat-file --batch", size_str)
                })?;
                let mut blob = vec![0u8; size];
                reader
                    .read_exact(&mut blob)
                    .with_context(|| format!("Failed reading blob bytes for {:?}", path))?;
                let mut lf = [0u8; 1];
                reader
                    .read_exact(&mut lf)
                    .context("Failed reading trailing newline from git cat-file --batch")?;
                if lf[0] != b'\n' {
                    anyhow::bail!("git cat-file --batch framing error after {:?}", path);
                }
                let _ = got_oid;

                match read_regular_worktree_bytes(repo, path)? {
                    DiskFileRead::Regular(disk_bytes) => {
                        if disk_bytes != blob {
                            mismatched.push(path.clone());
                        } else {
                            digests.insert(path.clone(), Sha256::digest(&blob).into());
                        }
                    }
                    DiskFileRead::Missing => mismatched.push(path.clone()),
                    DiskFileRead::NonRegular(reason) => {
                        anyhow::bail!("Cannot analyze diff: {}", reason);
                    }
                }
            }
            Ok(())
        })();

        let write_res = writer
            .join()
            .map_err(|_| anyhow::anyhow!("git cat-file --batch writer thread panicked"))?;
        read_res?;
        write_res.context("Failed writing OIDs to git cat-file --batch")?;
        Ok(())
    });

    let output = child
        .wait_with_output()
        .context("Failed waiting on git cat-file --batch")?;
    stream_res?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "git cat-file --batch failed ({}): {}",
            output.status,
            stderr.trim()
        );
    }

    if !mismatched.is_empty() {
        let refs: Vec<&str> = mismatched.iter().map(String::as_str).collect();
        return bail_snapshot_mismatch(snapshot_kind, &refs);
    }
    Ok(digests)
}

pub(super) fn bail_snapshot_mismatch<T>(kind: &SnapshotKind, paths: &[&str]) -> Result<T> {
    let sample = paths.iter().copied().take(3).collect::<Vec<_>>().join(", ");
    match kind {
        SnapshotKind::Staged => anyhow::bail!(
            "Cannot analyze --staged diff because staged file(s) ({sample}) also have unstaged working-tree edits; source analysis reads files from --repo on disk (stage or stash unstaged edits to those files first)"
        ),
        SnapshotKind::Range {
            raw_rev,
            target_label,
        } => anyhow::bail!(
            "Cannot analyze '--git {raw_rev}' because working-tree file(s) ({sample}) differ from target revision {target_label:?}; source analysis reads files from --repo on disk (checkout {target_label:?} or clean working-tree edits first)"
        ),
        SnapshotKind::Worktree => anyhow::bail!(
            "Cannot analyze --git diff because working-tree file(s) ({sample}) changed on disk while loading sources; re-run prism on a stable working tree"
        ),
    }
}
