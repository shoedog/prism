//! The shared inventory of the handler-parameter rule (lane 6 port, S1a): every Python file of
//! the repository parsed once, every skip record of the walk kept (selected or not), and path
//! existence on disk. Module lookups fail closed: a path the walk skipped that could supply the
//! module withholds the answer, so a skipped module is unavailable, never absent. A loaded source
//! whose census is `None` (a parse error node or a form Python rejects) is likewise unavailable to
//! a proof, not absent: it exists and its bindings are unknown.
use super::module::censusable;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::repo_loader::{load_source_inventory, SkipReason, SkippedFile};
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One skip record of the walk; `selected` when its path is a Python source path.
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
    /// The walk skipped a candidate, `D/N` itself, or an ancestor directory of it.
    Skipped { path: String, reason: SkipReason },
    /// An extension module or bytecode file (`.so`, `.pyd`, `.pyc`) or a non-directory entry
    /// named exactly `D/N` could supply the module.
    NonSource { path: String },
    /// Both `D/N.py` and `D/N/__init__.py` are loaded.
    Ambiguous,
    /// A package on the way to the module is a module file (`a.py` for `a.b`), so the import
    /// cannot be answered from the inventory.
    NotPackage { path: String },
    /// The query names no module of the repository: a relative import above the root, the
    /// root itself, or an absolute import of nothing. Not a proof of absence.
    Unresolvable,
    /// A loaded source on the way, or the module itself, has no census (a parse error node or a
    /// form Python rejects): the script cannot load it either.
    NoCensus { path: String },
    /// A directory without `__init__.py` named like a native root (`fastapi`, `typing`, ...) at the
    /// repository root: a namespace portion that could shadow it (the script's own rule).
    NativeNamespace { path: String },
    /// A candidate is on disk but neither loaded nor skipped.
    NotInventoried { path: String },
    /// A directory that could hold a shadow could not be listed.
    Unlisted { path: String },
}

const NON_SOURCE: &[&str] = &[".so", ".pyd", ".pyc"];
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

impl Inventory {
    /// Walk `root` once and parse every Python file, keeping every skip record.
    pub fn load(root: &Path) -> Result<Self> {
        let is_python = |path: &str| Language::from_path(path) == Some(Language::Python);
        let loaded = load_source_inventory(root, &is_python, &[], ParsedFile::error_rate)?;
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

    /// The script's `SourceInventory(module, level, importing)` with the withholding rule:
    /// `importing` is the repository path of the importing file. Every package on the way is
    /// looked up too, and a withheld package withholds the module.
    pub fn resolve(&self, module: &str, level: usize, importing: &str) -> ModuleLookup {
        let mut parts: Vec<&str> = if module.is_empty() {
            Vec::new()
        } else {
            module.split('.').collect()
        };
        if level > 0 {
            let mut base: Vec<&str> = importing.split('/').collect();
            base.pop();
            if level - 1 > base.len() {
                return ModuleLookup::Unavailable(Withheld::Unresolvable);
            }
            base.truncate(base.len() - (level - 1));
            base.extend(parts);
            parts = base;
        }
        if parts.is_empty() {
            return ModuleLookup::Unavailable(Withheld::Unresolvable);
        }
        if parts.contains(&"") {
            // `a..b`, `.a`, `a.`: no module is spelled so (the script's inventory finds none).
            return ModuleLookup::Absent;
        }
        for hop in 1..parts.len() {
            match self.lookup(&parts[..hop].join("/"), true, hop == 1) {
                ModuleLookup::Unavailable(withheld) => return ModuleLookup::Unavailable(withheld),
                ModuleLookup::Source(path)
                    if path != "__init__.py" && !path.ends_with("/__init__.py") =>
                {
                    return ModuleLookup::Unavailable(Withheld::NotPackage { path })
                }
                ModuleLookup::Source(path) if !self.has_census(&path) => {
                    return ModuleLookup::Unavailable(Withheld::NoCensus { path })
                }
                _ => {}
            }
        }
        let absolute = level == 0 && parts.len() == 1;
        match self.lookup(&parts.join("/"), !module.is_empty(), absolute) {
            ModuleLookup::Source(path) if !self.has_census(&path) => {
                ModuleLookup::Unavailable(Withheld::NoCensus { path })
            }
            answer => answer,
        }
    }

    fn has_census(&self, path: &str) -> bool {
        self.files.get(path).is_some_and(censusable)
    }

    /// One level: module at repository path `path` (`D/N`), its packages unchecked;
    /// `module_file` admits `D/N.py` as a candidate; `top` applies the native-root namespace rule
    /// (an absolute probe of a first segment).
    fn lookup(&self, path: &str, module_file: bool, top: bool) -> ModuleLookup {
        let init = join(path, "__init__.py");
        let candidates: Vec<String> = match module_file {
            true => vec![format!("{path}.py"), init],
            false => vec![init],
        };
        if let Some(skip) = self.skipped.iter().find(|skip| {
            let skipped = normalized(&skip.path);
            skip.reason != SkipReason::Hidden
                && (covers(skipped, path) || candidates.iter().any(|c| c == skipped))
        }) {
            return ModuleLookup::Unavailable(Withheld::Skipped {
                path: skip.path.clone(),
                reason: skip.reason.clone(),
            });
        }
        if let Some(withheld) = self.non_source(path) {
            return ModuleLookup::Unavailable(withheld);
        }
        let mut loaded = Vec::new();
        for candidate in candidates {
            if self.files.contains_key(&candidate) {
                loaded.push(candidate);
            } else if self.on_disk(&candidate) {
                return ModuleLookup::Unavailable(Withheld::NotInventoried { path: candidate });
            }
        }
        match loaded.len() {
            0 => {}
            1 => return ModuleLookup::Source(loaded.remove(0)),
            _ => return ModuleLookup::Unavailable(Withheld::Ambiguous),
        }
        if !self.on_disk(path) {
            return ModuleLookup::Absent;
        }
        let path = path.to_owned();
        match self.root.join(&path).symlink_metadata() {
            Ok(meta) if meta.is_dir() && top && NATIVE_ROOTS.contains(&path.as_str()) => {
                ModuleLookup::Unavailable(Withheld::NativeNamespace { path })
            }
            Ok(meta) if meta.is_dir() => ModuleLookup::Namespace(path),
            _ => ModuleLookup::Unavailable(Withheld::NonSource { path }),
        }
    }

    /// `D/N.*.so`-style files beside the module, or `D/N/__init__.*.so` inside it.
    fn non_source(&self, path: &str) -> Option<Withheld> {
        let (directory, name) = match path.rsplit_once('/') {
            Some((directory, name)) => (directory, name),
            None => ("", path),
        };
        let mut probes = vec![(path, "__init__")];
        if !path.is_empty() {
            probes.push((directory, name));
        }
        for (directory, stem) in probes {
            let names = match list(&self.root.join(directory)) {
                Ok(names) => names,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => continue,
                Err(_) => {
                    return Some(Withheld::Unlisted {
                        path: directory.to_owned(),
                    })
                }
            };
            for file_name in names {
                let leading = file_name.split('.').next().unwrap_or("");
                if leading == stem && NON_SOURCE.iter().any(|ext| file_name.ends_with(ext)) {
                    return Some(Withheld::NonSource {
                        path: join(directory, &file_name),
                    });
                }
            }
        }
        None
    }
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
