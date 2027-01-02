//! Python bare-name calls with no binding in their own file (#1087).
//!
//! Python resolves a bare name in the enclosing scopes of its own file, then in builtins. The
//! cross-file rung (R5) matches a bare call to every same-named function of the repository, so
//! a builtin or an undefined name could bind an unrelated repository function. This module only
//! removes: R5 drops its Python candidates when the call is spelled at its source position as a
//! bare identifier (a source record whose call node's function child is that identifier, never
//! a record the indirect or callback resolvers synthesize) and the caller's file binds the
//! spelling nowhere (no binding form in any scope of the file names it, the census in
//! `extract.rs`). Every other site keeps the ladder's outcome (same targets, kind and
//! confidence).
//!
//! A file the census cannot read completely (a star import, a parse error, a non-ASCII
//! identifier, or any identifier token spelled `globals`, `locals`, `vars`, `exec`,
//! `execfile`, `eval`, `__import__`, `__builtins__`, `builtins` or `__dict__`, or both `sys`
//! and `modules`) makes no claim; the token belt is conservative, not a model of reflection.
//! Inside a class the compiler mangles a private name (`__x`, not ending in `__`) to
//! `_Class__x`: a private name bound inside a class also counts under its mangled spelling, and
//! a private call inside a class keeps the ladder's outcome. Reflective writes the file does
//! not spell (an alias of `globals` imported from another module, a name another module writes
//! into `builtins`) are outside the static-binding model.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use std::collections::BTreeSet;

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

pub(super) fn hook_off() -> bool {
    #[cfg(test)]
    {
        MAIN_LADDER.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// The binding census of one Python file, kept with its lexical scopes (`FileScopes`).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FileBindings {
    /// Set for every file the census read; a graph without it makes no claim.
    read: bool,
    /// The census cannot be read completely: the file makes no claim.
    opaque: bool,
    /// Every spelling a binding form names, private names inside a class also mangled.
    bound: BTreeSet<String>,
    /// Byte ranges of the outermost class definitions, where private names are mangled.
    classes: Vec<(usize, usize)>,
    /// Every call whose function is a bare identifier: its call node's bytes and the spelling,
    /// sorted.
    bare_calls: Vec<(usize, usize, String)>,
}

pub(super) fn file(parsed: &ParsedFile) -> FileBindings {
    extract::file(parsed)
}

pub(super) fn private(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}

impl FileBindings {
    /// The census read the file and nothing in it can bind a name out of sight.
    pub(super) fn complete(&self) -> bool {
        self.read && !self.opaque
    }

    /// The call node at `start..end` is a bare identifier spelled `name`.
    fn spelled(&self, start: usize, end: usize, name: &str) -> bool {
        self.bare_calls
            .binary_search_by(|(s, e, _)| (*s, *e).cmp(&(start, end)))
            .is_ok_and(|i| self.bare_calls[i].2 == name)
    }

    /// The bare call `name` at `start..end` is spelled there and the file never binds `name` as
    /// Python looks it up there.
    fn unbound(&self, start: usize, end: usize, name: &str) -> bool {
        let mangled = private(name) && self.classes.iter().any(|&(s, e)| s <= start && start < e);
        self.read
            && !self.opaque
            && !mangled
            && self.spelled(start, end, name)
            && !self.bound.contains(name)
    }
}

impl CallGraph {
    /// R5: the size of a bare-name call's cross-file pool, or 0 when the site is a Python source
    /// call spelled as that bare identifier whose file never binds the spelling and some
    /// candidate is Python (the site then drops as `UnknownName`).
    pub(crate) fn python_bare_pool_len(
        &self,
        site: &CallSite,
        name: &str,
        candidates: &[&FunctionId],
    ) -> usize {
        let drops = !hook_off()
            && site.origin == CallSiteOrigin::Source
            && site.qualifier.is_none()
            && Language::from_path(&site.caller.file) == Some(Language::Python)
            && candidates
                .iter()
                .any(|c| super::super::free::same_family(&site.caller.file, c))
            && self
                .python_local_names
                .get(&site.caller.file)
                .is_some_and(|f| f.bare.unbound(site.start_byte, site.end_byte, name));
        if drops {
            0
        } else {
            candidates.len()
        }
    }
}
