//! What a full repository load tells the Go import index (go-calls slice 1; issue #1088): the
//! load's identity, the files it parsed, what it could not read, and the paths whose spelling
//! it could not keep.
//!
//! `losses` holds every input the load did not read that could hide Go input, with what each
//! can hide (`GoHides`), and nothing when the load parsed no Go file (no Go site reads it):
//!
//! - a regular file the loader refused (over the size limit, not UTF-8, unreadable, failed to
//!   parse) and a symlink to a file are judged by their own name: `*.go` hides declarations of
//!   its own directory (a `_test.go` one only from that directory's `_test.go` callers),
//!   `go.mod` and `go.work` whatever they could set, any other name nothing;
//! - a symlink to a directory, and a directory the walk could not read or skips by name
//!   (`node_modules`, `target`, `vendor`, `.git`), hide the directories at and below their own
//!   path;
//! - an entry whose type cannot be read (a dangling link) could be either: both;
//! - `build` and `dist` at the root, which the walk skips by name too, are read for the names
//!   of Go input (`skipped_tree`): each directory below them that holds a `.go` file is a
//!   loss of that directory, a `go.mod` a loss of the paths its module line sets.
//!
//! Not losses: `Unsupported` (the loader read the bytes of a regular file of another name, or
//! a manifest whole into the snapshot), `Hidden` and `GoTestdata` (only an import path with a
//! segment that starts with `.` or is `testdata` names such a place, and those paths have no
//! class, `import_index::plain_import_path`). The index drops the other losses below such a
//! segment itself, because it knows the module boundaries.
//!
//! `lossy_paths` holds every entry the walk saw whose repository path is not its own spelling
//! (a literal backslash, a name that is not UTF-8): it can stand for another directory or
//! overwrite another file.
//!
//! The record reaches the index through `ScopeGraphBuildInputs::go_inventory`, which only this
//! full load sets, and the load stamps the same `LoadId` on every file it parsed, so the index
//! can refuse files and records of different loads. Resolution reads the losses, so they join
//! the cache topology (`LoadedRepo::manifest_hashes`) as one `go-inventory:` entry, absent
//! when there is none; `current_go_inventory_identity` recomputes it for a freshness probe.

use super::{LoadedRepo, SkipReason, SkippedFile};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::module_path_of_go_mod;
use crate::languages::Language;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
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

/// What an unread input can hide. The default hides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GoHides {
    /// Directories at and below the input's own path.
    pub(crate) tree: bool,
    /// Declarations of the input's directory: `Some(true)` for a `_test.go` name.
    pub(crate) file: Option<bool>,
    /// Whatever a `go.work`, or an entry whose path has no spelling, could set: every import
    /// path of its module root. (A lost `go.mod` is read by its name in the index.)
    pub(crate) manifest: bool,
    /// The import paths at and below the module path of a `go.mod` the walk did not enter.
    pub(crate) module: Option<String>,
}

impl GoHides {
    fn tree() -> Self {
        Self {
            tree: true,
            ..Self::default()
        }
    }

    /// A file the load did not read, by its name (Go's own suffix test, in any case).
    pub(crate) fn file_named(path: &str) -> Self {
        let base = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        Self {
            file: base.ends_with(".go").then(|| base.ends_with("_test.go")),
            manifest: base == "go.mod" || base == "go.work",
            ..Self::default()
        }
    }

    fn unknown_type(path: &str) -> Self {
        Self {
            tree: true,
            ..Self::file_named(path)
        }
    }
}

/// One input the load did not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoLoss {
    /// The loader's reason (`symlink`, `unreadable`, `too_large`, ...).
    pub(crate) reason: &'static str,
    pub(crate) hides: GoHides,
}

/// The loader's record for the Go import index (see the module doc). Only the full loader
/// makes one.
#[derive(Debug, Clone)]
pub struct GoInventory {
    load: LoadId,
    /// The paths of the load's file map.
    loaded: BTreeSet<String>,
    /// By the loader's path: `.` for an entry of the root it could not read, a trailing `/`
    /// for a directory.
    losses: BTreeMap<String, GoLoss>,
    lossy_paths: Vec<String>,
}

