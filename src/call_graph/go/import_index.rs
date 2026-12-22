//! Go import identity facts (go-calls slice 1, PR 1b; issue #1088; rule 6d.1).
//!
//! The index answers which repository directories an import path names, from facts of
//! files already loaded: the `module` line of every `go.mod` boundary (read by a reader
//! of that one directive, so an unknown directive such as go 1.25 `ignore` changes
//! nothing), each directory's import path P(d) (the nearest enclosing `go.mod`'s module
//! path plus the directory's path below it), and, for a directory without one, its path
//! below the unknown module root T(d). Nothing reads `go.work`, `replace`, `vendor/`, a
//! build line or a file-name suffix.
//!
//! Per directory it also keeps an inventory: every loaded Go file directly in it (base
//! name, package clause, package-level `var`, `const` and `type` names, and whether this
//! build loaded it) and the base names of `.go` files the loader skipped there; a directory
//! holding only skipped files is indexed too. Functions come from `CallGraph.functions`.
//! What the loader could not read at all is kept as `unread`: a `go.mod` it could not read
//! (or refused as a symlink) above some Go directory, and an unreadable directory. Either can
//! hide a directory of any import path, so the class reads such an index as incomplete.
//! Facts only: no resolution rung reads the index in PR 1b.

use crate::ast::ParsedFile;
use crate::call_graph::go::go_mod::{parse_module_path, PathKind};
use crate::call_graph::ScopeGraphBuildInputs;
use crate::languages::Language;
use crate::manifest_snapshot::{ManifestSnapshot, ManifestSnapshotEntry};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

mod inventory;
pub(crate) use inventory::{package_clause, package_level_members};

/// Kind of a package-level declaration other than a function.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub(crate) enum GoMemberKind {
    Var,
    Const,
    Type,
}

impl GoMemberKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Var => "var",
            Self::Const => "const",
            Self::Type => "type",
        }
    }
}

/// One package-level `var`, `const` or `type` name of a file, with its 1-indexed line.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoMember {
    pub(crate) name: String,
    pub(crate) kind: GoMemberKind,
    pub(crate) line: usize,
}

/// A loaded Go file directly in a directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoInventoryFile {
    /// Base name (`f_linux.go`).
    pub(crate) base: String,
    /// The package clause; `None` when the file has none.
    pub(crate) clause: Option<String>,
    pub(crate) members: Vec<GoMember>,
    /// The build that holds this index loaded the file (a subset build indexes the whole
    /// repository's files but has the functions of its own only).
    pub(crate) loaded: bool,
    /// The file's tree holds a parse error: error recovery can hide a declaration.
    pub(crate) parse_error: bool,
}

/// A directory entry the loader did not enter and that may be a directory: a symlink, or an
/// entry whose file type or metadata it could not read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoHiddenEntry {
    /// `symlinked_directory` or `entry_unreadable`.
    pub(crate) reason: String,
    /// The import path the entry would have as a directory (as P(d)), else its tail T(d).
    pub(crate) import_path: Option<String>,
    pub(crate) tail: Option<String>,
}

impl GoInventoryFile {
    pub(crate) fn is_test(&self) -> bool {
        self.base.ends_with("_test.go")
    }
}

/// Facts of one directory holding at least one loaded Go file.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoDirFacts {
    /// P(d): `None` without a `go.mod` boundary at or above, or under one with no module path.
    pub(crate) import_path: Option<String>,
    /// T(d), the path below the unknown module root, set only when `import_path` is `None`.
    pub(crate) tail: Option<String>,
    /// Loaded Go files directly in the directory, by base name.
    pub(crate) files: Vec<GoInventoryFile>,
    /// Base names of `.go` files directly in the directory that the loader skipped.
    pub(crate) skipped: Vec<String>,
}

/// How an import literal names directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoLookupKind {
    /// `by_path[L]`: string equality with a directory's own import path.
    Identity,
    /// Only directories without an import path, by a trailing run of whole segments of L.
    Named,
    /// No directory.
    None,
}

/// The directories an import literal names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoLookup {
    pub(crate) kind: GoLookupKind,
    pub(crate) dirs: Vec<String>,
}

