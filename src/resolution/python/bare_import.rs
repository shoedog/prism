//! Import evidence for Python bare-name calls (#1087).
//!
//! Python resolves a bare name in the enclosing scopes of its own file, then in builtins. It
//! reaches a function of another file only through an import, so a cross-file bare-name edge
//! needs a `from M import N [as n]` binding visible at the call whose module resolves to an
//! indexed Python file defining `N` at module level, directly or through at most
//! [`MAX_HOPS`] re-export hops (an explicit or star import in that file). A file with a star
//! import makes no claim and keeps the existing route. The candidate pool and grade after the
//! gate stay those of the rung that runs (R5 over the call's spelling, or over the member's
//! spelling for a renamed import). Same-file definitions and non-Python callers are untouched.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId, ModuleBindingKind};
use crate::languages::Language;
use crate::resolution::{demoted, exact, free, DropReason, ResolutionKind, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

mod extract;
mod stdlib;

/// Re-export hops followed from the imported module towards the defining file.
const MAX_HOPS: usize = 4;

#[cfg(test)]
thread_local! {
    static MAIN_LADDER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam: run `f` with this module's resolution hooks off, so a resolution inside it is
/// the ladder's outcome before #1087 on the same graph.
#[cfg(test)]
pub(crate) fn main_ladder<R>(f: impl FnOnce() -> R) -> R {
    MAIN_LADDER.with(|on| on.set(true));
    let out = f();
    MAIN_LADDER.with(|on| on.set(false));
    out
}

fn hooks_off() -> bool {
    #[cfg(test)]
    {
        MAIN_LADDER.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Per-file import facts of every Python file, keyed by path.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ImportFacts {
    files: BTreeMap<String, FileImports>,
    /// Python file paths by module stem (`a/b.py` and `a/b/__init__.py` under `b`), built on
    /// first use and reset whenever `files` changes.
    #[serde(skip)]
    stems: OnceLock<BTreeMap<String, Vec<String>>>,
}

impl PartialEq for ImportFacts {
    fn eq(&self, other: &Self) -> bool {
        self.files == other.files
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FileImports {
    members: Vec<MemberImport>,
    /// Modules of the file's module-level `from M import *` statements.
    module_stars: Vec<String>,
    /// The file holds a `from M import *` anywhere.
    star: bool,
    /// Functions defined at module level (also under `if`/`try`), by name.
    module_defs: BTreeMap<String, Vec<FunctionId>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct MemberImport {
    /// The raw module text: `a.b`, `.a`, `..`, `.`.
    module: String,
    member: String,
    local: String,
    scope: Visible,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Visible {
    Module,
    /// Source bytes `[start, end)` minus the holes.
    Region {
        start: usize,
        end: usize,
        holes: Vec<(usize, usize)>,
    },
}

impl Visible {
    fn contains(&self, at: usize) -> bool {
        match self {
            Visible::Module => true,
            Visible::Region { start, end, holes } => {
                (*start..*end).contains(&at) && !holes.iter().any(|(s, e)| (*s..*e).contains(&at))
            }
        }
    }
}

pub(crate) fn extract<'a>(
    files: impl IntoIterator<Item = (&'a String, &'a ParsedFile)>,
) -> ImportFacts {
    ImportFacts {
        files: files
            .into_iter()
            .filter(|(_, parsed)| parsed.language == Language::Python)
            .map(|(path, parsed)| (path.clone(), extract::file(path, parsed)))
            .collect(),
        stems: OnceLock::new(),
    }
}

impl ImportFacts {
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        self.files.retain(|path, _| keep(path));
        self.stems = OnceLock::new();
    }

    pub(crate) fn extend(&mut self, other: ImportFacts) {
        self.files.extend(other.files);
        self.stems = OnceLock::new();
    }

    fn stems(&self) -> &BTreeMap<String, Vec<String>> {
        self.stems.get_or_init(|| {
            let mut stems: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for path in self.files.keys() {
                let module = path.strip_suffix(".py").unwrap_or(path);
                let module = module.strip_suffix("/__init__").unwrap_or(module);
                if module == "__init__" {
                    continue;
                }
                let stem = module.rsplit('/').next().unwrap_or(module);
                stems
                    .entry(stem.to_string())
                    .or_default()
                    .push(path.clone());
            }
            stems
        })
    }

    /// The indexed Python files module `module`, imported from `from`, can name.
    fn module_files(&self, module: &str, from: &str) -> Vec<&String> {
        let module = module.trim();
        let dir = from.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut candidates = Vec::new();
        if let Some(rest) = module.strip_prefix('.') {
            let rel = rest.trim_start_matches('.');
            let mut base = dir;
            for _ in 0..rest.len() - rel.len() {
                match base.rsplit_once('/') {
                    Some((up, _)) => base = up,
                    None if !base.is_empty() => base = "",
                    None => return Vec::new(),
                }
            }
            let rel = rel.replace('.', "/");
            if rel.is_empty() {
                candidates.push(join(base, "__init__.py"));
            } else {
                candidates.push(join(base, &format!("{rel}.py")));
                candidates.push(join(base, &format!("{rel}/__init__.py")));
            }
        } else {
            if module.split('.').any(str::is_empty) {
                return Vec::new();
            }
            let rel = module.replace('.', "/");
            let (file, package) = (format!("{rel}.py"), format!("{rel}/__init__.py"));
            if stdlib_rooted(module) {
                // Only the repository root or the importing script's own directory can shadow a
                // standard-library module.
                candidates.extend([file.clone(), package.clone()]);
                if !dir.is_empty() {
                    candidates.extend([join(dir, &file), join(dir, &package)]);
                }
            } else {
                let stem = module.rsplit('.').next().unwrap_or(module);
                let (file_tail, package_tail) = (format!("/{file}"), format!("/{package}"));
                return self
                    .stems()
                    .get(stem)
                    .into_iter()
                    .flatten()
                    .filter(|p| {
                        **p == file
                            || **p == package
                            || p.ends_with(&file_tail)
                            || p.ends_with(&package_tail)
                    })
                    .collect();
            }
        }
        candidates
            .iter()
            .filter_map(|c| self.files.get_key_value(c).map(|(path, _)| path))
            .collect()
    }
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() {
        rest.to_string()
    } else {
        format!("{dir}/{rest}")
    }
}

fn stdlib_rooted(module: &str) -> bool {
    let first = module.split('.').next().unwrap_or(module);
    stdlib::STDLIB.binary_search(&first).is_ok()
}

/// What the import evidence of a Python bare-name call permits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gate<'a> {
    /// Not a positioned Python bare-name call, or a binding proves the call's own spelling.
    Route,
    /// No binding proves a target, but the file has a star import: no claim.
    Star,
    /// Only renamed imports prove targets: exactly these definitions.
    Renamed(Vec<&'a FunctionId>),
    Drop(DropReason),
}

impl CallGraph {
    pub(crate) fn python_bare_gate(&self, site: &CallSite, name: &str) -> Gate<'_> {
        if site.qualifier.is_some()
            || site.start_byte >= site.end_byte
            || Language::from_path(&site.caller.file) != Some(Language::Python)
        {
            return Gate::Route;
        }
        let facts = self.python_bare_imports.files.get(&site.caller.file);
        let bindings: Vec<&MemberImport> = facts
            .into_iter()
            .flat_map(|f| &f.members)
            .filter(|b| b.local == name && b.scope.contains(site.start_byte))
            .collect();
        let mut proven = BTreeSet::new();
        for binding in &bindings {
            let mut visited = BTreeSet::new();
            self.proven_definitions(
                &binding.module,
                &binding.member,
                &site.caller.file,
                0,
                &mut visited,
                &mut proven,
            );
        }
        if proven.iter().any(|id| id.name == name) {
            Gate::Route
        } else if !proven.is_empty() {
            Gate::Renamed(proven.into_iter().collect())
        } else if facts.is_some_and(|f| f.star) {
            Gate::Star
        } else if bindings.is_empty() {
            Gate::Drop(DropReason::UnknownName)
        } else {
            Gate::Drop(DropReason::ImportExternal)
        }
    }

    /// The module-level functions `from module import member` reaches.
    fn proven_definitions<'a>(
        &'a self,
        module: &str,
        member: &str,
        from: &str,
        hops: usize,
        visited: &mut BTreeSet<String>,
        out: &mut BTreeSet<&'a FunctionId>,
    ) {
        let facts = &self.python_bare_imports;
        for file in facts.module_files(module, from) {
            let defined = self.module_functions(file, member);
            if !defined.is_empty() {
                out.extend(defined);
                continue;
            }
            if hops >= MAX_HOPS || !visited.insert(file.clone()) {
                continue;
            }
            let Some(hop) = facts.files.get(file) else {
                continue;
            };
            for binding in hop
                .members
                .iter()
                .filter(|b| b.scope == Visible::Module && b.local == member)
            {
                self.proven_definitions(
                    &binding.module,
                    &binding.member,
                    file,
                    hops + 1,
                    visited,
                    out,
                );
            }
            for star in &hop.module_stars {
                self.proven_definitions(star, member, file, hops + 1, visited, out);
            }
        }
    }

    /// The module-level defs of `name` in `file`. The name's last module binding must be the
    /// def or a plain assignment (`f = wrap(f)` under an `if` keeps the def as the static
    /// binding); a name with no module-level def proves nothing.
    fn module_functions(&self, file: &str, name: &str) -> Vec<&FunctionId> {
        let kind = self
            .module_bindings
            .get(file)
            .and_then(|bindings| bindings.get(name));
        if !matches!(
            kind,
            Some(ModuleBindingKind::FunctionDef | ModuleBindingKind::Assignment)
        ) {
            return Vec::new();
        }
        let Some(ids) = self.functions.get(name) else {
            return Vec::new();
        };
        let free = |id: &&FunctionId| id.file == file && !self.method_owners.contains_key(*id);
        let defs = self
            .python_bare_imports
            .files
            .get(file)
            .and_then(|f| f.module_defs.get(name));
        let at_module: Vec<&FunctionId> = ids
            .iter()
            .filter(free)
            .filter(|id| defs.is_some_and(|defs| defs.contains(id)))
            .collect();
        if at_module.is_empty() && matches!(kind, Some(ModuleBindingKind::FunctionDef)) {
            // The registered identity did not match: keep the file-level proof R4c uses.
            return ids.iter().filter(free).collect();
        }
        at_module
    }

    /// A call whose visible imports rename their members binds exactly the definitions those
    /// imports reach (Exact when one, NameOnly otherwise, as R4c grades), unless a same-file
    /// definition of the call's spelling takes R4.
    pub(crate) fn python_renamed_import_route<'a>(
        &'a self,
        site: &CallSite,
        caller: &FunctionId,
        name: &str,
    ) -> Option<ResolutionOutcome<'a>> {
        if hooks_off() {
            return None;
        }
        let renamed = self
            .python_bare_imports
            .files
            .get(&caller.file)?
            .members
            .iter()
            .any(|b| b.local == name && b.member != name);
        if !renamed {
            return None;
        }
        let Gate::Renamed(pool) = self.python_bare_gate(site, name) else {
            return None;
        };
        let same_file = self.functions.get(name).is_some_and(|ids| {
            free::candidates(ids, &self.method_owners)
                .iter()
                .any(|id| id.file == caller.file)
        });
        if same_file {
            return None;
        }
        Some(
            match pool.len() {
                1 => ResolutionOutcome::hit(exact(pool, ResolutionKind::ImportMember)),
                _ => ResolutionOutcome::hit(demoted(pool, ResolutionKind::ImportMember)),
            }
            .retain_family(&caller.file),
        )
    }

    /// R5 drops a Python bare-name call whose import evidence proves no target. A site with no
    /// candidate keeps R5's own drop reason.
    pub(crate) fn python_bare_drop(
        &self,
        site: &CallSite,
        name: &str,
        candidates: &[&FunctionId],
    ) -> Option<DropReason> {
        if candidates.is_empty() || hooks_off() {
            return None;
        }
        match self.python_bare_gate(site, name) {
            Gate::Drop(reason) => Some(reason),
            _ => None,
        }
    }

    /// Call-stats: a site the star-import rule kept on R5 that would otherwise drop.
    pub(crate) fn python_bare_star_kept(
        &self,
        site: &CallSite,
        outcome: &ResolutionOutcome<'_>,
    ) -> bool {
        outcome.resolved.iter().any(|c| {
            matches!(
                c.kind,
                ResolutionKind::FreeSingle | ResolutionKind::FreeMulti
            )
        }) && self.python_bare_gate(site, &site.callee_name) == Gate::Star
    }
}

/// R4c drops its pool when every matched file is one a standard-library module name cannot
/// reach (a file outside the repository root and the caller's directory); the site then meets
/// the import gate. A pool with any reachable file is kept whole, so nothing is promoted.
pub(crate) fn r4c_restrict<'a>(
    matched: Vec<&'a FunctionId>,
    module: &str,
    caller_file: &str,
) -> Vec<&'a FunctionId> {
    let module = module.trim();
    if hooks_off() || module.starts_with('.') || !stdlib_rooted(module) {
        return matched;
    }
    let rel = module.replace('.', "/");
    let dir = caller_file.rsplit_once('/').map_or("", |(dir, _)| dir);
    let reachable = |file: &str| {
        [format!("{rel}.py"), format!("{rel}/__init__.py")]
            .iter()
            .any(|c| file == c || (!dir.is_empty() && file == join(dir, c)))
    };
    if matched.iter().any(|id| reachable(&id.file)) {
        matched
    } else {
        Vec::new()
    }
}