impl GoInventory {
    /// The record of one full load of `root` into `files`, which it stamps as that load's.
    pub(super) fn of_load(
        root: &Path,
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
            loaded: files.keys().cloned().collect(),
            losses: losses(root, files, skipped),
            lossy_paths,
        }
    }

    /// Whether `files` is this record's load: the same paths, every file parsed by that load.
    pub(crate) fn is_of(&self, files: &BTreeMap<String, ParsedFile>) -> bool {
        self.loaded.iter().eq(files.keys()) && files.values().all(|f| f.load() == Some(self.load))
    }

    pub(crate) fn losses(&self) -> &BTreeMap<String, GoLoss> {
        &self.losses
    }

    pub(crate) fn lossy_paths(&self) -> &[String] {
        &self.lossy_paths
    }

    /// The cache-topology entry of this record over `files`.
    pub(super) fn identity(
        &self,
        files: &BTreeMap<String, ParsedFile>,
    ) -> BTreeMap<String, String> {
        identity(files, &self.losses, &self.lossy_paths)
    }

    /// Adds loader records to a real load's (tests: entry errors no fixture can produce).
    #[cfg(test)]
    pub(crate) fn add_skipped(
        &mut self,
        root: &Path,
        files: &BTreeMap<String, ParsedFile>,
        skipped: &[SkippedFile],
    ) {
        self.losses.extend(losses(root, files, skipped));
    }
}

/// The `go-inventory:` entry of `LoadedRepo::manifest_hashes` recomputed from the disk: the
/// links (with their target types), the files over the size limit and the skipped directories
/// of today, and the files the load could not decode or parse (a freshness probe compares
/// their bytes itself). Empty without losses and for a repository without parsed Go files,
/// which is not read at all.
pub fn current_go_inventory_identity(repo: &LoadedRepo) -> BTreeMap<String, String> {
    let lossy = repo
        .scope_graph_inputs
        .as_ref()
        .and_then(|inputs| inputs.go_inventory.as_ref())
        .map_or(&[][..], |inventory| inventory.lossy_paths());
    if !has_go(&repo.files) {
        return BTreeMap::new();
    }
    let listed = |reason: &SkipReason| {
        use SkipReason::{Ignored, Symlink, TooLarge};
        matches!(reason, Symlink | TooLarge { .. } | Ignored)
    };
    let mut skipped = repo.skipped.clone();
    skipped.retain(|skip| !listed(&skip.reason));
    refused_entries(&repo.root, &repo.root, &mut skipped);
    let losses = losses(&repo.root, &repo.files, &skipped);
    identity(&repo.files, &losses, lossy)
}

/// The entries `walk` refuses by their type, name or size that can be a loss. A directory
/// that cannot be listed is the load's own `Unreadable` record.
fn refused_entries(root: &Path, dir: &Path, out: &mut Vec<SkippedFile>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = super::rel(root, &entry.path());
        let mut push = |path, reason| out.push(SkippedFile { path, reason });
        if super::skip_dir(&name, dir == root) && !kind.is_file() {
            push(format!("{path}/"), SkipReason::Ignored);
        } else if kind.is_symlink() {
            push(path, SkipReason::Symlink);
        } else if kind.is_dir() {
            if !name.starts_with('.') {
                refused_entries(root, &entry.path(), out);
            }
        } else if GoHides::file_named(&path).file.is_some() {
            let bytes = entry.metadata().map_or(0, |meta| meta.len());
            if bytes > super::MAX_FILE_BYTES {
                push(path, SkipReason::TooLarge { bytes });
            }
        }
    }
}

/// The directories below the root's skipped `build` and `dist` that the inventory read, for a
/// freshness probe to track (a `.go` file created below one changes the inventory).
pub fn go_inventory_directories(repo: &LoadedRepo) -> Vec<String> {
    if !has_go(&repo.files) {
        return Vec::new();
    }
    let mut dirs = Vec::new();
    for skip in repo.skipped.iter().filter(|s| read_by_name(s)) {
        let mut found = BTreeMap::new();
        skipped_tree(&repo.root, &skip.path, &mut found, &mut dirs);
    }
    dirs
}

fn identity(
    files: &BTreeMap<String, ParsedFile>,
    losses: &BTreeMap<String, GoLoss>,
    lossy_paths: &[String],
) -> BTreeMap<String, String> {
    if !has_go(files) || (losses.is_empty() && lossy_paths.is_empty()) {
        return BTreeMap::new();
    }
    let mut lossy: Vec<&String> = lossy_paths.iter().collect();
    lossy.sort();
    let mut hasher = Sha256::new();
    hasher.update(format!("{losses:?}{lossy:?}").as_bytes());
    BTreeMap::from([(
        "go-inventory:aggregate".to_string(),
        format!("{:x}", hasher.finalize()),
    )])
}

