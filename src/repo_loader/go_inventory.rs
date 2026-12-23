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
//! when there is none; a `GoInventoryProbe` recomputes it for a freshness probe.
//!
//! A review's walk (`manifest_walk`) makes the same records, and `classify` reads both.

use super::manifest_walk::Walked;
use super::{LoadedRepo, SkipReason, SkippedFile};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::{go_reads, import_prefix, module_path_of_go_mod};
use crate::languages::Language;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const IDENTITY_KEY: &str = "go-inventory:aggregate";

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

    /// A file the load did not read, by its name. The suffixes are Go's own, case-sensitive:
    /// it reads no `x.GO`, and `x_TEST.go` is an ordinary file. Nor does it read `_x.go`.
    pub(crate) fn file_named(path: &str) -> Self {
        let base = path.rsplit('/').next().unwrap_or(path);
        Self {
            file: go_reads(base).then(|| base.ends_with("_test.go")),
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

/// What one walk did not enter or read, and the paths it could not spell: the part of the
/// record a full load and a review share.
#[derive(Debug, Clone, Default)]
pub(crate) struct GoTree {
    /// By the loader's path: `.` for an entry of the root it could not read, a trailing `/`
    /// for a directory.
    pub(super) losses: BTreeMap<String, GoLoss>,
    pub(super) lossy_paths: Vec<String>,
}

impl GoTree {
    pub(super) fn of_walk(root: &Path, walked: &Walked) -> Self {
        Self {
            losses: classify(root, &walked.refused),
            lossy_paths: walked.lossy_paths.clone(),
        }
    }

    /// The cache-topology value; `None` when nothing was refused.
    pub(super) fn identity(&self) -> Option<String> {
        if self.losses.is_empty() && self.lossy_paths.is_empty() {
            return None;
        }
        let mut lossy: Vec<&String> = self.lossy_paths.iter().collect();
        lossy.sort();
        let mut hasher = Sha256::new();
        hasher.update(format!("{:?}{lossy:?}", self.losses).as_bytes());
        Some(format!("{:x}", hasher.finalize()))
    }
}

/// The loader's record for the Go import index (see the module doc). Only the full loader
/// makes one.
#[derive(Debug, Clone)]
pub struct GoInventory {
    load: LoadId,
    /// The paths of the load's file map.
    loaded: BTreeSet<String>,
    tree: GoTree,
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
        let losses = if has_go(files) {
            classify(root, skipped)
        } else {
            BTreeMap::new()
        };
        Self {
            load,
            loaded: files.keys().cloned().collect(),
            tree: GoTree {
                losses,
                lossy_paths,
            },
        }
    }

    /// Whether `files` is this record's load: the same paths, every file parsed by that load.
    pub(crate) fn is_of(&self, files: &BTreeMap<String, ParsedFile>) -> bool {
        self.loaded.iter().eq(files.keys()) && files.values().all(|f| f.load() == Some(self.load))
    }

    pub(crate) fn losses(&self) -> &BTreeMap<String, GoLoss> {
        &self.tree.losses
    }

    pub(crate) fn lossy_paths(&self) -> &[String] {
        &self.tree.lossy_paths
    }

    /// The cache-topology entry of this record over `files`.
    pub(super) fn identity(
        &self,
        files: &BTreeMap<String, ParsedFile>,
    ) -> BTreeMap<String, String> {
        let identity = self.tree.identity().filter(|_| has_go(files));
        let entry = |hash| (IDENTITY_KEY.to_string(), hash);
        identity.map(entry).into_iter().collect()
    }

    /// Adds loader records to a real load's (tests: entry errors no fixture can produce).
    #[cfg(test)]
    pub(crate) fn add_skipped(&mut self, root: &Path, skipped: &[SkippedFile]) {
        self.tree.losses.extend(classify(root, skipped));
    }
}

/// Recomputes the `go-inventory:` entry of a loaded repository from the disk, for a freshness
/// probe: what the walk of today refuses, and the `*.go` files whose content the load refused,
/// read again. A repository without parsed Go files has no probe.
#[derive(Debug)]
pub struct GoInventoryProbe {
    root: PathBuf,
    /// The files the load could not decode, parse or open, which no walk can tell.
    content: Vec<String>,
    loaded: Option<String>,
    /// The last walk with the losses below `build` and `dist`, repeated when something they
    /// rest on changed.
    walked: Mutex<(Walked, BTreeMap<String, GoLoss>)>,
}

/// The walk a probe keeps. The trees skipped by name are read here, under its stamps, and
/// leave its refusals.
fn stamped_walk(root: &Path) -> (Walked, BTreeMap<String, GoLoss>) {
    let mut walked = Walked::stamped(root);
    let refused = std::mem::take(&mut walked.refused);
    let (trees, refused): (Vec<_>, _) = refused.into_iter().partition(read_by_name);
    walked.refused = refused;
    let mut below = BTreeMap::new();
    for tree in trees {
        skipped_tree(root, &tree.path, &mut below, &mut |path| {
            walked.rests_on(path)
        });
    }
    (walked, below)
}

impl GoInventoryProbe {
    pub fn of(repo: &LoadedRepo) -> Option<Self> {
        let refused = |skip: &&SkippedFile| {
            use SkipReason::{NotUtf8, ParseFailed, Unreadable};
            matches!(skip.reason, NotUtf8 | ParseFailed | Unreadable)
                && GoHides::file_named(&skip.path).file.is_some()
        };
        has_go(&repo.files).then(|| Self {
            root: repo.root.clone(),
            content: (repo.skipped.iter().filter(refused))
                .map(|skip| skip.path.clone())
                .collect(),
            loaded: repo.manifest_hashes.get(IDENTITY_KEY).cloned(),
            walked: Mutex::new(stamped_walk(&repo.root)),
        })
    }

    /// Whether the load would make the same record of the disk now.
    pub fn is_current(&self) -> bool {
        self.identity() == self.loaded
    }

    pub(crate) fn identity(&self) -> Option<String> {
        let mut kept = self.walked.lock().unwrap_or_else(|e| e.into_inner());
        if !kept.0.holds() {
            *kept = stamped_walk(&self.root);
        }
        let (walked, below) = &*kept;
        let content = self.content.iter().filter_map(|path| {
            let reason = content_refusal(&self.root, path)?;
            let path = path.clone();
            Some(SkippedFile { path, reason })
        });
        // The walk's own record of the same path is the later one, and stands.
        let refused: Vec<_> = content.chain(walked.refused.iter().cloned()).collect();
        let mut losses = classify(&self.root, &refused);
        losses.extend(below.clone());
        let lossy_paths = walked.lossy_paths.clone();
        GoTree {
            losses,
            lossy_paths,
        }
        .identity()
    }
}

/// Why the loader would refuse the content of the `.go` file at `path`.
fn content_refusal(root: &Path, path: &str) -> Option<SkipReason> {
    match std::fs::read(root.join(path)).map(String::from_utf8) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(SkipReason::Unreadable),
        Ok(Err(_)) => Some(SkipReason::NotUtf8),
        Ok(Ok(text)) => match ParsedFile::parse(path, &text, Language::Go) {
            Ok(parsed) if parsed.error_rate() <= super::SEVERE_PARSE_ERROR_RATE => None,
            _ => Some(SkipReason::ParseFailed),
        },
    }
}

