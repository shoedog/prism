//! Skipped Go inventory inputs in the cache identity (go-calls slice 1, PR 1b; issue #1088,
//! 6d.6).
//!
//! The Go directory inventory names the `.go` files the loader skipped, the `go.mod` files it
//! could not read and the directories it could not list, so adding, removing or changing one
//! changes what the index answers while every loaded hash stays the same. One aggregate entry,
//! `go-inventory:skipped`, joins `LoadedRepo::manifest_hashes` (the cache topology), the way
//! the C census entry does: SHA-256 over the sorted path, reason and current content identity
//! of every record (`GoTestdata` is not one; the byte count of `TooLarge` is left out). The
//! content identity of a `.go` file skipped for its bytes (not UTF-8, a parse failure,
//! unreadable) is the SHA-256 of the bytes on disk (`-` when they cannot be read), so a file
//! rewritten in place, readable or not, changes the entry. Absent when there is no record, so
//! other repositories keep their key.

use super::{is_manifest_name, rel, skip_dir, SkipReason, SkippedFile, MAX_FILE_BYTES};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// The cache-identity key.
pub(crate) const KEY: &str = "go-inventory:skipped";

fn reason_name(reason: &SkipReason) -> Option<&'static str> {
    Some(match reason {
        SkipReason::TooLarge { .. } => "too_large",
        SkipReason::Unreadable => "unreadable",
        SkipReason::NotUtf8 => "not_utf8",
        SkipReason::Symlink => "symlink",
        SkipReason::ParseFailed => "parse_failed",
        SkipReason::UnrepresentablePath => "unrepresentable_path",
        _ => return None,
    })
}

/// The skip records the inventory names, `path -> reason`: `.go` files (six reasons), a
/// `go.mod` the loader could not read or refused as a symlink, an unreadable directory
/// (path ending in `/`), and any other symlink or entry whose type or metadata it could not
/// read (each may be a directory it did not enter).
pub(crate) fn records(skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    skipped
        .iter()
        .filter_map(|skip| {
            let reason = if skip.path.ends_with(".go") {
                reason_name(&skip.reason)?
            } else if is_go_mod(&skip.path) {
                match skip.reason {
                    SkipReason::Unreadable => "unreadable",
                    SkipReason::Symlink => "symlink",
                    _ => return None,
                }
            } else if skip.path.ends_with('/') && skip.reason == SkipReason::Unreadable {
                "unreadable"
            } else if is_manifest_name(skip.path.rsplit('/').next().unwrap_or_default()) {
                // `Cargo.toml` and `go.work` are no directories and name no Go package.
                return None;
            } else {
                // Any other entry the loader did not enter that may be a directory: a symlink,
                // or one whose file type or metadata it could not read.
                match skip.reason {
                    SkipReason::Symlink => "symlink",
                    SkipReason::Unreadable => "unreadable",
                    _ => return None,
                }
            };
            Some((skip.path.clone(), reason.to_string()))
        })
        .collect()
}

fn is_go_mod(path: &str) -> bool {
    path == "go.mod" || path.ends_with("/go.mod")
}

/// A `.go` record whose reason depends on the file's bytes.
fn byte_dependent(path: &str, reason: &str) -> bool {
    path.ends_with(".go") && matches!(reason, "not_utf8" | "parse_failed" | "unreadable")
}

/// The content identity of a record on disk now: the SHA-256 of a byte-dependent `.go` file
/// (`-` when it cannot be read), empty for every other record.
fn content(root: &Path, path: &str, reason: &str) -> String {
    if !byte_dependent(path, reason) {
        return String::new();
    }
    match std::fs::read(root.join(path)) {
        Ok(bytes) => format!("{:x}", Sha256::digest(bytes)),
        Err(_) => "-".to_string(),
    }
}

fn digest(root: &Path, records: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    if records.is_empty() {
        return BTreeMap::new();
    }
    let mut hasher = Sha256::new();
    for (path, reason) in records {
        hasher.update(path.as_bytes());
        hasher.update(b"\t");
        hasher.update(reason.as_bytes());
        hasher.update(b"\t");
        hasher.update(content(root, path, reason).as_bytes());
        hasher.update(b"\n");
    }
    BTreeMap::from([(KEY.to_string(), format!("{:x}", hasher.finalize()))])
}

/// The `go-inventory:skipped` entry of the cache topology (empty without a record).
pub(crate) fn identity(root: &Path, skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    digest(root, &records(skipped))
}

/// The skipped `.go` files a freshness probe stamps, so a later change to one (an oversize
/// file shrunk, a file made readable) is seen after the probe is built: every `.go` record
/// but a symlink (the loader refuses a link whatever its target holds).
pub fn go_inventory_stamped_paths(skipped: &[SkippedFile]) -> Vec<String> {
    records(skipped)
        .into_iter()
        .filter(|(path, reason)| path.ends_with(".go") && reason != "symlink")
        .map(|(path, _)| path)
        .collect()
}

/// The same entry recomputed from the disk, for a freshness probe to compare with the
/// loaded `LoadedRepo::manifest_hashes` entry. The size-limit `.go` records and every
/// symlink record but a `go.mod` are found again by a walk that enters the directories the loader enters (the freshness
/// listing never sees those files); every other record is taken from the loaded `skipped`
/// with its content identity read again from disk, so a byte-dependent skip whose file
/// changed (for example became valid Go) is seen; a `go.mod` or directory that became
/// readable shows in the manifest snapshot or the source listing.
pub fn current_go_inventory_identity(
    root: &Path,
    skipped: &[SkippedFile],
) -> BTreeMap<String, String> {
    let mut current: BTreeMap<String, String> = records(skipped)
        .into_iter()
        .filter(|(path, reason)| {
            !((path.ends_with(".go") && reason == "too_large")
                || (reason == "symlink" && !is_go_mod(path)))
        })
        .collect();
    walk(root, root, &mut current);
    digest(root, &current)
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        if skip_dir(&name, dir == root) && (file_type.is_dir() || file_type.is_symlink()) {
            continue;
        }
        if is_manifest_name(&name) {
            continue;
        }
        let path = entry.path();
        if file_type.is_symlink() {
            out.insert(rel(root, &path), "symlink".into());
            continue;
        }
        if file_type.is_dir() {
            if !name.starts_with('.') {
                walk(root, &path, out);
            }
            continue;
        }
        if !name.ends_with(".go") {
            continue;
        }
        if entry
            .metadata()
            .is_ok_and(|meta| meta.len() > MAX_FILE_BYTES)
        {
            out.insert(rel(root, &path), "too_large".into());
        }
    }
}

#[cfg(test)]
#[path = "go_skipped_tests.rs"]
mod tests;