fn has_go(files: &BTreeMap<String, ParsedFile>) -> bool {
    files.values().any(|f| f.language == Language::Go)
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

/// A directory the walk skips by its name at the root only: its contents are the
/// repository's own (`build`, `dist`), so they are read for Go input.
fn read_by_name(skip: &SkippedFile) -> bool {
    skip.reason == SkipReason::Ignored
        && super::ROOT_ONLY_SKIP_DIRS.contains(&skip.path.trim_end_matches('/'))
}

fn losses(
    root: &Path,
    files: &BTreeMap<String, ParsedFile>,
    skipped: &[SkippedFile],
) -> BTreeMap<String, GoLoss> {
    let mut out = BTreeMap::new();
    if !has_go(files) {
        return out;
    }
    for skip in skipped {
        let Some(reason) = reason_name(&skip.reason) else {
            continue;
        };
        if read_by_name(skip) {
            skipped_tree(root, &skip.path, &mut out, &mut Vec::new());
            continue;
        }
        let hides = match &skip.reason {
            // The loader gives these reasons to regular files only.
            SkipReason::TooLarge { .. } | SkipReason::NotUtf8 | SkipReason::ParseFailed => {
                GoHides::file_named(&skip.path)
            }
            SkipReason::Ignored => GoHides::tree(),
            SkipReason::UnrepresentablePath => GoHides {
                manifest: true,
                ..GoHides::default()
            },
            _ if skip.path.ends_with('/') || skip.path == "." => GoHides::tree(),
            _ => by_target_type(root, &skip.path),
        };
        insert(&mut out, skip.path.clone(), reason, hides);
    }
    out
}

/// What the entry at `path` hides, by the type of what it names (a link is followed).
fn by_target_type(root: &Path, path: &str) -> GoHides {
    match std::fs::metadata(root.join(path)) {
        Ok(meta) if meta.is_dir() => GoHides::tree(),
        Ok(_) => GoHides::file_named(path),
        Err(_) => GoHides::unknown_type(path),
    }
}

fn insert(out: &mut BTreeMap<String, GoLoss>, path: String, reason: &'static str, hides: GoHides) {
    if hides != GoHides::default() {
        out.insert(path, GoLoss { reason, hides });
    }
}

/// The losses below the root's `build` and `dist`, for a build that walked no directory.
pub(super) fn skipped_root_directories(root: &Path) -> BTreeMap<String, GoLoss> {
    let mut out = BTreeMap::new();
    for dir in super::ROOT_ONLY_SKIP_DIRS {
        if std::fs::metadata(root.join(dir)).is_ok_and(|m| m.is_dir()) {
            skipped_tree(root, dir, &mut out, &mut Vec::new());
        }
    }
    out
}

/// Reads the names below a skipped directory (`build/`): per directory the first `.go` file
/// and the first `_test.go` one, each `go.mod` (its module line) and `go.work`, links and
/// entries that cannot be read. Directories that no plain import path enters, or that the
/// loader skips anywhere, are not entered. `dirs` receives every directory read.
fn skipped_tree(
    root: &Path,
    dir: &str,
    out: &mut BTreeMap<String, GoLoss>,
    dirs: &mut Vec<String>,
) {
    const REASON: &str = "ignored";
    let dir = dir.trim_end_matches('/');
    dirs.push(dir.to_string());
    let unread = |out: &mut BTreeMap<String, GoLoss>| {
        insert(out, format!("{dir}/"), REASON, GoHides::tree());
    };
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return unread(out);
    };
    let mut names = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => names.push(entry.file_name().to_string_lossy().into_owned()),
            Err(_) => unread(out),
        }
    }
    names.sort();
    let mut seen: BTreeSet<bool> = BTreeSet::new();
    for name in names {
        let path = format!("{dir}/{name}");
        let meta = std::fs::symlink_metadata(root.join(&path));
        if meta.as_ref().is_ok_and(|m| m.is_dir()) {
            if name.starts_with('.') || name == "testdata" {
                continue;
            }
            if super::BUILTIN_SKIP_DIRS.contains(&name.as_str()) {
                insert(out, format!("{path}/"), REASON, GoHides::tree());
            } else {
                skipped_tree(root, &path, out, dirs);
            }
            continue;
        }
        let mut hides = by_target_type(root, &path);
        if let Some(test) = hides.file {
            // One loss of each kind covers the directory; go never reads `_*` and `.*`.
            if name.starts_with(['_', '.']) || !seen.insert(test) {
                hides.file = None;
            }
        }
        if name == "go.mod" {
            let module = std::fs::read_to_string(root.join(&path))
                .ok()
                .and_then(|text| module_path_of_go_mod(&text));
            hides.manifest = module.is_none();
            hides.module = module;
        }
        insert(out, path, REASON, hides);
    }
}

#[cfg(test)]
#[path = "go_inventory_tests.rs"]
mod tests;
