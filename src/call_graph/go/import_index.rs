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
//! name, package clause, package-level `var`, `const` and `type` names). Functions come from
//! `CallGraph.functions`.
//!
//! The index is complete (`GoCoverage`) in two cases. `Full`: the build holds a complete
//! repository load, i.e. the scope inputs carry the full loader's record
//! (`ScopeGraphBuildInputs::go_inventory`) and the build's file map is exactly the loaded one,
//! every file parsed by that same load (`LoadId`). `Review`: a review build carries the
//! capture of its unloaded Go siblings (`ScopeGraphBuildInputs::go_siblings`) made for its
//! own Go files; the inventories then hold the unloaded files too, as `outside` files with
//! their function names and no graph node, and completeness is claimed for the directories
//! the capture read. Any other build is `Partial`.
//!
//! An input the load or the capture did not read is kept as a loss with what it can hide
//! (`GoReach`): a lost `.go` file its own directory, a directory its subtree, a manifest its
//! module root. The premises a definitive class needs of the index are listed in one place,
//! `CallGraph::go_unproved_premise` (`resolution/go/import_identity.rs`).

use crate::ast::ParsedFile;
use crate::call_graph::go::go_mod::{parse_module_path, PathKind};
use crate::call_graph::ScopeGraphBuildInputs;
use crate::languages::Language;
use crate::manifest_snapshot::ManifestSnapshot;
use crate::repo_loader::go_siblings::GoSiblings;
use crate::repo_loader::{GoHides, GoLoss, SEVERE_PARSE_ERROR_RATE};
use crate::resolution::go::build_profile::{extract_go_file_profile, GoBuildProfile};
use crate::type_providers::go::type_alias::predeclared;
use std::collections::{BTreeMap, BTreeSet};

mod inventory;
mod modules;
pub(crate) use inventory::{package_clause, package_level_functions, package_level_members};
use modules::{below, go_mod_dir};
pub(crate) use modules::{import_prefix, GoModules};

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
    /// Tree-sitter found a parse error.
    pub(crate) parse_error: bool,
    /// The tree parsed, but Tree-sitter and Go disagree on the ends of lines.
    pub(crate) boundary_disagreement: bool,
    /// `Some` for a file that is not part of the graph (an unloaded sibling of a review, a
    /// file outside a scoped subset): the names of its package-level functions, which
    /// `CallGraph.functions` does not hold.
    pub(crate) outside: Option<BTreeSet<String>>,
    /// The build constraint of such a file; one of the graph has it in
    /// `CallGraph.go_file_profiles`.
    pub(crate) outside_build: Option<GoBuildProfile>,
}

/// The import paths a loss may hide, for which callers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum GoReach {
    /// Any import path (a manifest without a module path above it).
    Everywhere,
    /// The import path and those below it.
    Tree(String),
    /// Exactly the import path; with a directory, only for its own `_test.go` callers.
    Package(String, Option<String>),
    /// `Tree` and `Package` below an unknown module root: the path holds these segments
    /// (none: the root itself, whose own path can be any).
    TreeTail(String),
    PackageTail(String, Option<String>),
}

impl GoReach {
    fn covers(&self, path: &str, caller: &str) -> bool {
        let sees = |dir: &Option<String>| {
            dir.as_ref()
                .is_none_or(|dir| caller.ends_with("_test.go") && dir_of(caller) == dir)
        };
        match self {
            Self::Everywhere => true,
            Self::Tree(root) => below(path, root).is_some(),
            Self::Package(named, dir) => path == named && sees(dir),
            Self::TreeTail(tail) => {
                tail.is_empty() || format!("/{path}/").contains(&format!("/{tail}/"))
            }
            Self::PackageTail(tail, dir) => {
                (tail.is_empty() || format!("/{path}").ends_with(&format!("/{tail}"))) && sees(dir)
            }
        }
    }
}

/// One input the build did not read (`repo_loader/go_inventory.rs`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoInventoryLoss {
    /// The loader's reason (`symlink`, `unreadable`, `too_large`, ...).
    pub(crate) reason: String,
    pub(crate) reach: Vec<GoReach>,
}

/// How complete the inventories are (see the module doc).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum GoCoverage {
    #[default]
    Partial,
    Full,
    /// The directories whose unloaded files were read.
    Review(BTreeSet<String>),
}