/// The module-path directory index and the per-directory inventories.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoImportIndex {
    /// The pass ran over this graph's file map (a direct subset leaves it false).
    pub(crate) computed: bool,
    pub(crate) dirs: BTreeMap<String, GoDirFacts>,
    pub(crate) by_path: BTreeMap<String, Vec<String>>,
    pub(crate) by_tail: BTreeMap<String, Vec<String>>,
    /// `go.mod` boundaries (not under `vendor` or `testdata`), and those without a module path.
    pub(crate) boundaries: usize,
    pub(crate) boundaries_without_module_path: usize,
    /// What the loader could not read, `path -> reason`: a `go.mod` above some Go directory
    /// (`go_mod_unread`; its boundary has no module path) or a directory, path ending in `/`
    /// (`directory_unreadable`).
    pub(crate) unread: BTreeMap<String, String>,
    /// Entries that may be directories the loader did not enter, by path.
    pub(crate) hidden: BTreeMap<String, GoHiddenEntry>,
}

/// Whether `dir` is `boundary` or lies below it (`""` is the repository root).
fn at_or_below(dir: &str, boundary: &str) -> bool {
    boundary.is_empty()
        || dir == boundary
        || dir
            .strip_prefix(boundary)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The module path of one `go.mod`, read from its `module` directive only (single-line or
/// block form, quoted or bare), valid as a main-module path. `None`: no module line, two of
/// them, or an invalid path. Every other directive is ignored (row U08).
pub(crate) fn module_path_of_go_mod(source: &str) -> Option<String> {
    parse_module_path(source, PathKind::MainModule)
}

fn go_mod_dir(path: &str) -> Option<String> {
    if path == "go.mod" {
        Some(String::new())
    } else {
        path.strip_suffix("/go.mod").map(str::to_string)
    }
}

/// The boundary set `GoModuleGraph::new` builds: every `go.mod` not under a `vendor` or
/// `testdata` component.
fn manifest_is_excluded(path: &str) -> bool {
    Path::new(path)
        .components()
        .any(|c| matches!(c, Component::Normal(name) if name == "vendor" || name == "testdata"))
}

/// Directory of a repository-relative path (`""` for a root file).
pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// Base name of a repository-relative path.
pub(crate) fn base_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, b)| b).unwrap_or(path)
}

/// What the loader skipped that the inventory names, `path -> reason`, as carried by the
/// scope inputs: `.go` files, `go.mod` files it could not read and unreadable directories
/// (path ending in `/`).
pub(crate) type SkippedGoFiles = BTreeMap<String, String>;

impl GoImportIndex {
    /// Builds the index over `files` (every loaded Go file), the manifest snapshot of
    /// `scope_inputs` (none: every directory is without a module path) and its skip records.
    pub(crate) fn build(
        files: &BTreeMap<String, ParsedFile>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        Self::build_over(files, None, scope_inputs)
    }

