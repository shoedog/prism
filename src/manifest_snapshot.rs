use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const SYMLINK_REFUSED: &str = "symlink_refused";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ManifestSnapshotEntry {
    Regular { bytes: Vec<u8>, hash: String },
    SymlinkRefused,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ManifestSnapshot {
    entries: BTreeMap<String, ManifestSnapshotEntry>,
    /// Manifests the walk saw and could not read. They are no entries (every other reader
    /// treats them as absent, as before); the Go import index needs them (#1088).
    #[serde(default)]
    unread: BTreeSet<String>,
}

impl ManifestSnapshot {
    pub(crate) fn insert_regular(&mut self, path: String, bytes: Vec<u8>) {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        self.entries.insert(
            path,
            ManifestSnapshotEntry::Regular {
                bytes,
                hash: format!("{:x}", hasher.finalize()),
            },
        );
    }

    pub(crate) fn insert_symlink_refused(&mut self, path: String) {
        self.entries
            .insert(path, ManifestSnapshotEntry::SymlinkRefused);
    }

    pub(crate) fn insert_unread(&mut self, path: String) {
        self.unread.insert(path);
    }

    pub(crate) fn unread(&self) -> &BTreeSet<String> {
        &self.unread
    }

    pub(crate) fn get(&self, path: &str) -> Option<&ManifestSnapshotEntry> {
        self.entries.get(path)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &ManifestSnapshotEntry)> {
        self.entries.iter()
    }

    pub fn topology_hashes(&self) -> BTreeMap<String, String> {
        self.entries
            .iter()
            .map(|(path, entry)| {
                let value = match entry {
                    ManifestSnapshotEntry::Regular { hash, .. } => hash.clone(),
                    ManifestSnapshotEntry::SymlinkRefused => SYMLINK_REFUSED.to_string(),
                };
                (path.clone(), value)
            })
            .collect()
    }
}
