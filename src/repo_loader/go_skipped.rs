//! Skipped `.go` files in the cache identity (go-calls slice 1, PR 1b; issue #1088, 6d.6).
//!
//! The Go directory inventory names the `.go` files the loader skipped, so adding or
//! removing one (for example a file over the size limit) changes what the index answers
//! while every loaded hash stays the same. One aggregate entry, `go-inventory:skipped`,
//! joins `LoadedRepo::manifest_hashes` (the cache topology), the way the C census entry
//! does: SHA-256 over the sorted path and reason of every skip record whose path ends in
//! `.go` and whose reason is one of six (`GoTestdata` is not one; the byte count of
//! `TooLarge` is left out). Absent when there is none, so other repositories keep their key.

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

/// The skipped `.go` files the inventory names, `path -> reason`.
pub(crate) fn records(skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    skipped
        .iter()
        .filter(|skip| skip.path.ends_with(".go"))
        .filter_map(|skip| Some((skip.path.clone(), reason_name(&skip.reason)?.to_string())))
        .collect()
}

fn digest(records: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    if records.is_empty() {
        return BTreeMap::new();
    }
    let mut hasher = Sha256::new();
    for (path, reason) in records {
        hasher.update(path.as_bytes());
        hasher.update(b"\t");
        hasher.update(reason.as_bytes());
        hasher.update(b"\n");
    }
    BTreeMap::from([(KEY.to_string(), format!("{:x}", hasher.finalize()))])
}

/// The `go-inventory:skipped` entry of the cache topology (empty without such a file).
pub(crate) fn identity(skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    digest(&records(skipped))
}

/// The same entry recomputed from the disk, for a freshness probe to compare with the
/// loaded `LoadedRepo::manifest_hashes` entry. The size-limit and symlink records are
/// found again by a walk that enters the directories the loader enters (the freshness
/// listing never sees those files); the records that need a file's bytes (not UTF-8, a
/// parse failure, unreadable) are taken from the loaded `skipped`, since a change to them
/// already shows as a changed or new source file.
pub fn current_go_inventory_identity(
    root: &Path,
    skipped: &[SkippedFile],
) -> BTreeMap<String, String> {
    let mut current: BTreeMap<String, String> = records(skipped)
        .into_iter()
        .filter(|(_, reason)| reason != "too_large" && reason != "symlink")
        .collect();
    walk(root, root, &mut current);
    digest(&current)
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
            let relp = rel(root, &path);
            if relp.ends_with(".go") {
                out.insert(relp, "symlink".into());
            }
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
