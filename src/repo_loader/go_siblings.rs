//! The unloaded Go siblings of a review build (#1088 PR 1c).
//!
//! A review parses the diff's files (and admitted context files) only, so "the one function F
//! of the imported directory" means one among the loaded files: a build alternative of F, a
//! file with another package clause or a second directory of the same import path may stay
//! unloaded. This capture reads the texts of those files, for the inventory of the Go import
//! index alone (`GoImportIndex::build`): they become no graph node, no function and no edge.
//!
//! Which directories: every directory whose own import path equals an import path of a loaded
//! Go file, for the import paths that name at least one directory with a loaded Go file
//! (without one there is no loaded target to grade). Each is read once per capture. A
//! `_test.go` file is read only when a loaded `_test.go` file of that directory imports the
//! package (no other caller sees it).
//!
//! The names below the root's `build` and `dist` are read as the full load reads them.
//!
//! A file the loader would refuse (a link, over the size limit, not UTF-8, unreadable) and a
//! `go.mod` the manifest snapshot does not know on the way up to the module root are kept as
//! losses, so the index grades the sites they could change NameOnly.

use super::{GoHides, GoLoss, MAX_FILE_BYTES};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::{dir_of, plain_import_path, GoModules};
use crate::languages::Language;
use crate::manifest_snapshot::ManifestSnapshot;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One directory's unloaded `.go` files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Directory {
    /// `path -> text` of each file read.
    texts: BTreeMap<String, String>,
    losses: BTreeMap<String, GoLoss>,
    /// The `_test.go` files were read too.
    with_tests: bool,
}

/// The capture over one file map (see the module doc). Only the review loader makes one.
#[derive(Debug, Clone)]
pub struct GoSiblings {
    /// The Go files of the map the capture was made for.
    loaded: BTreeSet<String>,
    directories: BTreeMap<String, Directory>,
    /// Go input below the root's `build` and `dist`, which no review walk enters.
    skipped: BTreeMap<String, GoLoss>,
}

fn go_files(files: &BTreeMap<String, ParsedFile>) -> impl Iterator<Item = (&String, &ParsedFile)> {
    files.iter().filter(|(_, f)| f.language == Language::Go)
}

impl GoSiblings {
    /// Reads the directories `files` needs, except those `prior` already read.
    pub(crate) fn capture(
        root: &Path,
        snapshot: &ManifestSnapshot,
        files: &BTreeMap<String, ParsedFile>,
        prior: Option<&Self>,
    ) -> Self {
        let mut out = Self {
            loaded: go_files(files).map(|(path, _)| path.clone()).collect(),
            directories: BTreeMap::new(),
            skipped: BTreeMap::new(),
        };
        let loaded_dirs: BTreeSet<&str> = out.loaded.iter().map(|path| dir_of(path)).collect();
        if loaded_dirs.is_empty() {
            return out;
        }
        out.skipped = match prior.filter(|p| !p.loaded.is_empty()) {
            Some(prior) => prior.skipped.clone(),
            None => super::go_inventory::skipped_root_directories(root),
        };
        let modules = GoModules::read(snapshot, &BTreeSet::new());
        // Import path -> whether a `_test.go` file of the map imports it.
        let mut wanted: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for (path, parsed) in go_files(files) {
            for spec in parsed.go_import_specs() {
                if let Some(import) = spec.path.filter(|p| plain_import_path(p)) {
                    let testers = wanted.entry(import).or_default();
                    if path.ends_with("_test.go") {
                        testers.insert(dir_of(path));
                    }
                }
            }
        }
        for (import, testers) in &wanted {
            let dirs = modules.directories_of(import);
            if !dirs.iter().any(|dir| loaded_dirs.contains(dir.as_str())) {
                continue;
            }
            for dir in dirs {
                let with_tests = testers.contains(dir.as_str());
                let known = out
                    .directories
                    .get(&dir)
                    .or_else(|| prior.and_then(|p| p.directories.get(&dir)))
                    .filter(|known| known.with_tests || !with_tests)
                    .cloned();
                let read = known.unwrap_or_else(|| {
                    let mut read = read_directory(root, &dir, with_tests);
                    unknown_boundary(root, &dir, snapshot, modules.root_of(&dir), &mut read);
                    read
                });
                out.directories.insert(dir, read);
            }
        }
        // A file `prior` read may be loaded now.
        for directory in out.directories.values_mut() {
            directory.texts.retain(|path, _| !out.loaded.contains(path));
        }
        out
    }

