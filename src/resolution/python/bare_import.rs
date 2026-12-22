//! Python bare-name calls with no repository binding (#1087).
//!
//! Python resolves a bare name in the enclosing scopes of its own file, then in builtins. The
//! cross-file rung (R5) matches a bare call to every same-named function of the repository, so
//! a builtin or an import from outside the repository could bind an unrelated repository
//! function. This module only removes: R5 drops its Python candidates when one of two closed
//! conditions holds, and every other site keeps the ladder's outcome (same targets, kind and
//! confidence).
//!
//! (i) The caller's file binds the spelling nowhere: no binding form in any scope of the file
//! names it (the census in `extract.rs`) and the file has no star import. The name is a
//! builtin or undefined.
//!
//! (ii) Every binding of the spelling in the caller's file is a `from M import name [as alias]`
//! whose module `M` names no repository file or directory at any depth (its dotted path is no
//! run of path components that ends at a directory or at a `.py` file's stem), and the file has
//! no star import. A relative module is matched by the path after its dots; `from . import x`
//! always matches.
//!
//! A file the census cannot read completely (a parse error, a non-ASCII identifier, a
//! `globals()`/`locals()`/`vars()`/`exec`/`execfile` call or a `sys.modules[__name__]`
//! access) makes no claim. Condition (ii) matches against every Python path of the repository
//! the graph can know: its indexed files, the files a scoped build was cut from, and the paths
//! the loader listed without parsing them (stamped on the parsed files, `ParsedFile::
//! python_repo_paths`); a view whose listing failed makes no claim under (ii).

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::languages::Language;
use crate::resolution::DropReason;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

mod extract;

#[cfg(test)]
thread_local! {
    static MAIN_LADDER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam: run `f` with this module's resolution hook off, so a resolution inside it is the
/// ladder's outcome before #1087 on the same graph.
#[cfg(test)]
pub(crate) fn main_ladder<R>(f: impl FnOnce() -> R) -> R {
    MAIN_LADDER.with(|on| on.set(true));
    let out = f();
    MAIN_LADDER.with(|on| on.set(false));
    out
}

fn hook_off() -> bool {
    #[cfg(test)]
    {
        MAIN_LADDER.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Binding facts of every Python file, keyed by path, and the repository paths beyond the
/// graph's indexed files that a module can name.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ImportFacts {
    files: BTreeMap<String, FileBindings>,
    /// Repository Python paths a loader listed or skipped without parsing.
    extra: BTreeSet<String>,
    /// A scoped build's other Python files. Not persisted: a scoped graph is never cached, and
    /// its bytes stay those of a build over the subset alone.
    #[serde(skip)]
    scope_extra: BTreeSet<String>,
    /// Some file came from a view whose repository listing failed: condition (ii) is off.
    unknown: bool,
    /// Every dotted run of the module universe, built on first use and reset on change.
    #[serde(skip)]
    runs: OnceLock<BTreeSet<String>>,
}

impl PartialEq for ImportFacts {
    fn eq(&self, other: &Self) -> bool {
        self.files == other.files && self.extra == other.extra && self.unknown == other.unknown
    }
}

/// The census of one Python file.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FileBindings {
    /// The census cannot be read completely: the file makes no claim.
    opaque: bool,
    /// Spellings bound by any form other than a `from` import.
    bound: BTreeSet<String>,
    /// Spellings bound by a `from` import, with each import's module.
    from_imports: BTreeMap<String, Vec<Module>>,
}

/// The module of a `from` import: the dotted path after its leading dots, or `None` when there
/// is none (`from . import x`) or it cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Module {
    path: Option<String>,
}

pub(crate) fn extract<'a>(
    files: impl IntoIterator<Item = (&'a String, &'a ParsedFile)>,
) -> ImportFacts {
    let mut facts = ImportFacts::default();
    let mut stamps = Stamps::default();
    for (path, parsed) in files {
        stamps.add(parsed);
        if parsed.language == Language::Python {
            facts.files.insert(path.clone(), extract::file(parsed));
        }
    }
    stamps.apply(&mut facts);
    facts
}

/// The distinct loader stamps of a file set (every file of one load shares one listing).
#[derive(Default)]
struct Stamps {
    listed: Vec<std::sync::Arc<BTreeSet<String>>>,
    unknown: bool,
}

impl Stamps {
    fn add(&mut self, parsed: &ParsedFile) {
        match parsed.python_repo_paths() {
            crate::ast::PythonRepoPaths::Indexed => {}
            crate::ast::PythonRepoPaths::Listed(paths) => {
                if !self
                    .listed
                    .iter()
                    .any(|seen| std::sync::Arc::ptr_eq(seen, paths))
                {
                    self.listed.push(paths.clone());
                }
            }
            crate::ast::PythonRepoPaths::Unknown => self.unknown = true,
        }
    }

