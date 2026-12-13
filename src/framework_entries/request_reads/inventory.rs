//! The shared inventory of the handler-parameter rule (lane 6 port, S1a): every Python file of
//! the repository parsed once, every skip record of the walk kept (selected or not), and path
//! existence on disk. Module lookups fail closed: a path the walk skipped that could supply the
//! module withholds the answer, so a skipped module is unavailable, never absent. A loaded source
//! without a certified census (including uncertain source text) is likewise unavailable to
//! a proof, not absent: it exists and its bindings are unknown. A module is answered as a source
//! only under a positive certificate (`Inventory::resolve`); every shape outside it withholds.
use super::module::censusable;
use crate::ast::ParsedFile;
use crate::repo_loader::{load_source_inventory, SkipReason, SkippedFile};
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One walk or submodule exclusion record. Only Python source paths are selected.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InventorySkip {
    pub path: String,
    pub reason: SkipReason,
    pub selected: bool,
}

pub struct Inventory {
    root: PathBuf,
    files: BTreeMap<String, ParsedFile>,
    skipped: Vec<InventorySkip>,
}

/// The answer to "which in-repository source is module `parts`".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleLookup {
    /// Exactly one loaded candidate: `D/N.py` or `D/N/__init__.py`.
    Source(String),
    /// No candidate, but `D/N` is a directory (a namespace portion; the caller rules).
    Namespace(String),
    Absent,
    Unavailable(Withheld),
}

/// Why a lookup is withheld instead of answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Withheld {
    /// The walk skipped an entry named like the module (any extension), or a directory above it.
    Skipped { path: String, reason: SkipReason },
    /// An entry named like the module that is neither the file `D/N.py` nor the directory `D/N`:
    /// another extension (`.so`, `.pyi`, `.json`, `N.x.py`, ...), an extensionless file, a
    /// symlink or another non-regular entry.
    NonSource { path: String },
    /// Both `D/N.py` and the directory `D/N` exist.
    Ambiguous,
    /// An entry of the package directory whose script shadow key (`shadow_key`) names the package
    /// or its initializer: `p/.x.so` keys `p`, so the script refuses every module through `p`.
    NativeShadow { path: String },
    /// The directory `D/N` holds an entry `.git` (a checked-out submodule's gitfile or an
    /// embedded repository): git tracks it as one gitlink with nothing under it, so the script
    /// refuses every module through it.
    Submodule { path: String },
    /// A package on the way (or the package of a relative import) is neither a package with
    /// its own `__init__.py` nor a certified namespace directory: a module file (`a.py` for
    /// `a.b`) or a directory with an `__init__` entry that is not a loaded `__init__.py`.
    NotPackage { path: String },
    /// A segment of the module path is not a plain segment (non-empty ASCII letters, digits and
    /// `_`) or is `__init__`: an empty segment, a dot or a non-ASCII name in a
    /// directory of a relative import, a malformed name.
    NotIdentifier { segment: String },
    /// The query names no module of the repository: a relative import above the root or from the
    /// root itself (the repository root is no package), or an absolute import of nothing. Not a
    /// proof of absence.
    Unresolvable,
    /// A loaded source on the way, or the module itself, has no certified census.
    NoCensus { path: String },
    /// A directory without `__init__` entry named like a native root (`fastapi`, `typing`, ...) at
    /// the repository root, as an absolute module or as the first package on any module's way: a
    /// namespace portion that could shadow it (the script's own rule).
    NativeNamespace { path: String },
    /// A candidate is on disk but neither loaded nor skipped.
    NotInventoried { path: String },
    /// A directory that could hold a shadow could not be listed.
    Unlisted { path: String },
}

/// The script inventory's `NATIVE_ROOTS`.
const NATIVE_ROOTS: &[&str] = &[
    "datetime",
    "decimal",
    "enum",
    "fastapi",
    "flask",
    "pydantic",
    "starlette",
    "typing",
    "typing_extensions",
    "uuid",
];