pub(super) fn has_go(files: &BTreeMap<String, ParsedFile>) -> bool {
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

/// The losses among a walk's records: the one classifier of the full load, the review
/// capture and the freshness probe.
pub(super) fn classify(root: &Path, skipped: &[SkippedFile]) -> BTreeMap<String, GoLoss> {
    let mut out = BTreeMap::new();
    for skip in skipped {
        let Some(reason) = reason_name(&skip.reason) else {
            continue;
        };
        if read_by_name(skip) {
            skipped_tree(root, &skip.path, &mut out, &mut |_| ());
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

/// Reads the names below a skipped directory (`build/`): per directory the first `.go` file
/// and the first `_test.go` one, each `go.mod` (its module line) and `go.work`, links and
/// entries that cannot be read. Directories that no plain import path enters, or that the
/// loader skips anywhere, are not entered. `rests_on` hears of each path whose change could
/// change the answer, before it is read.
fn skipped_tree(
    root: &Path,
    dir: &str,
    out: &mut BTreeMap<String, GoLoss>,
    rests_on: &mut dyn FnMut(&Path),
) {
    #[cfg(test)]
    tests::TREE_READS.with(|reads| reads.set(reads.get() + 1));
    const REASON: &str = "ignored";
    let dir = dir.trim_end_matches('/');
    rests_on(&root.join(dir));
    let names = std::fs::read_dir(root.join(dir)).and_then(|entries| {
        let named = entries.map(|e| Ok(e?.file_name().to_string_lossy().into_owned()));
        named.collect::<std::io::Result<Vec<String>>>()
    });
    let Ok(mut names) = names else {
        return insert(out, format!("{dir}/"), REASON, GoHides::tree());
    };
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
                skipped_tree(root, &path, out, rests_on);
            }
            continue;
        }
        // A regular file changes its type only with its directory.
        if name == "go.mod" || !meta.is_ok_and(|m| m.is_file()) {
            rests_on(&root.join(&path));
        }
        let mut hides = by_target_type(root, &path);
        if let Some(test) = hides.file {
            // One loss of each kind covers the directory.
            if !seen.insert(test) {
                hides.file = None;
            }
        }
        if name == "go.mod" {
            let mut declared = |path: &str| {
                rests_on(&root.join(path));
                let text = std::fs::read_to_string(root.join(path)).ok()?;
                module_path_of_go_mod(&text)
            };
            let module = declared(&path);
            hides.manifest = module.is_none();
            let module =
                module.map(|m| import_prefix(m, || declared(&format!("{dir}/cmd/go.mod"))));
            hides.module = module;
        }
        insert(out, path, REASON, hides);
    }
}

#[cfg(test)]
#[path = "go_inventory_tests.rs"]
mod tests;