    fn apply(self, facts: &mut ImportFacts) {
        for paths in self.listed {
            facts.extra.extend(paths.iter().cloned());
        }
        facts.unknown |= self.unknown;
    }
}

/// A loader that parsed part of the repository stamps its parsed Python files with the
/// repository's Python paths it did not parse (`listing` minus `files`), or `Unknown` when it
/// has no listing. Returns the stamp's cache identity, or `None` when nothing was stamped.
pub(crate) fn stamp_unparsed<'a>(
    files: &mut BTreeMap<String, ParsedFile>,
    listing: Option<impl IntoIterator<Item = &'a String>>,
) -> Option<String> {
    if !files.values().any(|p| p.language == Language::Python) {
        return None;
    }
    let (stamp, identity) = match listing {
        None => (crate::ast::PythonRepoPaths::Unknown, "unknown".to_string()),
        Some(listing) => {
            let unparsed: BTreeSet<String> = listing
                .into_iter()
                .filter(|path| path.ends_with(".py") && !files.contains_key(*path))
                .cloned()
                .collect();
            if unparsed.is_empty() {
                return None;
            }
            let mut hasher = Sha256::new();
            for path in &unparsed {
                hasher.update(path.as_bytes());
                hasher.update(b"\n");
            }
            let identity = format!("{:x}", hasher.finalize());
            let stamp = crate::ast::PythonRepoPaths::Listed(std::sync::Arc::new(unparsed));
            (stamp, identity)
        }
    };
    for parsed in files.values_mut() {
        if parsed.language == Language::Python {
            parsed.set_python_repo_paths(stamp.clone());
        }
    }
    Some(identity)
}

impl ImportFacts {
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        self.files.retain(|path, _| keep(path));
        self.runs = OnceLock::new();
    }

    pub(crate) fn extend(&mut self, other: ImportFacts) {
        self.files.extend(other.files);
        self.extra.extend(other.extra);
        self.scope_extra.extend(other.scope_extra);
        self.unknown |= other.unknown;
        self.runs = OnceLock::new();
    }

    /// A scoped build: its call graph indexes `subset`, the repository is `all`.
    pub(crate) fn widen(&mut self, all: &BTreeMap<String, ParsedFile>) {
        let mut stamps = Stamps::default();
        for (path, parsed) in all {
            if path.ends_with(".py") {
                self.scope_extra.insert(path.clone());
            }
            stamps.add(parsed);
        }
        for paths in stamps.listed {
            self.scope_extra.extend(paths.iter().cloned());
        }
        self.unknown |= stamps.unknown;
        self.runs = OnceLock::new();
    }

    fn runs(&self, indexed: &BTreeSet<String>) -> &BTreeSet<String> {
        self.runs.get_or_init(|| {
            let mut runs = BTreeSet::new();
            for path in indexed.iter().chain(&self.extra).chain(&self.scope_extra) {
                let Some(module) = path.strip_suffix(".py") else {
                    continue;
                };
                let mut parts: Vec<&str> = module.split('/').collect();
                if parts.last() == Some(&"__init__") {
                    parts.pop();
                }
                for start in 0..parts.len() {
                    for end in start + 1..=parts.len() {
                        runs.insert(parts[start..end].join("."));
                    }
                }
            }
            runs
        })
    }
}

impl CallGraph {
    /// R5: the drop reason of a positioned Python bare-name call whose Python candidates the
    /// two conditions remove, or `None` to keep the ladder's outcome.
    pub(crate) fn python_bare_drop(
        &self,
        site: &CallSite,
        name: &str,
        candidates: &[&FunctionId],
    ) -> Option<DropReason> {
        if hook_off()
            || site.qualifier.is_some()
            || site.start_byte >= site.end_byte
            || Language::from_path(&site.caller.file) != Some(Language::Python)
            || !candidates
                .iter()
                .any(|c| super::super::free::same_family(&site.caller.file, c))
        {
            return None;
        }
        let facts = &self.python_bare_imports;
        let file = facts.files.get(&site.caller.file)?;
        if file.opaque || file.bound.contains(name) {
            return None;
        }
        let Some(modules) = file.from_imports.get(name) else {
            return Some(DropReason::UnknownName); // (i)
        };
        if facts.unknown {
            return None;
        }
        let runs = facts.runs(&self.indexed_files);
        let in_repo = |m: &Module| m.path.as_ref().is_none_or(|p| runs.contains(p));
        (!modules.iter().any(in_repo)).then_some(DropReason::ImportExternal) // (ii)
    }
}