/// The suffixes of the script inventory's non-source entries (`fresh5.SourceInventory`).
const NATIVE_SUFFIXES: &[&str] = &[".so", ".pyd", ".pyc"];

/// The one entry of a directory named like a module: the file `N.py` or the directory `N`.
enum Entry {
    File(String),
    Directory(String),
}

impl Inventory {
    /// Keep every skip record. Exclude submodules from both the file map used for
    /// registrations and the paths that can supply a module.
    pub fn load(root: &Path) -> Result<Self> {
        let is_python = |path: &str| path.ends_with(".py");
        let mut loaded = load_source_inventory(root, &is_python, &[], ParsedFile::error_rate)?;
        let tag = |selected| {
            move |skip: SkippedFile| InventorySkip {
                path: skip.path,
                reason: skip.reason,
                selected,
            }
        };
        let mut skipped: Vec<_> = (loaded.skipped.into_iter().map(tag(true)))
            .chain(loaded.unselected.into_iter().map(tag(false)))
            .collect();
        super::submodules::exclude(root, &mut loaded.files, &mut skipped);
        skipped.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            root: root.to_path_buf(),
            files: loaded.files,
            skipped,
        })
    }

    pub fn files(&self) -> &BTreeMap<String, ParsedFile> {
        &self.files
    }

    pub fn skipped(&self) -> &[InventorySkip] {
        &self.skipped
    }

    /// Whether `path` (repository-relative) exists on disk, a symlink counting as existing, with
    /// every segment spelled exactly as listed (a case-insensitive file system is not a match).
    pub fn on_disk(&self, path: &str) -> bool {
        let mut directory = self.root.clone();
        for segment in path.split('/') {
            let listed = list(&directory).is_ok_and(|names| names.iter().any(|n| n == segment));
            if !listed {
                return false;
            }
            directory.push(segment);
        }
        true
    }

    /// Whether `path` may exist: on disk as `on_disk` answers, or under a directory on its way
    /// that cannot be listed (fail closed for a check that refuses when an entry exists); nothing
    /// is under a file.
    pub fn maybe_on_disk(&self, path: &str) -> bool {
        let mut directory = self.root.clone();
        for segment in path.split('/') {
            match list(&directory) {
                Ok(names) if names.iter().any(|n| n == segment) => directory.push(segment),
                Ok(_) => return false,
                Err(error) => return error.kind() != std::io::ErrorKind::NotADirectory,
            }
        }
        true
    }

    /// The script's `SourceInventory(module, level, importing)` and package-hop loop as a positive
    /// certificate: `importing` is the repository path of the importing file. A module path is a
    /// source only when every segment is plain, every package on the way (the kept directories of
    /// a relative import included) is a directory whose only entry of that name is itself and
    /// which either holds a loaded `__init__.py` with a census or has no `__init__` entry at all (a
    /// namespace hop; a first hop named like a native root withholds), and the leaf's only entry
    /// of that name is a loaded `N.py` or such a package. Every other answer withholds, except an
    /// absent name (no entry of any extension in a listed directory) and a namespace leaf.
    pub fn resolve(&self, module: &str, level: usize, importing: &str) -> ModuleLookup {
        let mut parts: Vec<&str> = Vec::new();
        if level > 0 {
            parts = importing.split('/').collect();
            parts.pop();
            if level > parts.len() {
                // Above the root, or the root itself: the repository root is no package.
                return ModuleLookup::Unavailable(Withheld::Unresolvable);
            }
            parts.truncate(parts.len() - (level - 1));
        }
        if !module.is_empty() {
            parts.extend(module.split('.'));
        }
        let Some((leaf, hops)) = parts.split_last() else {
            return ModuleLookup::Unavailable(Withheld::Unresolvable);
        };
        if let Some(segment) = parts.iter().find(|segment| !plain(segment)) {
            return ModuleLookup::Unavailable(Withheld::NotIdentifier {
                segment: (*segment).to_owned(),
            });
        }
        let mut directory = String::new();
        for (index, hop) in hops.iter().enumerate() {
            directory = match self.entry(&directory, hop) {
                Err(withheld) => return ModuleLookup::Unavailable(withheld),
                Ok(None) => return ModuleLookup::Absent,
                Ok(Some(Entry::File(path))) => {
                    return ModuleLookup::Unavailable(Withheld::NotPackage { path })
                }
                Ok(Some(Entry::Directory(path))) => match self.package(&path) {
                    Err(withheld) => return ModuleLookup::Unavailable(withheld),
                    Ok(None) if index == 0 && NATIVE_ROOTS.contains(hop) => {
                        return ModuleLookup::Unavailable(Withheld::NativeNamespace { path })
                    }
                    Ok(None) | Ok(Some(_)) => path,
                },
            };
        }
        match self.entry(&directory, leaf) {
            Err(withheld) => ModuleLookup::Unavailable(withheld),
            Ok(None) => ModuleLookup::Absent,
            Ok(Some(Entry::File(path))) if module.is_empty() => {
                ModuleLookup::Unavailable(Withheld::NotPackage { path })
            }
            Ok(Some(Entry::File(path))) => match self.census(path) {
                Ok(path) => ModuleLookup::Source(path),
                Err(withheld) => ModuleLookup::Unavailable(withheld),
            },
            Ok(Some(Entry::Directory(path))) => match self.package(&path) {
                Err(withheld) => ModuleLookup::Unavailable(withheld),
                Ok(Some(init)) => ModuleLookup::Source(init),
                Ok(None) if level == 0 && hops.is_empty() && NATIVE_ROOTS.contains(leaf) => {
                    ModuleLookup::Unavailable(Withheld::NativeNamespace { path })
                }
                Ok(None) => ModuleLookup::Namespace(path),
            },
        }
    }

    /// A loaded source with a census, or `NoCensus`.
    fn census(&self, path: String) -> Result<String, Withheld> {
        match self.files.get(&path).is_some_and(censusable) {
            true => Ok(path),
            false => Err(Withheld::NoCensus { path }),
        }
    }

    /// The package initializer of directory `path`: `Some` when its only `__init__` entry is a
    /// loaded `__init__.py` with a census, `None` when it has no `__init__` entry (a namespace).
    fn package(&self, path: &str) -> Result<Option<String>, Withheld> {
        match self.entry(path, "__init__")? {
            None => Ok(None),
            Some(Entry::Directory(path)) => Err(Withheld::NotPackage { path }),
            Some(Entry::File(init)) => self.census(init).map(Some),
        }
    }

    /// The one entry of `directory` whose stem (its name up to the first dot) is `stem`, as listed
    /// on disk with exact spelling: `None` when there is none, an error when the walk skipped one
    /// (or a directory above), when the directory cannot be listed, or when the entries are not
    /// exactly one regular, loaded `stem.py` or one real directory `stem` (`directory`).
    fn entry(&self, directory: &str, stem: &str) -> Result<Option<Entry>, Withheld> {
        let path = join(directory, stem);
        let stem_of = |name: &str| name.split('.').next() == Some(stem);
        if let Some(skip) = self.skipped.iter().find(|skip| {
            let skipped = normalized(&skip.path);
            let (parent, name) = skipped.rsplit_once('/').unwrap_or(("", skipped));
            covers(skipped, &path) || (parent == directory && stem_of(name))
        }) {
            return Err(Withheld::Skipped {
                path: skip.path.clone(),
                reason: skip.reason.clone(),
            });
        }
        let names = list(&self.root.join(directory)).map_err(|_| Withheld::Unlisted {
            path: directory.to_owned(),
        })?;
        let mut same: Vec<String> = names.into_iter().filter(|name| stem_of(name)).collect();
        same.sort();
        let module_file = format!("{stem}.py");
        if let Some(other) = same.iter().find(|n| **n != module_file && *n != stem) {
            return Err(Withheld::NonSource {
                path: join(directory, other),
            });
        }
        let name = match same.as_slice() {
            [] => return Ok(None),
            [name] => name,
            _ => return Err(Withheld::Ambiguous),
        };
        let entry = join(directory, name);
        let meta = std::fs::symlink_metadata(self.root.join(&entry)).ok();
        match (name == stem, meta) {
            (true, Some(meta)) if meta.is_dir() => self.directory(entry),
            (false, Some(meta)) if meta.is_file() && self.files.contains_key(&entry) => {
                Ok(Some(Entry::File(entry)))
            }
            (false, Some(meta)) if meta.is_file() => Err(Withheld::NotInventoried { path: entry }),
            _ => Err(Withheld::NonSource { path: entry }),
        }
    }

    /// A real directory named like a hop or the leaf, certified only when it holds no `.git` (a
    /// submodule) and no entry whose script shadow key (`shadow_key`) is the directory or its
    /// `__init__`. Every package and namespace directory on a module's way, the kept directories of
    /// a relative import included, and every package leaf passes here, so this is the script's
    /// shadow test (`D` or `D/__init__` is a key) over the keys of the directory's own entries;
    /// keys of the parent's entries that name `D` are entries of its stem (`entry`), and keys
    /// under a directory `D/__init__` make `D` no package (`NotPackage`).
    fn directory(&self, path: String) -> Result<Option<Entry>, Withheld> {
        let names =
            list(&self.root.join(&path)).map_err(|_| Withheld::Unlisted { path: path.clone() })?;
        if names.iter().any(|name| name == ".git") {
            return Err(Withheld::Submodule { path });
        }
        let init = join(&path, "__init__");
        let shadow = names
            .iter()
            .find(|name| shadow_key(&path, name).is_some_and(|key| key == path || key == init));
        match shadow {
            Some(name) => Err(Withheld::NativeShadow {
                path: join(&path, name),
            }),
            None => Ok(Some(Entry::Directory(path))),
        }
    }
}