impl GoInventoryFile {
    pub(crate) fn is_test(&self) -> bool {
        self.base.ends_with("_test.go")
    }

    /// Whether the file declares `name` as a package-level `var`, `const` or `type`.
    pub(crate) fn declares(&self, name: &str) -> bool {
        self.members.iter().any(|member| member.name == name)
    }
}

/// Facts of one directory holding at least one loaded Go file.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoDirFacts {
    /// P(d): `None` without a `go.mod` boundary at or above, or under one with no module path.
    pub(crate) import_path: Option<String>,
    /// T(d), the path below the unknown module root, set only when `import_path` is `None`.
    pub(crate) tail: Option<String>,
    /// The directory of the module, or the root of the repository without one.
    pub(crate) module_root: String,
    /// Whether some file of the module imports a package of another module of the repository.
    pub(crate) module_leads_out: bool,
    /// Loaded Go files directly in the directory, by base name.
    pub(crate) files: Vec<GoInventoryFile>,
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
    /// Whether the build is a complete repository load or a review with its siblings read;
    /// otherwise the class of every site is `Unknown(partial_build)`.
    pub(crate) coverage: GoCoverage,
    /// The losses by the loader's path (none in a `Partial` build), without those no plain
    /// import path reaches.
    pub(crate) losses: BTreeMap<String, GoInventoryLoss>,
    /// Paths the walk saw whose key is not their own spelling.
    pub(crate) lossy_paths: usize,
    pub(crate) dirs: BTreeMap<String, GoDirFacts>,
    pub(crate) by_path: BTreeMap<String, Vec<String>>,
    pub(crate) by_tail: BTreeMap<String, Vec<String>>,
    /// `go.mod` boundaries (not under `vendor` or `testdata`), and those without a module path.
    pub(crate) boundaries: usize,
    pub(crate) boundaries_without_module_path: usize,
    /// Every `go.mod` the build saw that gave no module path (symlinked, unreadable, not
    /// UTF-8, no or two `module` lines, an invalid path), but for those
    /// under `vendor` or `testdata`.
    pub(crate) unread_go_mods: usize,
}

/// The module path of one `go.mod`, read from its `module` directive only (single-line or
/// block form, quoted or bare), valid as a main-module path. `None`: no module line, two of
/// them, or an invalid path. Every other directive is ignored (row U08).
pub(crate) fn module_path_of_go_mod(source: &str) -> Option<String> {
    parse_module_path(source, PathKind::MainModule)
}

/// A path segment that names no directory of a plain import path: a leading `.` or `_`,
/// `testdata` or `vendor`. Go builds such a directory when a file imports it, but the loader
/// does not enter all of them (`.x`, `testdata`, `vendor`).
fn excluded_segment(segment: &str) -> bool {
    segment.starts_with('.')
        || segment.starts_with('_')
        || segment == "testdata"
        || segment == "vendor"
}

/// Whether every segment of an import path spells one directory name, the same in the source
/// literal, on disk and in prism's path keys: not empty, not excluded, and made only of the
/// ASCII letters, digits and `-._~+` of Go's own import-path rule.
pub(crate) fn plain_import_path(path: &str) -> bool {
    path.split('/').all(|segment| {
        !segment.is_empty()
            && !excluded_segment(segment)
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+".contains(&b))
    })
}

/// Directory of a repository-relative path (`""` for a root file).
pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// Base name of a repository-relative path.
pub(crate) fn base_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, b)| b).unwrap_or(path)
}

/// Whether Go reads a file of this base name as a source file: it ignores `_x.go` and
/// `.x.go`, so they declare nothing and hide nothing.
pub(crate) fn go_reads(base: &str) -> bool {
    base.ends_with(".go") && !base.starts_with(['_', '.'])
}

