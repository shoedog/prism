//! The loader's losses the Go import index reads (go-calls slice 1, PR 1b; issue #1088).
//!
//! A full repository load hands the Go import index every record of what it could not read
//! that could hide Go input: a symlink (it may be a directory the walk did not enter), an
//! unreadable entry, file or directory (the loader does not record whether it learnt the
//! entry's type, so any name counts), an unrepresentable path, a directory the walk skips by
//! name that Go would build (`node_modules`, `target`, and at the root `build` and `dist`),
//! and a regular file over the size limit, not UTF-8 or that failed to parse when it is named
//! `*.go`, `go.mod` or `go.work` (any case). Not losses:
//!
//! - a file over the size limit, not UTF-8 or that failed to parse under any other name: the
//!   loader gives those reasons only after `file_type()` reported neither a directory nor a
//!   symlink, so such a file (an image, a large data file) can hide neither a Go declaration
//!   nor a directory;
//! - `Unsupported`: the loader read the bytes of a regular file and found no supported
//!   language for its name (a `.go` name always has one), or read a manifest whole into the
//!   manifest snapshot;
//! - a record whose path holds a component Go never builds a package from (a name starting
//!   with `.` or `_`, `testdata`) or `vendor`, which the identity model leaves out (vendored
//!   code is never a repository package of its import path). This covers `GoTestdata`,
//!   `Hidden`, `.git` and `vendor`.
//!
//! The records reach the index through `ScopeGraphBuildInputs::go_inventory_losses`, which
//! only this full load sets (`Some`, empty when nothing was lost). They take no part in the
//! cache topology or in freshness: no rung reads the facts in PR 1b, so a stale fact is
//! harmless; slice 1c owns their freshness.

use super::{SkipReason, SkippedFile};
use std::collections::BTreeMap;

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

/// A component Go never builds a package from (`go help packages`: directories beginning
/// with `.` or `_` and `testdata` are ignored), or `vendor`, out of the identity model. `.`
/// alone is the repository root (an entry error there).
fn go_ignores(path: &str) -> bool {
    path.split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .any(|c| c.starts_with('.') || c.starts_with('_') || c == "testdata" || c == "vendor")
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

/// Every loss of a full load, `path -> reason` (the loader's path, `.` for an entry of the
/// root it could not read, a trailing `/` for a directory).
pub(crate) fn losses(skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    skipped
        .iter()
        .filter(|skip| !go_ignores(&skip.path))
        .filter(|skip| !type_known_regular_file(&skip.reason) || go_input_name(&skip.path))
        .filter_map(|skip| Some((skip.path.clone(), reason_name(&skip.reason)?.to_string())))
        .collect()
}

#[cfg(test)]
#[path = "go_inventory_tests.rs"]
mod tests;