/// The script inventory's shadow key of entry `name` of `directory` (`fresh5.SourceInventory`):
/// for a name ending `.so`, `.pyd` or `.pyc`, the directory joined with the name up to its first
/// dot, empty parts dropped (`p/m.cpython-313.so` keys `p/m`, `p/.x.so` keys `p`, a root `.x.so`
/// keys the empty path); `None` for every other name.
fn shadow_key(directory: &str, name: &str) -> Option<String> {
    if !NATIVE_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)) {
        return None;
    }
    let stem = name.split('.').next().unwrap_or_default();
    let parts: Vec<&str> = [directory, stem]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Some(parts.join("/"))
}

/// A plain segment: non-empty ASCII letters, digits and `_` (a leading digit is a directory
/// name of a relative import, never a dotted name the script splits), and not `__init__` (a
/// package's initializer is no module name).
fn plain(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b == b'_' || b.is_ascii_alphanumeric())
        && segment != "__init__"
}

/// The entry names of a directory; any listing error, mid-listing ones included, is the error.
fn list(directory: &Path) -> std::io::Result<Vec<String>> {
    std::fs::read_dir(directory)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect()
}

fn join(directory: &str, name: &str) -> String {
    match directory {
        "" => name.to_owned(),
        _ => format!("{directory}/{name}"),
    }
}

/// A skip record's path without its directory slash; `.` (an unreadable root entry) is the root.
fn normalized(path: &str) -> &str {
    match path.trim_end_matches('/') {
        "." => "",
        path => path,
    }
}

/// Whether skipped path `skipped` is `path` or a directory above it.
fn covers(skipped: &str, path: &str) -> bool {
    skipped.is_empty()
        || path == skipped
        || path
            .strip_prefix(skipped)
            .is_some_and(|rest| rest.starts_with('/'))
}
