//! What a Go qualifier that is proved a local rules out in the ladder (#1088, #1157).

use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::go::import_sites::GoSiteBinding;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::resolution::go::bare_call::declares_for;
use crate::resolution::{dir_of, free, ResolutionConfidence, ResolvedCallee};

impl CallGraph {
    pub(super) fn go_resolution_binding<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&'a GoSatisfierMemo<'_>>,
    ) -> Option<&'a GoSiteBinding> {
        if let Some(values) = memo.and_then(|memo| memo.method_values) {
            return values
                .files
                .get(&site.caller.file)?
                .sites
                .get(&(site.start_byte, site.end_byte));
        }
        self.go_import_facts.site_binding(site)
    }

    /// `q` of `q.F(..)` is a local, so it is no import.
    pub(in crate::resolution) fn go_is_local(
        &self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) -> bool {
        let binding = self.go_resolution_binding(site, memo);
        matches!(binding, Some(GoSiteBinding::Local(..)))
    }

    /// The written call `F(..)` calls a local `F` (a parameter, a variable, a receiver, a type
    /// parameter, a local type) that hides a function `F` of the caller's package. `ids` are the
    /// functions of that name. The record of an indirect call has the same span, but it names
    /// the function that the value is, so it is not asked. What the local holds is not looked up:
    /// that it has the name of the function proves nothing.
    pub(in crate::resolution) fn go_local_hides_function(
        &self,
        site: &CallSite,
        ids: &[FunctionId],
    ) -> bool {
        let caller = &site.caller.file;
        let span = (site.start_byte, site.end_byte);
        let facts = self.go_import_facts.files.get(caller);
        site.origin == CallSiteOrigin::Source
            && facts.is_some_and(|file| file.local_callees.contains(&span))
            && free::candidates(ids, &self.method_owners)
                .iter()
                .any(|id| declares_for(caller, &id.file))
    }

    /// `q` is a local other than the enclosing method's receiver, whatever its spelling.
    pub(in crate::resolution) fn go_is_other_local(
        &self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) -> bool {
        let binding = self.go_resolution_binding(site, memo);
        binding.is_some_and(GoSiteBinding::is_other_local)
    }

    /// Whether the rung of the method's own receiver answers for `q`. A local that hides the
    /// receiver leaves it when it has a type of its own; without one the rung's answer stays,
    /// as a guess (`NameOnly`).
    pub(in crate::resolution) fn is_self_qualifier(
        &self,
        site: &CallSite,
        q: &str,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) -> bool {
        let receiver = self.receiver_vars.get(&site.caller).map(String::as_str) == Some(q);
        if !receiver && !matches!(q, "self" | "this" | "cls") {
            return false;
        }
        !self.go_is_other_local(site, memo) || (receiver && site.receiver_type.is_none())
    }

    /// What the lookup of `q` as the name of a type found. A local is no type: a method of the
    /// caller's package or of one its file imports stays as a guess (`NameOnly`), because a
    /// variable is often named after its type; any other is dropped.
    pub(in crate::resolution) fn go_type_or_guess<'a>(
        &'a self,
        site: &CallSite,
        qualifier: &str,
        name: &str,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) -> Option<Vec<ResolvedCallee<'a>>> {
        let mut found = self.owner_lookup(&site.caller, qualifier, name)?;
        if !self.go_is_local(site, memo) {
            return Some(found);
        }
        let file = &site.caller.file;
        let facts = &self.go_import_facts;
        found.retain(|callee| {
            let dir = dir_of(&callee.target.file);
            let imports = facts.files.get(file);
            let mut paths = imports.into_iter().flat_map(|f| &f.specs);
            dir == dir_of(file)
                || paths.any(|spec| {
                    let path = spec.path.as_deref();
                    path.is_some_and(|p| facts.index.lookup(p).dirs.iter().any(|d| d == dir))
                })
        });
        for callee in &mut found {
            callee.confidence = ResolutionConfidence::NameOnly;
        }
        (!found.is_empty()).then_some(found)
    }
}
