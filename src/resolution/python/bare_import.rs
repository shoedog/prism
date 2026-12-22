//! Python bare-name calls with no binding in their own file (#1087).
//!
//! Python resolves a bare name in the enclosing scopes of its own file, then in builtins. The
//! cross-file rung (R5) matches a bare call to every same-named function of the repository, so
//! a builtin or an undefined name could bind an unrelated repository function. This module only
//! removes: R5 drops its Python candidates when the caller's file binds the spelling nowhere (no
//! binding form in any scope of the file names it, the census in `extract.rs`). Every other
//! site keeps the ladder's outcome (same targets, kind and confidence).
//!
//! A file the census cannot read completely (a star import, a parse error, a non-ASCII
//! identifier, a `globals()`/`locals()`/`vars()`/`exec`/`execfile` call or a
//! `sys.modules[__name__]` access) makes no claim. Inside a class the compiler mangles a
//! private name (`__x`, not ending in `__`) to `_Class__x`: a private name bound inside a class
//! also counts under its mangled spelling, and a private call inside a class keeps the ladder's
//! outcome. Reflective writes the census cannot spell (`(globals)()[..] = ..`, an alias of
//! `globals`, a write into `builtins`) are outside the static-binding model.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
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
}

pub(super) fn file(parsed: &ParsedFile) -> FileBindings {
    extract::file(parsed)
}

fn private(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}

impl FileBindings {
    /// The file never binds `name` as Python looks it up at byte `at`.
    fn unbound(&self, at: usize, name: &str) -> bool {
        let mangled = private(name) && self.classes.iter().any(|&(s, e)| s <= at && at < e);
        self.read && !self.opaque && !mangled && !self.bound.contains(name)
    }
}

impl CallGraph {
    /// R5: the size of a bare-name call's cross-file pool, or 0 when the caller is a positioned
    /// Python call whose file never binds the spelling and some candidate is Python (the site
    /// then drops as `UnknownName`).
    pub(crate) fn python_bare_pool_len(
        &self,
        site: &CallSite,
        name: &str,
        candidates: &[&FunctionId],
    ) -> usize {
        let drops = !hook_off()
            && site.qualifier.is_none()
            && site.start_byte < site.end_byte
            && Language::from_path(&site.caller.file) == Some(Language::Python)
            && candidates
                .iter()
                .any(|c| super::super::free::same_family(&site.caller.file, c))
            && self
                .python_local_names
                .get(&site.caller.file)
                .is_some_and(|f| f.bare.unbound(site.start_byte, name));
        if drops {
            0
        } else {
            candidates.len()
        }
    }
}
