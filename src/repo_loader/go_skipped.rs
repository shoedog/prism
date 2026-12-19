//! Skipped `.go` files in the cache identity (go-calls slice 1, PR 1b; issue #1088, 6d.6).
//!
//! The Go directory inventory names the `.go` files the loader skipped, so adding or
//! removing one (for example a file over the size limit) changes what the index answers
//! while every loaded hash stays the same. One aggregate entry, `go-inventory:skipped`,
//! joins `LoadedRepo::manifest_hashes` (the cache topology), the way the C census entry
//! does: SHA-256 over the sorted path and reason of every skip record whose path ends in
//! `.go` and whose reason is one of six (`GoTestdata` is not one; the byte count of
//! `TooLarge` is left out). Absent when there is none, so other repositories keep their key.

use super::SkippedFile;
use std::collections::BTreeMap;
use std::path::Path;

/// The cache-identity key.
pub(crate) const KEY: &str = "go-inventory:skipped";

/// The skipped `.go` files the inventory names, `path -> reason`.
pub(crate) fn records(_skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    BTreeMap::new() // RED: PR 1b
}

/// The `go-inventory:skipped` entry of the cache topology (empty without such a file).
pub(crate) fn identity(_skipped: &[SkippedFile]) -> BTreeMap<String, String> {
    BTreeMap::new() // RED: PR 1b
}

/// The same entry recomputed from the disk, for a freshness probe to compare with the
/// loaded `LoadedRepo::manifest_hashes` entry. The size-limit and symlink records are
/// found again by a walk that enters the directories the loader enters (the freshness
/// listing never sees those files); the records that need a file's bytes (not UTF-8, a
/// parse failure, unreadable) are taken from the loaded `skipped`, since a change to them
/// already shows as a changed or new source file.
pub fn current_go_inventory_identity(
    _root: &Path,
    _skipped: &[SkippedFile],
) -> BTreeMap<String, String> {
    BTreeMap::new() // RED: PR 1b
}

#[cfg(test)]
#[path = "go_skipped_tests.rs"]
mod tests;
