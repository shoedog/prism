//! Route obstructions that can affect a Python constructor proof without being parsed.

use crate::ast::ParsedFile;
use crate::languages::Language;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn is_import_file(name: &str) -> bool {
    [".py", ".pyc", ".so", ".pyd"]
        .iter()
        .any(|ext| name.ends_with(ext))
}

pub(super) fn add_cache_identity(
    hashes: &mut BTreeMap<String, String>,
    files: &BTreeMap<String, ParsedFile>,
    paths: Option<&BTreeSet<String>>,
) {
    const KEY: &str = "python-source-inventory";
    hashes.remove(KEY);
    if !files.values().any(|file| file.language == Language::Python) {
        return;
    }
    let Some(paths) = paths else {
        hashes.insert(KEY.into(), "listing-unavailable".into());
        return;
    };
    let mut unparsed = paths
        .iter()
        .filter(|path| !files.contains_key(*path))
        .peekable();
    if unparsed.peek().is_some() {
        let mut digest = Sha256::new();
        for path in unparsed {
            digest.update(path.as_bytes());
            digest.update([0]);
        }
        hashes.insert(KEY.into(), format!("{:x}", digest.finalize()));
    }
}