    /// `build` over the whole repository's `files` for a build that loaded only `loaded`
    /// (`None`: every file): each inventory file records whether this build loaded it.
    pub(crate) fn build_over(
        files: &BTreeMap<String, ParsedFile>,
        loaded: Option<&BTreeMap<String, ParsedFile>>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let empty = ManifestSnapshot::default();
        let snapshot = scope_inputs.map_or(&empty, |inputs| &inputs.manifest_snapshot);
        let empty_skips = SkippedGoFiles::new();
        let skipped = scope_inputs.map_or(&empty_skips, |inputs| &inputs.skipped_go_files);
        let mut index = Self {
            computed: true,
            ..Self::default()
        };
        let mut unread_boundaries = BTreeSet::new();
        for (path, _) in skipped.iter().filter(|(p, _)| !manifest_is_excluded(p)) {
            if let Some(dir) = go_mod_dir(path) {
                unread_boundaries.insert(dir);
            } else if path.ends_with('/') {
                index
                    .unread
                    .insert(path.clone(), "directory_unreadable".into());
            }
        }
        let hidden_entries: Vec<(&String, &'static str)> = skipped
            .iter()
            .filter(|(p, _)| {
                !manifest_is_excluded(p)
                    && !p.ends_with(".go")
                    && !p.ends_with('/')
                    && go_mod_dir(p).is_none()
            })
            .map(|(p, reason)| {
                let why = if reason == "symlink" {
                    "symlinked_directory"
                } else {
                    "entry_unreadable"
                };
                (p, why)
            })
            .collect();
        let modules = index.read_boundaries(snapshot, &mut unread_boundaries);
        for (path, parsed) in files {
            if parsed.language != Language::Go {
                continue;
            }
            let dir = dir_of(path).to_string();
            let clause = package_clause(parsed);
            let members = package_level_members(parsed);
            index
                .dirs
                .entry(dir)
                .or_default()
                .files
                .push(GoInventoryFile {
                    base: base_of(path).to_string(),
                    clause,
                    members,
                    loaded: loaded.is_none_or(|loaded| loaded.contains_key(path)),
                    parse_error: parsed.tree.root_node().has_error(),
                });
        }
        for path in skipped.keys().filter(|p| p.ends_with(".go")) {
            index
                .dirs
                .entry(dir_of(path).to_string())
                .or_default()
                .skipped
                .push(base_of(path).to_string());
        }
        for boundary in &unread_boundaries {
            if index.dirs.keys().any(|dir| at_or_below(dir, boundary)) {
                let go_mod = if boundary.is_empty() {
                    "go.mod".to_string()
                } else {
                    format!("{boundary}/go.mod")
                };
                index.unread.insert(go_mod, "go_mod_unread".into());
            }
        }
        for (path, reason) in hidden_entries {
            let (import_path, tail) = identity_of(path, &modules);
            index.hidden.insert(
                path.clone(),
                GoHiddenEntry {
                    reason: reason.into(),
                    import_path,
                    tail,
                },
            );
        }
        let dirs: Vec<String> = index.dirs.keys().cloned().collect();
        for dir in dirs {
            let (import_path, tail) = identity_of(&dir, &modules);
            if let Some(path) = &import_path {
                index
                    .by_path
                    .entry(path.clone())
                    .or_default()
                    .push(dir.clone());
            } else if let Some(tail) = tail.as_ref().filter(|t| !t.is_empty()) {
                index
                    .by_tail
                    .entry(tail.clone())
                    .or_default()
                    .push(dir.clone());
            }
            let facts = index.dirs.get_mut(&dir).expect("listed above");
            facts.import_path = import_path;
            facts.tail = tail;
        }
        index
    }

    /// Reads every boundary: `dir -> Some(module path)`, or `None` for a boundary without one
    /// (symlinked, unreadable, no or two `module` lines, an invalid path). `unread` holds the
    /// directories of the `go.mod` files the loader could not read (absent from the snapshot)
    /// and gains those of symlinked ones.
    fn read_boundaries(
        &mut self,
        snapshot: &ManifestSnapshot,
        unread: &mut BTreeSet<String>,
    ) -> BTreeMap<String, Option<String>> {
        let mut modules: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (path, entry) in snapshot.entries() {
            let Some(dir) = go_mod_dir(path) else {
                continue;
            };
            if manifest_is_excluded(path) {
                continue;
            }
            let module = match entry {
                ManifestSnapshotEntry::Regular { bytes, .. } => std::str::from_utf8(bytes)
                    .ok()
                    .and_then(module_path_of_go_mod),
                ManifestSnapshotEntry::SymlinkRefused => {
                    unread.insert(dir.clone());
                    None
                }
            };
            self.boundaries += 1;
            if module.is_none() {
                self.boundaries_without_module_path += 1;
            }
            modules.insert(dir, module);
        }
        for dir in unread.iter() {
            if !modules.contains_key(dir) {
                self.boundaries += 1;
                self.boundaries_without_module_path += 1;
                modules.insert(dir.clone(), None);
            }
        }
        modules
    }

    /// For an import path naming no directory: the reason of an entry that may be a directory
    /// at or above the one the path would name (`None`: no such entry).
    pub(crate) fn hidden_naming(&self, path: &str) -> Option<&'static str> {
        let covers = |entry: &GoHiddenEntry| match (&entry.import_path, &entry.tail) {
            (Some(p), _) => {
                path == p
                    || path
                        .strip_prefix(p.as_str())
                        .is_some_and(|r| r.starts_with('/'))
            }
            (None, Some(t)) if !t.is_empty() => {
                path == t
                    || path.ends_with(&format!("/{t}"))
                    || path.starts_with(&format!("{t}/"))
                    || path.contains(&format!("/{t}/"))
            }
            _ => true,
        };
        self.hidden.values().find(|e| covers(e)).map(|e| {
            if e.reason == "symlinked_directory" {
                "symlinked_directory"
            } else {
                "entry_unreadable"
            }
        })
    }

