//! A gitlink has no descendants in the containing tree. The walk has no Git modes, so
//! exclude both declared submodules and directories with local Git metadata. A populated
//! gitlink with neither signal is indistinguishable from an ordinary source directory.
use super::inventory::InventorySkip;
use crate::ast::ParsedFile;
use crate::repo_loader::SkipReason;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

/// A skipped directory covers all its descendants in Inventory::entry. Also remove those
/// files from the registration input, which does not resolve each handler as an import.
pub(super) fn exclude(
    root: &Path,
    files: &mut BTreeMap<String, ParsedFile>,
    skipped: &mut Vec<InventorySkip>,
) {
    let Some(mut excluded) = declared(root) else {
        files.clear();
        skipped.push(InventorySkip {
            path: ".".into(),
            reason: SkipReason::Unsupported,
            selected: false,
        });
        return;
    };
    let mut checked = BTreeSet::new();
    files.retain(|path, _| {
        for (end, _) in path.match_indices('/') {
            let directory = &path[..end];
            if excluded.contains(directory) {
                return false;
            }
            if checked.insert(directory.to_owned()) {
                let marker = fs::symlink_metadata(root.join(directory).join(".git"));
                if !matches!(marker, Err(e) if e.kind() == ErrorKind::NotFound) {
                    excluded.insert(directory.to_owned());
                    return false;
                }
            }
        }
        !excluded.contains(path)
    });
    skipped.extend(excluded.into_iter().map(|path| InventorySkip {
        path: format!("{path}/"),
        reason: SkipReason::Ignored,
        selected: false,
    }));
}

/// Absence supplies no additional exclusions. Anything except an entirely understood
/// regular file withholds the whole inventory. Never follow a manifest symlink: the file is
/// opened without following a link and judged through its descriptor, so a path swapped after
/// any earlier look cannot change what is read (#1079).
pub(super) fn declared(root: &Path) -> Option<BTreeSet<String>> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let file = match open_manifest(&root.join(".gitmodules")) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(BTreeSet::new()),
        Err(_) => return None,
    };
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > LIMIT {
        return None;
    }
    parse(&text)
}

/// Opens the manifest for reading without following a symbolic link at its last component
/// (`O_NOFOLLOW`; `O_NONBLOCK` so a named pipe cannot block the open). A link fails the open.
#[cfg(unix)]
pub(super) fn open_manifest(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

/// Without `O_NOFOLLOW` the link is refused by a path check and the handle is judged by the
/// caller's descriptor metadata.
#[cfg(not(unix))]
pub(super) fn open_manifest(path: &Path) -> std::io::Result<fs::File> {
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            "manifest is a symlink",
        ));
    }
    fs::File::open(path)
}

/// Closed subset of .gitmodules. One literal relative path per named section, with
/// optional URL. No include directives, escapes, continuations or partial results.
fn parse(text: &str) -> Option<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    let (mut in_section, mut needs_path) = (false, false);
    for line in text.lines() {
        if line.contains(['\\', '\r', '\0']) {
            return None;
        }
        let line = line.trim_matches([' ', '\t']);
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') {
            let name = line.strip_prefix("[submodule \"")?.strip_suffix("\"]")?;
            if needs_path || name.is_empty() || name.contains('"') {
                return None;
            }
            (in_section, needs_path) = (true, true);
            continue;
        }
        let (key, value) = line.split_once('=')?;
        let key = key.trim_end_matches([' ', '\t']);
        let value = value.trim_start_matches([' ', '\t']);
        if !in_section || value.is_empty() {
            return None;
        }
        if key.eq_ignore_ascii_case("url") && !value.contains('"') {
            continue;
        }
        if !needs_path || !key.eq_ignore_ascii_case("path") {
            return None;
        }
        let path = match value.strip_prefix('"') {
            Some(quoted) => quoted.strip_suffix('"')?,
            None => value,
        };
        if !path.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }) {
            return None;
        }
        paths.insert(path.to_owned());
        needs_path = false;
    }
    (!needs_path).then_some(paths)
}