impl GoImportIndex {
    /// Builds the index over `files` (the graph's file map), `all_files` (every parsed file:
    /// the same map but for a scoped subset), and the manifest snapshot of `scope_inputs`
    /// (none: every directory is without a module path). See the module doc for `coverage`.
    pub(crate) fn build(
        files: &BTreeMap<String, ParsedFile>,
        all_files: &BTreeMap<String, ParsedFile>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let empty = ManifestSnapshot::default();
        let snapshot = scope_inputs.map_or(&empty, |inputs| &inputs.manifest_snapshot);
        let inventory = scope_inputs
            .and_then(|inputs| inputs.go_inventory.as_ref())
            .filter(|inventory| files.len() == all_files.len() && inventory.is_of(files));
        let siblings = scope_inputs
            .filter(|_| inventory.is_none())
            .and_then(|inputs| inputs.go_siblings.as_ref())
            .filter(|siblings| siblings.is_of(all_files));
        let mut losses: BTreeMap<String, GoLoss> = match (inventory, siblings) {
            (Some(inventory), _) => inventory.losses().clone(),
            (None, Some(siblings)) => siblings
                .losses()
                .map(|(p, l)| (p.clone(), l.clone()))
                .collect(),
            (None, None) => BTreeMap::new(),
        };
        let texts = siblings.map_or_else(Vec::new, parse_texts);
        // A review keeps a file the full load refuses for its parse errors: the same loss.
        let read = all_files
            .iter()
            .chain(texts.iter().map(|(path, parsed)| (path, parsed)));
        for (path, parsed) in read.filter(|_| siblings.is_some()) {
            let hides = GoHides::file_named(path);
            if parsed.error_rate() > SEVERE_PARSE_ERROR_RATE && hides.file.is_some() {
                let reason = "parse_failed";
                losses.insert(path.clone(), GoLoss { reason, hides });
            }
        }
        // A `go.mod` the build could not read (or refused as a symlink) is a boundary
        // without a module path; so is one below a skipped directory with no module line.
        let unread = losses
            .iter()
            .filter(|(path, loss)| loss.hides.manifest && go_mod_dir(path).is_some())
            .map(|(path, _)| path.clone())
            .collect();
        let modules = GoModules::read(snapshot, &unread);
        let mut index = Self {
            computed: true,
            coverage: match (inventory, siblings) {
                (Some(_), _) => GoCoverage::Full,
                (None, Some(s)) => GoCoverage::Review(s.directories().cloned().collect()),
                (None, None) => GoCoverage::Partial,
            },
            lossy_paths: match (inventory, siblings) {
                (Some(inventory), _) => inventory.lossy_paths().len(),
                (None, siblings) => siblings.map_or(0, |s| s.lossy_paths().len()),
            },
            boundaries: modules.modules.len(),
            boundaries_without_module_path: modules
                .modules
                .values()
                .filter(|m| m.is_none())
                .count(),
            unread_go_mods: modules.unread,
            ..Self::default()
        };
        for (path, loss) in losses {
            let reach = modules.reach(&path, &loss.hides);
            if !reach.is_empty() {
                let reason = loss.reason.to_string();
                index.losses.insert(path, GoInventoryLoss { reason, reach });
            }
        }
        for (path, parsed) in all_files {
            index.add_file(path, parsed, !files.contains_key(path));
        }
        for (path, parsed) in &texts {
            index.add_file(path, parsed, true);
        }
        let dirs: Vec<String> = index.dirs.keys().cloned().collect();
        for dir in dirs {
            let (import_path, tail) = modules.identity_of(&dir);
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
            facts.module_root = modules.root_of(&dir).to_string();
            facts.tail = tail;
        }
        let loaded = all_files.iter();
        let replaced = GoModules::replaced_by_directories(snapshot);
        let files = loaded.chain(texts.iter().map(|(path, parsed)| (path, parsed)));
        index.mark_modules_that_lead_out(files, &modules, &replaced);
        index
    }

