//! The unloaded Go siblings of a review build (#1088 PR 1c).
//!
//! A review parses the diff's files (and admitted context files) only, so "the one function F
//! of the imported directory" means one among the loaded files: a build alternative of F, a
//! file with another package clause or a second directory of the same import path may stay
//! unloaded. This capture reads the texts of those files, for the inventory of the Go import
//! index alone (`GoImportIndex::build`): they become no graph node, no function and no edge.
//!
//! The rule is that a review never gives a definitive class (`Exact`, or a drop) a full load
//! of the same tree would not give:
//!
//! - every directory whose import path a loaded Go file imports is read, also one without a
//!   loaded file: its package clause may be the qualifier of another default import, and what
//!   it declares tells a function outside the graph from one that does not exist. So is the
//!   directory of a loaded Go file with an import that spells no name: a package-level name of
//!   a sibling is no such import. Each
//!   is read once per capture. A `_test.go` file is read only for a loaded `_test.go` file of
//!   that directory which imports the package or is of it (no other caller sees it);
//! - what the review's own walk did not enter or read (`manifest_walk`), and each file of
//!   those directories the loader would refuse, is kept as the loss the full load records
//!   (`go_inventory::classify`), so the index grades the sites it could change NameOnly.

use super::go_inventory::{classify, GoTree};
use super::manifest_walk::Walked;
use super::{GoHides, GoLoss, SkipReason, SkippedFile, MAX_FILE_BYTES};
use crate::ast::go::import_specs::GoImportName;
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
    /// What the walk of the review refused; `None` until a Go file is loaded.
    tree: Option<GoTree>,
}

fn go_files(files: &BTreeMap<String, ParsedFile>) -> impl Iterator<Item = (&String, &ParsedFile)> {
    files.iter().filter(|(_, f)| f.language == Language::Go)
}

impl GoSiblings {
    /// The start of a capture: the refusals of the review's walk, for no file yet.
    pub(super) fn of_tree(tree: GoTree) -> Self {
        Self {
            loaded: BTreeSet::new(),
            directories: BTreeMap::new(),
            tree: Some(tree),
        }
    }

    /// Reads the directories `files` needs, except those `prior` already read. The walk's
    /// refusals are `prior`'s; without them (a context round brings the first Go file) the
    /// tree is walked here.
    pub(crate) fn capture(
        root: &Path,
        snapshot: &ManifestSnapshot,
        files: &BTreeMap<String, ParsedFile>,
        prior: Option<&Self>,
    ) -> Self {
        let mut out = Self {
            loaded: go_files(files).map(|(path, _)| path.clone()).collect(),
            directories: BTreeMap::new(),
            tree: None,
        };
        if out.loaded.is_empty() {
            return out;
        }
        let known = prior.and_then(|prior| prior.tree.clone());
        out.tree = known.or_else(|| Some(GoTree::of_walk(root, &Walked::of(root, true))));
        let modules = GoModules::read(snapshot, &BTreeSet::new());
        // Import path -> whether a `_test.go` file of the map imports it.
        let mut wanted: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        // Directory -> whether its `_test.go` files are read.
        let mut needed: BTreeMap<String, bool> = BTreeMap::new();
        for (path, parsed) in go_files(files) {
            for spec in parsed.go_import_specs() {
                if matches!(spec.name, GoImportName::Default | GoImportName::Dot) {
                    let own = needed.entry(dir_of(path).to_string()).or_default();
                    *own |= path.ends_with("_test.go");
                }
                if let Some(import) = spec.path.filter(|p| plain_import_path(p)) {
                    let testers = wanted.entry(import).or_default();
                    if path.ends_with("_test.go") {
                        testers.insert(dir_of(path));
                    }
                }
            }
        }
        for (import, testers) in &wanted {
            for dir in modules.directories_of(import) {
                *needed.entry(dir.clone()).or_default() |= testers.contains(dir.as_str());
            }
        }
        for (dir, with_tests) in needed {
            let known = prior
                .and_then(|prior| prior.directories.get(&dir))
                .filter(|known| known.with_tests || !with_tests)
                .cloned();
            let read = known.unwrap_or_else(|| read_directory(root, &dir, with_tests));
            out.directories.insert(dir, read);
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
        below.chain(self.tree.iter().flat_map(|tree| tree.losses.iter()))
    }

    pub(crate) fn lossy_paths(&self) -> &[String] {
        self.tree.as_ref().map_or(&[], |tree| &tree.lossy_paths)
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
        for (path, loss) in self.directories.values().flat_map(|d| d.losses.iter()) {
            any = true;
            hasher.update(format!("{path:?} {loss:?}"));
        }
        if let Some(tree) = self.tree.as_ref().and_then(GoTree::identity) {
            any = true;
            hasher.update(tree);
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
    let entries = std::fs::read_dir(root.join(dir));
    let absent = |error: &std::io::Error| {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        matches!(error.kind(), NotFound | NotADirectory)
    };
    if entries.as_ref().is_err_and(absent) {
        return out; // an import path of no directory of the repository
    }
    let listed = entries.and_then(|entries| {
        let typed = entries.map(|entry| {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            Ok((name, entry.file_type()?))
        });
        typed.collect::<std::io::Result<Vec<_>>>()
    });
    let Ok(listed) = listed else {
        let path = join(dir, ".");
        let reason = SkipReason::Unreadable;
        out.losses = classify(root, &[SkippedFile { path, reason }]);
        return out;
    };
    let mut refused = Vec::new();
    for (name, kind) in listed {
        let path = join(dir, &name);
        let Some(test) = GoHides::file_named(&path).file else {
            continue;
        };
        if test && !with_tests {
            continue;
        }
        // go/build skips a directory, and a link to one, whatever its name.
        if std::fs::metadata(root.join(&path)).is_ok_and(|meta| meta.is_dir()) {
            continue;
        }
        let read = if kind.is_symlink() {
            Err(SkipReason::Symlink)
        } else {
            read_text(&root.join(&path))
        };
        match read {
            Ok(text) => drop(out.texts.insert(path, text)),
            Err(reason) => refused.push(SkippedFile { path, reason }),
        }
    }
    out.losses = classify(root, &refused);
    out
}

fn read_text(path: &Path) -> Result<String, SkipReason> {
    let meta = std::fs::metadata(path).map_err(|_| SkipReason::Unreadable)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(SkipReason::TooLarge { bytes: meta.len() });
    }
    let bytes = std::fs::read(path).map_err(|_| SkipReason::Unreadable)?;
    String::from_utf8(bytes).map_err(|_| SkipReason::NotUtf8)
}
