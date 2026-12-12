//! The shared inventory of the handler-parameter rule (lane 6 port, S1a): every Python file of
//! the repository parsed once, every skip record of the walk kept (selected or not), and path
//! existence on disk. Module lookups fail closed: a path the walk skipped that could supply the
//! module withholds the answer, so a skipped module is unavailable, never absent. A loaded source
//! whose census is `None` (a parse error node or a form Python rejects) is likewise unavailable to
//! a proof, not absent: it exists and its bindings are unknown.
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
    /// The query names no module of the repository: a relative import above the root, or an
    /// absolute import of nothing. Not a proof of absence.
    Unresolvable,
    /// A candidate is on disk but neither loaded nor skipped.
    NotInventoried { path: String },
    /// A directory that could hold a shadow could not be listed.
    Unlisted { path: String },
}

const NON_SOURCE: &[&str] = &[".so", ".pyd", ".pyc"];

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

    /// Whether `path` (repository-relative) exists on disk, a symlink counting as existing.
    pub fn on_disk(&self, path: &str) -> bool {
        self.root.join(path).symlink_metadata().is_ok()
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
        } else if parts.is_empty() {
            return ModuleLookup::Unavailable(Withheld::Unresolvable);
        }
        for hop in 1..parts.len() {
            match self.lookup(&parts[..hop].join("/"), true) {
                ModuleLookup::Unavailable(withheld) => return ModuleLookup::Unavailable(withheld),
                ModuleLookup::Source(path) if !path.ends_with("__init__.py") => {
                    return ModuleLookup::Unavailable(Withheld::NotPackage { path })
                }
                _ => {}
            }
        }
        self.lookup(&parts.join("/"), !module.is_empty())
    }

    /// One level: module at repository path `path` (`D/N`), its packages unchecked;
    /// `module_file` admits `D/N.py` as a candidate.
    fn lookup(&self, path: &str, module_file: bool) -> ModuleLookup {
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
        match self.root.join(path).symlink_metadata() {
            Ok(meta) if meta.is_dir() => ModuleLookup::Namespace(path.to_owned()),
            Ok(_) if !path.is_empty() => ModuleLookup::Unavailable(Withheld::NonSource {
                path: path.to_owned(),
            }),
            _ => ModuleLookup::Absent,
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
