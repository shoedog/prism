//! What a full repository load tells the Go import index (go-calls slice 1, PR 1b; issue
//! #1088): the load's identity, what it could not read, and the paths whose spelling it could
//! not keep.
//!
//! `losses` holds every record of what the loader could not read that could hide Go input: a
//! symlink (it may be a directory the walk did not enter), an unreadable entry, file or
//! directory (the loader does not record whether it learnt the entry's type, so any name
//! counts), an unrepresentable path, a directory the walk skips by name (`node_modules`,
//! `target`, `vendor`, `.git`, and at the root `build` and `dist`), and a regular file over
//! the size limit, not UTF-8 or that failed to parse when it is named `*.go`, `go.mod` or
//! `go.work` (any case). Not losses:
//!
//! - a file over the size limit, not UTF-8 or that failed to parse under any other name: the
//!   loader gives those reasons only after `file_type()` reported neither a directory nor a
//!   symlink, so such a file (an image, a large data file) can hide neither a Go declaration
//!   nor a directory;
//! - `Unsupported`: the loader read the bytes of a regular file and found no supported
//!   language for its name (a `.go` name always has one), or read a manifest whole into the
//!   manifest snapshot;
//! - `Hidden` and `GoTestdata`: only an import path with a segment that starts with `.` or is
//!   `testdata` names such a place, and those paths have no class
//!   (`import_index::plain_import_path`). The index drops the other losses below such a
//!   segment itself, because it knows the module boundaries.
//!
//! `lossy_paths` holds every entry the walk saw whose repository path is not its own spelling
//! (a literal backslash, a name that is not UTF-8): it can stand for another directory or
//! overwrite another file.
//!
//! The record reaches the index through `ScopeGraphBuildInputs::go_inventory`, which only this
//! full load sets, and the load stamps the same `LoadId` on every file it parsed, so the index
//! can refuse files and records of different loads. It takes no part in the cache topology or
//! in freshness: no rung reads the facts in PR 1b, so a stale fact is harmless; slice 1c owns
//! their freshness.

use super::{SkipReason, SkippedFile};
use crate::ast::ParsedFile;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// The identity of one repository load within this process. Never serialized: a value read
/// back from disk belongs to no load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoadId(u64);

impl LoadId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// The loader's record for the Go import index (see the module doc). Only the full loader
/// makes one.
#[derive(Debug, Clone)]
pub struct GoInventory {
    load: LoadId,
    /// `path -> reason`: the loader's path, `.` for an entry of the root it could not read, a
    /// trailing `/` for a directory.
    losses: BTreeMap<String, String>,
    lossy_paths: Vec<String>,
}

impl GoInventory {
    /// The record of one full load over `files`, which it stamps as that load's.
    pub(super) fn of_load(
        files: &mut BTreeMap<String, ParsedFile>,
        skipped: &[SkippedFile],
        lossy_paths: Vec<String>,
    ) -> Self {
        let load = LoadId::next();
        for parsed in files.values_mut() {
            parsed.stamp_load(load);
        }
        Self {
            load,
            losses: losses(skipped),
            lossy_paths,
        }
    }

    /// Whether every file of `files` was parsed by this record's load.
    pub(crate) fn is_of(&self, files: &BTreeMap<String, ParsedFile>) -> bool {
        files.values().all(|f| f.load() == Some(self.load))
    }

    pub(crate) fn losses(&self) -> &BTreeMap<String, String> {
        &self.losses
    }

    pub(crate) fn lossy_paths(&self) -> &[String] {
        &self.lossy_paths
    }

    /// Adds loader records to a real load's (tests: entry errors no fixture can produce).
    #[cfg(test)]
    pub(crate) fn add_skipped(&mut self, skipped: &[SkippedFile]) {
        self.losses.extend(losses(skipped));
    }
}

fn reason_name(reason: &SkipReason) -> Option<&'static str> {
    Some(match reason {
        SkipReason::Unsupported | SkipReason::Hidden | SkipReason::GoTestdata => return None,
        SkipReason::Ignored => "ignored",
        SkipReason::Symlink => "symlink",
        SkipReason::TooLarge { .. } => "too_large",
        SkipReason::Unreadable => "unreadable",
        SkipReason::NotUtf8 => "not_utf8",
        SkipReason::UnrepresentablePath => "unrepresentable_path",
        SkipReason::ParseFailed => "parse_failed",
    })
}

/// A name of Go input: `*.go`, `go.mod` or `go.work`, in any case.
fn go_input_name(path: &str) -> bool {
    let base = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    base.ends_with(".go") || base == "go.mod" || base == "go.work"
}

/// A record of a regular file whose type the loader knew (it gives these reasons only after
/// `file_type()` reported neither a directory nor a symlink).
fn type_known_regular_file(reason: &SkipReason) -> bool {
    matches!(
        reason,
        SkipReason::TooLarge { .. } | SkipReason::NotUtf8 | SkipReason::ParseFailed
    )
}

fn losses(skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    skipped
        .iter()
        .filter(|skip| !type_known_regular_file(&skip.reason) || go_input_name(&skip.path))
        .filter_map(|skip| Some((skip.path.clone(), reason_name(&skip.reason)?.to_string())))
        .collect()
}

/// RED STUB
#[cfg(test)]
pub(crate) fn current_go_inventory_identity(
    _: &crate::repo_loader::LoadedRepo,
) -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[cfg(test)]
#[path = "go_inventory_tests.rs"]
mod tests;
