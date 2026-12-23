//! The manifest walk of the builds that load no whole tree (review, the freshness replay).
//!
//! It collects the manifests, and it records what it did not enter or read with the records
//! `walk` makes for the same entries, so `go_inventory` classifies both alike and a review
//! never knows less of a refusal than a full load (#1088). Two differences: no file but a
//! manifest is opened, so a refusal by content (not UTF-8, too many parse errors, no read
//! permission) is not here, and only refusals that can hide Go input matter to the reader,
//! so other files are not even stat'ed.

use super::go_inventory::GoHides;
use super::{is_manifest_name, rel, skip_dir, source_files, SkipReason, SkippedFile};
use crate::manifest_snapshot::ManifestSnapshot;
use std::path::Path;

/// What one walk saw.
#[derive(Default)]
pub(super) struct Walked {
    pub(super) snapshot: ManifestSnapshot,
    pub(super) refused: Vec<SkippedFile>,
    /// Entries whose key is not their own spelling, as `walk` spells them.
    pub(super) lossy_paths: Vec<String>,
    /// The caller has Go files: the sizes of `*.go` files are read.
    go: bool,
}

impl Walked {
    pub(super) fn of(root: &Path, go: bool) -> Self {
        let mut out = Self {
            go,
            ..Self::default()
        };
        if out.directory(root, root).is_err() {
            out.refuse(".".into(), SkipReason::Unreadable);
        }
        out
    }

    fn refuse(&mut self, path: String, reason: SkipReason) {
        self.refused.push(SkippedFile { path, reason });
    }

    fn directory(&mut self, root: &Path, dir: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let key = rel(root, &path);
            if let Err(native) = source_files::source_key(dir, &path) {
                self.lossy_paths.push(native);
            }
            let Ok(kind) = entry.file_type() else {
                self.refuse(key, SkipReason::Unreadable);
                continue;
            };
            if skip_dir(&name, dir == root) && !kind.is_file() {
                self.refuse(format!("{key}/"), SkipReason::Ignored);
            } else if kind.is_symlink() {
                if is_manifest_name(&name) {
                    self.snapshot.insert_symlink_refused(key.clone());
                }
                self.refuse(key, SkipReason::Symlink);
            } else if kind.is_dir() {
                if !name.starts_with('.') && self.directory(root, &path).is_err() {
                    self.refuse(format!("{key}/"), SkipReason::Unreadable);
                }
            } else if is_manifest_name(&name) {
                match std::fs::read(&path) {
                    Ok(bytes) => self.snapshot.insert_regular(key, bytes),
                    Err(_) => {
                        self.snapshot.insert_unread(key.clone());
                        self.refuse(key, SkipReason::Unreadable);
                    }
                }
            } else if self.go && GoHides::file_named(&key) != GoHides::default() {
                let bytes = entry.metadata().map_or(u64::MAX, |meta| meta.len());
                if bytes > super::MAX_FILE_BYTES {
                    self.refuse(key, SkipReason::TooLarge { bytes });
                }
            }
        }
        Ok(())
    }
}