    /// Sets `module_leads_out`, by the directories that the imports of `files` name. An import
    /// that names none can lead into a directory of `replaced`, whose own path is another; one
    /// whose path is not read can lead anywhere.
    fn mark_modules_that_lead_out<'a>(
        &mut self,
        files: impl Iterator<Item = (&'a String, &'a ParsedFile)>,
        modules: &GoModules,
        replaced: &BTreeSet<String>,
    ) {
        if modules.modules.is_empty() {
            return;
        }
        let mut imports: BTreeSet<(&str, Option<String>)> = BTreeSet::new();
        for (path, parsed) in files.filter(|(_, parsed)| parsed.language == Language::Go) {
            let specs = parsed.go_import_specs().into_iter();
            let root = modules.root_of(dir_of(path));
            imports.extend(specs.map(|spec| (root, spec.path)));
        }
        let out: BTreeSet<&str> = imports
            .iter()
            .filter(|(root, path)| {
                let Some(path) = path else { return true };
                let named = self.lookup(path).dirs;
                let in_place = || {
                    replaced
                        .iter()
                        .any(|old| modules::below(path, old).is_some())
                };
                named.iter().any(|dir| modules.root_of(dir) != *root)
                    || named.is_empty() && in_place()
            })
            .map(|(root, _)| *root)
            .collect();
        for (dir, facts) in &mut self.dirs {
            facts.module_leads_out = out.contains(modules.root_of(dir));
        }
    }

    fn add_file(&mut self, path: &str, parsed: &ParsedFile, outside: bool) {
        if parsed.language != Language::Go {
            return;
        }
        let parse_error = parsed.tree.root_node().has_error();
        let file = GoInventoryFile {
            base: base_of(path).to_string(),
            clause: package_clause(parsed),
            members: package_level_members(parsed),
            parse_error,
            boundary_disagreement: !parse_error && !parsed.go_boundary_agreed(),
            outside: outside.then(|| package_level_functions(parsed)),
            outside_build: outside.then(|| extract_go_file_profile(path, parsed).0),
        };
        let facts = self.dirs.entry(dir_of(path).to_string()).or_default();
        facts.files.push(file);
    }

    /// Whether an input the build did not read may hide, from the file `caller`, a directory
    /// the import path `path` names or a declaration of it.
    pub(crate) fn incomplete_for(&self, path: &str, caller: &str) -> bool {
        self.losses
            .values()
            .flat_map(|loss| &loss.reach)
            .any(|reach| reach.covers(path, caller))
    }

    /// The files whose package-level names are in scope in `caller`: those of its directory
    /// with its clause, a test file only for a test caller. (`visible` is an importer's view.)
    pub(crate) fn package_files(&self, caller: &str) -> impl Iterator<Item = &GoInventoryFile> {
        let clause = self.clause_of(caller).map(str::to_string);
        let test = caller.ends_with("_test.go");
        let files = self.dirs.get(dir_of(caller)).map(|facts| &facts.files);
        files.into_iter().flatten().filter(move |file| {
            go_reads(&file.base)
                && (test || !file.is_test())
                && (file.clause.is_none() || file.clause == clause)
        })
    }

    /// `incomplete_for` over the package of `caller` itself.
    pub(crate) fn package_incomplete_for(&self, caller: &str) -> bool {
        let own = self.dirs.get(dir_of(caller));
        let path = own.and_then(|d| d.import_path.as_ref().or(d.tail.as_ref()));
        self.incomplete_for(path.map_or("", String::as_str), caller)
    }

    /// Whether no import leads from the module of `dir` into another module of the repository,
    /// so that all that a file there can name in the repository is of its own module. Of another
    /// one Go may take a copy that is not here (`replace`, `vendor`, `go.work`).
    pub(crate) fn module_is_closed(&self, dir: &str) -> bool {
        self.dirs
            .get(dir)
            .is_some_and(|facts| !facts.module_leads_out)
    }

    /// Whether the directories are all of one module of the repository, so that Go takes each
    /// import among them from here.
    pub(crate) fn one_module<'a>(&self, dirs: impl IntoIterator<Item = &'a str>) -> bool {
        let mut roots = dirs
            .into_iter()
            .map(|dir| self.dirs.get(dir).map(|facts| &facts.module_root));
        roots
            .next()
            .flatten()
            .is_some_and(|first| roots.all(|root| root == Some(first)))
    }

    /// Whether every Go file of `dir` is in its inventory, but for the losses.
    pub(crate) fn directory_is_read(&self, dir: &str) -> bool {
        match &self.coverage {
            GoCoverage::Partial => false,
            GoCoverage::Full => true,
            GoCoverage::Review(read) => read.contains(dir),
        }
    }

    /// A standard library path has no dotted first segment and belongs to no
    /// module whose package identities were read in this repository.
    pub(crate) fn is_standard_library_path(&self, path: &str) -> bool {
        path.split('/')
            .next()
            .is_some_and(|first| !first.contains('.'))
            && !self
                .module_paths()
                .any(|module| below(path, module).is_some())
    }

    /// Module paths represented by the repository's package inventories.
    pub(crate) fn module_paths(&self) -> impl Iterator<Item = &str> {
        self.dirs
            .iter()
            .filter_map(|(dir, facts)| {
                let import = facts.import_path.as_deref()?;
                let relative = below(dir, &facts.module_root)?;
                if relative.is_empty() {
                    Some(import)
                } else {
                    import.strip_suffix(relative)?.strip_suffix('/')
                }
            })
            .filter(|path| !path.is_empty())
    }

    pub(crate) fn has_unique_package_path(&self, dir: &str) -> bool {
        self.dirs
            .get(dir)
            .and_then(|facts| facts.import_path.as_ref())
            .and_then(|path| self.by_path.get(path))
            .is_some_and(|dirs| matches!(dirs.as_slice(), [only] if only == dir))
    }

    /// Whether the whole package was read and every file parses and agrees with Go's boundaries.
    pub(crate) fn complete_package(&self, file: &str) -> bool {
        self.package_loaded(file)
            && self
                .package_files(file)
                .all(|entry| !entry.parse_error && !entry.boundary_disagreement)
    }

    /// Whether every file of the package of the Go file `file` was read into the graph. A
    /// syntax error in one is no reason to say no.
    pub(crate) fn package_loaded(&self, file: &str) -> bool {
        go_reads(base_of(file))
            && self.directory_is_read(dir_of(file))
            && !self.package_incomplete_for(file)
            && self
                .package_files(file)
                .all(|entry| entry.outside.is_none())
    }

    /// Whether a file of `dir`, of any build and test files included, declares a type with the
    /// name of a built-in one.
    pub(crate) fn declares_predeclared_type(&self, dir: &str) -> bool {
        let files = self
            .dirs
            .get(dir)
            .into_iter()
            .flat_map(|facts| &facts.files);
        files
            .filter(|file| go_reads(&file.base))
            .flat_map(|file| &file.members)
            .any(|member| member.kind == GoMemberKind::Type && predeclared(&member.name).is_some())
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

    /// The package clause of the Go file `path`.
    pub(crate) fn clause_of(&self, path: &str) -> Option<&str> {
        let facts = self.dirs.get(dir_of(path))?;
        let file = facts.files.iter().find(|f| f.base == base_of(path))?;
        file.clause.as_deref()
    }

    /// The files of `dir` that can be part of the package the caller imports from it: V(c, D)
    /// without its `documentation` files, which go ignores, and without its `main` files,
    /// which only the external test of a `main` package imports (`package main_test`, its own
    /// directory). Only a clause that was read counts; a build constraint alone proves nothing.
    pub(crate) fn importable<'a>(
        &'a self,
        dir: &str,
        caller: &str,
        caller_clause: Option<&str>,
    ) -> Vec<&'a GoInventoryFile> {
        let mut files = self.visible(dir, caller, caller_clause);
        let own_main = dir == dir_of(caller)
            && caller.ends_with("_test.go")
            && caller_clause == Some("main_test");
        files.retain(|f| {
            f.parse_error
                || match f.clause.as_deref() {
                    Some("documentation") => false,
                    Some("main") => own_main,
                    _ => true,
                }
        });
        files
    }

    /// V(c, D): the files of `dir` the Go caller file `caller` (clause `caller_clause`) can see.
    pub(crate) fn visible<'a>(
        &'a self,
        dir: &str,
        caller: &str,
        caller_clause: Option<&str>,
    ) -> Vec<&'a GoInventoryFile> {
        let Some(facts) = self.dirs.get(dir) else {
            return Vec::new();
        };
        let same_dir_test = caller.ends_with("_test.go") && dir_of(caller) == dir;
        facts
            .files
            .iter()
            .filter(|file| go_reads(&file.base) && (!file.is_test() || same_dir_test))
            .filter(|file| !(file.is_test() && file.clause.as_deref() == caller_clause))
            .collect()
    }
}

/// The unloaded siblings' texts, parsed for their inventory only.
fn parse_texts(siblings: &GoSiblings) -> Vec<(String, ParsedFile)> {
    use rayon::iter::ParallelIterator;
    let texts: Vec<_> = siblings.texts().collect();
    crate::build_pool::per_item(texts)
        .map(|(path, text)| {
            // Damaged text parses with error nodes; only a missing grammar fails, and the
            // loaded Go files were parsed with this one.
            let parsed = ParsedFile::parse(path, text, Language::Go).expect("the Go grammar");
            (path.clone(), parsed)
        })
        .collect()
}

#[cfg(test)]
#[path = "import_index_tests.rs"]
mod tests;
