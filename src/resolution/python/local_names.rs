//! Lexical evidence for Python bare-name calls, indexed by source position.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::languages::Language;
use crate::resolution::{DropReason, GoSatisfierMemo, ResolutionOutcome};
use std::collections::BTreeMap;

mod extract;

type ScopeId = usize;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FileScopes {
    // Ordered byte boundaries. Each scope applies until the next boundary.
    positions: Vec<(usize, Option<ScopeId>)>,
    scopes: Vec<Scope>,
    /// The file's binding census for R5 (#1087, `bare_import`).
    #[serde(default)]
    pub(super) bare: super::bare_import::FileBindings,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Scope {
    parent: Option<ScopeId>,
    in_class: bool,
    bindings: BTreeMap<String, Binding>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Binding {
    Local,
    Def(FunctionId),
    Class,
    // A global, import or mixed binding stops lookup without certifying a target.
    Keep,
    Nonlocal,
    // `nonlocal n` followed by a plain write: lookup defers, and the cell is stored to.
    NonlocalWrite,
    // `nonlocal n` followed by a def, class, import or del of `n`: stops lookup, cell is stored to.
    NonlocalKeep,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict<'a> {
    Local,
    Def(&'a FunctionId),
    Class,
}

impl FileScopes {
    pub(super) fn verdict(&self, at: usize, name: &str) -> Option<Verdict<'_>> {
        let idx = self.positions.partition_point(|&(start, _)| start <= at);
        let mut scope = &self.scopes[self.positions[..idx].last()?.1?];
        // Python mangles __x inside a class but leaves __x__ alone.
        if scope.in_class && name.starts_with("__") && !name.ends_with("__") {
            return None;
        }
        loop {
            match scope.bindings.get(name) {
                Some(Binding::Local) => return Some(Verdict::Local),
                Some(Binding::Def(id)) => return Some(Verdict::Def(id)),
                Some(Binding::Class) => return Some(Verdict::Class),
                Some(Binding::Keep | Binding::NonlocalKeep) => return None,
                Some(Binding::Nonlocal | Binding::NonlocalWrite) | None => {
                    scope = &self.scopes[scope.parent?]
                }
            }
        }
    }
}

pub(crate) fn extract<'a>(
    files: impl IntoIterator<Item = (&'a String, &'a ParsedFile)>,
) -> BTreeMap<String, FileScopes> {
    files
        .into_iter()
        .filter(|(_, parsed)| parsed.language == Language::Python)
        .map(|(path, parsed)| {
            // A file without scope facts still carries its census; its verdicts are `None`.
            let mut facts = extract::file(path, parsed).unwrap_or_default();
            facts.bare = super::bare_import::file(parsed);
            (path.clone(), facts)
        })
        .collect()
}

impl CallGraph {
    pub(crate) fn resolve_call_site_candidates_unfiltered<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> ResolutionOutcome<'a> {
        let binding = if site.qualifier.is_none() && site.start_byte < site.end_byte {
            self.python_local_names
                .get(&site.caller.file)
                .and_then(|file| file.verdict(site.start_byte, &site.callee_name))
        } else {
            None
        };
        if matches!(binding, Some(Verdict::Local | Verdict::Class)) {
            return ResolutionOutcome::dropped(DropReason::UnknownName);
        }
        let mut outcome = self.resolve_call_site_candidates_route(site, memo);
        if let Some(Verdict::Def(def)) = binding.filter(|_| !outcome.resolved.is_empty()) {
            outcome.resolved.retain(|candidate| candidate.target == def);
            if outcome.resolved.is_empty() {
                return ResolutionOutcome::dropped_with_telemetry(
                    DropReason::UnknownName,
                    outcome.telemetry,
                );
            }
        }
        outcome
    }
}
