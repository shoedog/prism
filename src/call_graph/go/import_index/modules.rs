//! The `go.mod` boundaries of a repository and the import paths they give (#1088).

use super::{base_of, dir_of, excluded_segment, module_path_of_go_mod, GoReach};
use crate::manifest_snapshot::{ManifestSnapshot, ManifestSnapshotEntry};
use crate::repo_loader::GoHides;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

/// Every boundary's directory with its module path (`None`: a `go.mod` without a readable
/// one), over the boundary set `GoModuleGraph::new` builds: every `go.mod` not under a
/// `vendor` or `testdata` component.
#[derive(Debug, Clone, Default)]
pub(crate) struct GoModules {
    pub(super) modules: BTreeMap<String, Option<String>>,
    /// `go.mod` files that gave no module path, but for those under `vendor` or `testdata`:
    /// no plain import path reaches a package of theirs.
    pub(super) unread: usize,
}

pub(super) fn go_mod_dir(path: &str) -> Option<String> {
    if path == "go.mod" {
        Some(String::new())
    } else {
        path.strip_suffix("/go.mod").map(str::to_string)
    }
}

fn manifest_is_excluded(path: &str) -> bool {
    Path::new(path)
        .components()
        .any(|c| matches!(c, Component::Normal(name) if name == "vendor" || name == "testdata"))
}

/// The rest of `path` below `root` by whole segments (empty for `root` itself).
pub(super) fn below<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(root)?;
    if rest.is_empty() || root.is_empty() {
        return Some(rest);
    }
    rest.strip_prefix('/')
}

/// What a module path puts before its packages' import paths: itself, but nothing for the Go
/// distribution's own `module std` (`src/fmt` is imported as `fmt`). Any `go.mod` may use
/// that name, so the distribution needs evidence: `cmd/go.mod` beside it declares `cmd`.
pub(crate) fn import_prefix(module: String, beside: impl FnOnce() -> Option<String>) -> String {
    if module == "std" && beside().as_deref() == Some("cmd") {
        String::new()
    } else {
        module
    }
}

fn join(head: &str, tail: &str) -> String {
    match (head.is_empty(), tail.is_empty()) {
        (true, _) => tail.to_string(),
        (_, true) => head.to_string(),
        _ => format!("{head}/{tail}"),
    }
}

impl GoModules {
    /// Reads the snapshot's `go.mod` files; `unread` names more of them that could not be read.
    pub(crate) fn read(snapshot: &ManifestSnapshot, unread: &BTreeSet<String>) -> Self {
        let mut modules: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut unread: BTreeSet<&String> = unread.iter().collect();
        unread.extend(snapshot.unread().iter().filter(|p| go_mod_dir(p).is_some()));
        for (path, entry) in snapshot.entries() {
            let Some(dir) = go_mod_dir(path) else {
                continue;
            };
            let module = match entry {
                ManifestSnapshotEntry::Regular { bytes, .. } => std::str::from_utf8(bytes)
                    .ok()
                    .and_then(module_path_of_go_mod),
                ManifestSnapshotEntry::SymlinkRefused => None,
            };
            if module.is_none() {
                unread.insert(path);
            } else if !manifest_is_excluded(path) {
                modules.insert(dir, module);
            }
        }
        unread.retain(|path| !manifest_is_excluded(path));
        for path in &unread {
            modules.insert(go_mod_dir(path).unwrap_or_default(), None);
        }
        let std = modules.iter().filter(|(_, m)| m.as_deref() == Some("std"));
        for dir in std.map(|(dir, _)| dir.clone()).collect::<Vec<_>>() {
            let beside = modules.get(&join(&dir, "cmd")).cloned().flatten();
            modules.insert(dir, Some(import_prefix("std".to_string(), || beside)));
        }
        Self {
            modules,
            unread: unread.len(),
        }
    }

    /// The nearest boundary at or above `at` (`""` is the repository root), if any.
    fn nearest<'a>(&self, at: &'a str) -> Option<(&'a str, &Option<String>)> {
        let mut boundary = at;
        loop {
            if let Some(module) = self.modules.get(boundary) {
                return Some((boundary, module));
            }
            if boundary.is_empty() {
                return None;
            }
            boundary = dir_of(boundary);
        }
    }

    /// The directory of the nearest boundary at or above `dir`, else the repository root.
    pub(crate) fn root_of<'a>(&self, dir: &'a str) -> &'a str {
        self.nearest(dir).map_or("", |(root, _)| root)
    }

    /// The module path above `at` and the path of `at` below that boundary (below the
    /// repository root without one).
    fn split<'m, 'a>(&'m self, at: &'a str) -> (Option<&'m String>, &'a str) {
        match self.nearest(at) {
            Some((root, module)) => (module.as_ref(), below(at, root).unwrap_or(at)),
            None => (None, at),
        }
    }

    /// (P(d), T(d)) of a directory.
    pub(super) fn identity_of(&self, dir: &str) -> (Option<String>, Option<String>) {
        match self.split(dir) {
            (Some(module), below) => (Some(join(module, below)), None),
            (None, below) => (None, Some(below.to_string())),
        }
    }

    /// Every directory (existing or not) `import` names: by its own import path, or, without
    /// a module path above it, by a trailing run of the segments (`GoImportIndex::lookup`).
    pub(crate) fn directories_of(&self, import: &str) -> Vec<String> {
        let own = self.modules.iter().filter_map(|(root, module)| {
            let dir = join(root, below(import, module.as_ref()?)?);
            (self.root_of(&dir) == root).then_some(dir)
        });
        let unnamed = self.modules.iter().filter(|(_, module)| module.is_none());
        let mut roots: Vec<&str> = unnamed.map(|(root, _)| root.as_str()).collect();
        if !self.modules.contains_key("") {
            roots.push("");
        }
        let starts = || std::iter::once(0).chain(import.match_indices('/').map(|(at, _)| at + 1));
        let named = roots.into_iter().flat_map(|root| {
            starts().filter_map(move |at| {
                let tail = &import[at..];
                let dir = join(root, tail);
                (self.split(&dir) == (None, tail)).then_some(dir)
            })
        });
        own.chain(named).collect()
    }

    /// The import paths an unread input at `path` may hide.
    pub(super) fn reach(&self, path: &str, hides: &GoHides) -> Vec<GoReach> {
        let mut out: Vec<GoReach> = hides.module.iter().cloned().map(GoReach::Tree).collect();
        let at = path.trim_end_matches('/');
        // An entry the walk could not name is its directory's (`.`, `lib/.`).
        let at = if at == "." {
            ""
        } else {
            at.trim_end_matches("/.")
        };
        // No plain import path names a directory below such a segment of its module.
        if self.split(at).1.split('/').any(excluded_segment) {
            return out;
        }
        if hides.manifest {
            out.push(match self.split(at).0 {
                Some(module) => GoReach::Tree(module.clone()),
                None => GoReach::Everywhere,
            });
        }
        if hides.tree {
            out.push(match self.identity_of(at) {
                (Some(path), _) => GoReach::Tree(path),
                (None, tail) => GoReach::TreeTail(tail.unwrap_or_default()),
            });
        }
        if let Some(test) = hides.file {
            let dir = dir_of(at);
            let of_tests = test.then(|| dir.to_string());
            debug_assert!(!base_of(at).is_empty());
            out.push(match self.identity_of(dir) {
                (Some(path), _) => GoReach::Package(path, of_tests),
                (None, tail) => GoReach::PackageTail(tail.unwrap_or_default(), of_tests),
            });
        }
        out
    }
}
