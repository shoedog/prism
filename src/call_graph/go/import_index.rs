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
//! name, package clause, package-level `var`, `const` and `type` names) and the base names
//! of `.go` files the loader skipped there. Functions come from `CallGraph.functions`.
//! Facts only: no resolution rung reads the index in PR 1b.

use crate::ast::ParsedFile;
use crate::call_graph::ScopeGraphBuildInputs;
use std::collections::BTreeMap;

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
    /// Subset builds: per directory, the `.go` files of the full listing this build did not load.
    pub(crate) unloaded_siblings: BTreeMap<String, usize>,
}

/// The module path of one `go.mod`, read from its `module` directive only (single-line or
/// block form, quoted or bare), valid as a main-module path. `None`: no module line, two of
/// them, or an invalid path. Every other directive is ignored (row U08).
pub(crate) fn module_path_of_go_mod(_source: &str) -> Option<String> {
    None // RED: PR 1b
}

/// Directory of a repository-relative path (`""` for a root file).
pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// Base name of a repository-relative path.
pub(crate) fn base_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, b)| b).unwrap_or(path)
}

/// `.go` files the loader skipped, `path -> reason`, as carried by the scope inputs.
pub(crate) type SkippedGoFiles = BTreeMap<String, String>;

impl GoImportIndex {
    /// Builds the index over `files` (every loaded Go file), the manifest snapshot of
    /// `scope_inputs` (none: every directory is without a module path) and its skipped
    /// `.go` records.
    pub(crate) fn build(
        _files: &BTreeMap<String, ParsedFile>,
        _scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        Self::default() // RED: PR 1b
    }

    /// Which directories the import literal `path` names.
    pub(crate) fn lookup(&self, _path: &str) -> GoLookup {
        GoLookup {
            kind: GoLookupKind::None,
            dirs: Vec::new(),
        } // RED: PR 1b
    }

    /// V(c, D): the files of `dir` the Go caller file `caller` (clause `caller_clause`) can see,
    /// and whether a skipped file of `dir` is visible to it by name.
    pub(crate) fn visible<'a>(
        &'a self,
        _dir: &str,
        _caller: &str,
        _caller_clause: Option<&str>,
    ) -> (Vec<&'a GoInventoryFile>, bool) {
        (Vec::new(), false) // RED: PR 1b
    }

    /// Records, per directory of this index, how many `.go` paths of `listing` (the complete
    /// file map a subset build was cut from) this build did not load.
    pub(crate) fn note_unloaded_siblings<'a>(
        &mut self,
        _loaded: &BTreeMap<String, ParsedFile>,
        _listing: impl Iterator<Item = &'a String>,
    ) {
        // RED: PR 1b
    }
}

#[cfg(test)]
#[path = "import_index_tests.rs"]
mod tests;