    /// Whether an entry of unknown type lies in `dir` or one of its ancestors (the chain the
    /// `go.mod` search walks).
    pub(crate) fn entry_error_near(&self, dir: &str) -> bool {
        self.hidden
            .iter()
            .any(|(path, e)| e.reason == "entry_unreadable" && at_or_below(dir, dir_of(path)))
    }

    /// Why the index cannot be complete for any import path: the first `unread` reason.
    pub(crate) fn unread_reason(&self) -> Option<&'static str> {
        self.unread
            .values()
            .next()
            .map(|reason| match reason.as_str() {
                "go_mod_unread" => "go_mod_unread",
                _ => "directory_unreadable",
            })
    }

    /// Which directories the import literal `path` names.
    pub(crate) fn lookup(&self, path: &str) -> GoLookup {
        if let Some(dirs) = self.by_path.get(path).filter(|d| !d.is_empty()) {
            return GoLookup {
                kind: GoLookupKind::Identity,
                dirs: dirs.clone(),
            };
        }
        let segments: Vec<&str> = path.split('/').collect();
        let mut named = BTreeSet::new();
        for start in 0..segments.len() {
            if let Some(dirs) = self.by_tail.get(&segments[start..].join("/")) {
                named.extend(dirs.iter().cloned());
            }
        }
        if named.is_empty() {
            GoLookup {
                kind: GoLookupKind::None,
                dirs: Vec::new(),
            }
        } else {
            GoLookup {
                kind: GoLookupKind::Named,
                dirs: named.into_iter().collect(),
            }
        }
    }

    /// V(c, D): the files of `dir` the Go caller file `caller` (clause `caller_clause`) can see,
    /// and whether a skipped file of `dir` is visible to it by name.
    pub(crate) fn visible<'a>(
        &'a self,
        dir: &str,
        caller: &str,
        caller_clause: Option<&str>,
    ) -> (Vec<&'a GoInventoryFile>, bool) {
        let Some(facts) = self.dirs.get(dir) else {
            return (Vec::new(), false);
        };
        let same_dir_test = caller.ends_with("_test.go") && dir_of(caller) == dir;
        let by_name = |base: &str| {
            !(base.starts_with('_') || base.starts_with('.'))
                && (!base.ends_with("_test.go") || same_dir_test)
        };
        let files = facts
            .files
            .iter()
            .filter(|file| by_name(&file.base))
            .filter(|file| !(file.is_test() && file.clause.as_deref() == caller_clause))
            .collect();
        let skipped = facts.skipped.iter().any(|base| by_name(base));
        (files, skipped)
    }
}

/// (P(d), T(d)) by the walk from `dir` up to the repository root.
fn identity_of(
    dir: &str,
    modules: &BTreeMap<String, Option<String>>,
) -> (Option<String>, Option<String>) {
    let mut boundary = dir;
    loop {
        if let Some(module) = modules.get(boundary) {
            let below = dir[boundary.len()..].trim_start_matches('/');
            return match module {
                Some(module) if below.is_empty() => (Some(module.clone()), None),
                Some(module) => (Some(format!("{module}/{below}")), None),
                None => (None, Some(below.to_string())),
            };
        }
        if boundary.is_empty() {
            return (None, Some(dir.to_string()));
        }
        boundary = dir_of(boundary);
    }
}

#[cfg(test)]
#[path = "import_index_tests.rs"]
mod tests;