    /// Whether the capture was made for the Go files of `files`.
    pub(crate) fn is_of(&self, files: &BTreeMap<String, ParsedFile>) -> bool {
        self.loaded.iter().eq(go_files(files).map(|(path, _)| path))
    }

    /// The directories read.
    pub(crate) fn directories(&self) -> impl Iterator<Item = &String> {
        self.directories.keys()
    }

    /// Every text read, by path.
    pub(crate) fn texts(&self) -> impl Iterator<Item = (&String, &String)> {
        self.directories.values().flat_map(|d| d.texts.iter())
    }

    pub(crate) fn losses(&self) -> impl Iterator<Item = (&String, &GoLoss)> {
        let below = self.directories.values().flat_map(|d| d.losses.iter());
        below.chain(self.skipped.iter())
    }

    /// The review cache's topology entry: the unloaded texts and the losses. Absent when no
    /// directory holds either.
    pub(crate) fn identity(&self) -> Option<(String, String)> {
        let mut hasher = Sha256::new();
        let mut any = false;
        for (path, text) in self.texts() {
            any = true;
            hasher.update(format!("{path:?} {} ", text.len()));
            hasher.update(text.as_bytes());
        }
        for (path, loss) in self.losses() {
            any = true;
            hasher.update(format!("{path:?} {loss:?}"));
        }
        any.then(|| {
            (
                "go-inventory:siblings".to_string(),
                format!("{:x}", hasher.finalize()),
            )
        })
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The Go files directly in `dir`, loaded ones included (the caller drops their texts).
fn read_directory(root: &Path, dir: &str, with_tests: bool) -> Directory {
    let mut out = Directory {
        with_tests,
        ..Directory::default()
    };
    let tree = |out: &mut Directory| {
        let hides = GoHides {
            tree: true,
            ..GoHides::default()
        };
        let reason = "unreadable";
        out.losses.insert(join(dir, "."), GoLoss { reason, hides });
    };
    let entries = match std::fs::read_dir(root.join(dir)) {
        Ok(entries) => entries,
        // An import path of no directory of the repository.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return out,
        Err(_) => {
            tree(&mut out);
            return out;
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            tree(&mut out);
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = join(dir, &name);
        let hides = GoHides::file_named(&path);
        let Some(test) = hides.file else {
            continue;
        };
        if name.starts_with(['_', '.']) || (test && !with_tests) {
            continue;
        }
        let read = match entry.file_type() {
            Ok(kind) if kind.is_dir() => continue,
            Ok(kind) if kind.is_symlink() => match std::fs::metadata(root.join(&path)) {
                Ok(meta) if meta.is_dir() => continue,
                _ => Err("symlink"),
            },
            Ok(_) => read_text(&root.join(&path)),
            Err(_) => Err("unreadable"),
        };
        match read {
            Ok(text) => drop(out.texts.insert(path, text)),
            Err(reason) => drop(out.losses.insert(path, GoLoss { reason, hides })),
        }
    }
    out
}

fn read_text(path: &Path) -> Result<String, &'static str> {
    let len = std::fs::metadata(path).map_err(|_| "unreadable")?.len();
    if len > MAX_FILE_BYTES {
        return Err("too_large");
    }
    let bytes = std::fs::read(path).map_err(|_| "unreadable")?;
    String::from_utf8(bytes).map_err(|_| "not_utf8")
}

/// A `go.mod` between `dir` and its module root that the snapshot does not hold (it appeared
/// after the walk, or the walk could not list its directory) would change the import path.
fn unknown_boundary(
    root: &Path,
    dir: &str,
    snapshot: &ManifestSnapshot,
    module_root: &str,
    out: &mut Directory,
) {
    let mut at = dir;
    while at != module_root {
        let path = join(at, "go.mod");
        let present = std::fs::symlink_metadata(root.join(&path)).is_ok();
        if present && snapshot.get(&path).is_none() && !snapshot.unread().contains(&path) {
            let hides = GoHides::file_named(&path);
            let reason = "unreadable";
            out.losses.insert(path, GoLoss { reason, hides });
        }
        if at.is_empty() {
            break;
        }
        at = dir_of(at);
    }
}
