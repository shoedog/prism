//! Slice L: resolution of a JS/TS call or JSX site whose callee is a `const` alias chain the
//! binder followed to a callable, an import local or a member of a namespace import.
//!
//! One predicate governs the slice: "the alias route produced a proven hit for this site",
//! exactly one Exact target through the terminal's own route (`js_ts_alias_route_hit`). Only
//! three things depend on it: the resolver returns that hit for the site's `Source` record, the
//! textual function-pointer path stands down for the site, and the callers index counts the site
//! once for that exact target. Where the predicate is false the site behaves exactly as a site
//! bound `MayCall("alias")` does on main: the same rungs, records, grades and drop reasons.
use super::routes::JsModuleRoute;
use crate::call_graph::ImportBinding;
use crate::resolution::{
    demoted, exact, CallGraph, CallSite, DropReason, FunctionId, ResolutionKind, ResolutionOutcome,
};

impl CallGraph {
    /// The JS/TS import-member route for one eligible member-import binding used at `site`:
    /// the typed export facts decide; zero candidates drop (an unshadowed import names that
    /// module's export, never a same-named global function), several demote.
    pub(crate) fn js_ts_import_member_outcome<'a>(
        &'a self,
        caller: &FunctionId,
        binding: &ImportBinding,
        site: &CallSite,
    ) -> ResolutionOutcome<'a> {
        // S1b-2b: a JS/TS member import whose name is not matchable (no member) binds nothing.
        let Some(member) = binding.member.as_deref() else {
            return ResolutionOutcome::dropped(DropReason::UnknownName);
        };
        match self.js_ts_import_member_candidates(caller, binding, member, site, false) {
            Err(drop) => ResolutionOutcome::dropped(drop),
            Ok(matched) => match matched.len() {
                0 => ResolutionOutcome::dropped(DropReason::UnknownName),
                1 => ResolutionOutcome::hit(exact(matched, ResolutionKind::ImportMember)),
                _ => ResolutionOutcome::hit(demoted(matched, ResolutionKind::ImportMember)),
            },
        }
    }

    /// The alias route for a site whose binder-proven binding is a followed alias: `Some` only
    /// for a proven hit (exactly one Exact target through the terminal's own route); `None`
    /// means the route proved nothing and the caller continues as main does for an unfollowed
    /// alias. Also read by the stand-down, `nav call-stats` and the callers consumers.
    pub(crate) fn js_ts_alias_route<'a>(
        &'a self,
        caller: &FunctionId,
        name: &str,
        site: &CallSite,
    ) -> Option<ResolutionOutcome<'a>> {
        use crate::call_graph::JsLocalBinding;
        let outcome = match &site.local_binding {
            JsLocalBinding::AliasCallable(t) => {
                Some(self.js_ts_local_callable(caller, name, t, site))
            }
            JsLocalBinding::AliasImport { local } => {
                self.js_ts_alias_import_outcome(caller, local, site)
            }
            JsLocalBinding::AliasNamespaceMember {
                module_path,
                member,
            } => self.js_ts_alias_member_outcome(module_path, member, site),
            JsLocalBinding::Returned { hook, path, .. } => {
                self.js_ts_returned_route(hook, path, site)
            }
            JsLocalBinding::Lazy {
                module_path,
                returned,
                ..
            } => {
                let outcome = returned
                    .as_ref()
                    .and_then(|(hook, path)| self.js_ts_returned_route(hook, path, site));
                outcome.or_else(|| {
                    if !site.jsx_element {
                        return None;
                    }
                    let file = &site.caller.file;
                    // A repository implementation is governed by the ordinary returned-value
                    // route, even when that route cannot prove what its lazy function returns.
                    if self
                        .js_ts_path_modules
                        .contains_key(&(file.clone(), "react".into()))
                        || matches!(
                            self.js_module_route(file, "react"),
                            Some(JsModuleRoute::File { .. })
                        )
                    {
                        return None;
                    }
                    self.js_ts_alias_member_outcome(module_path, "default", site)
                })
            }
            JsLocalBinding::RequireModule { .. } => self.js_ts_cjs_module_outcome(site),
            _ => None,
        }?;
        (outcome.drop.is_none()
            && matches!(
                outcome.resolved.as_slice(),
                [one] if one.confidence == crate::resolution::ResolutionConfidence::Exact
            ))
        .then_some(outcome)
    }

    /// Audit seam: the targets the alias route itself would prove for the site, read from the
    /// route directly (not through the public resolver). The rule test compares this with the
    /// public resolver's answer at every predicate-true site.
    #[doc(hidden)]
    pub fn audit_alias_route_targets(&self, site: &CallSite) -> Option<Vec<(FunctionId, String)>> {
        self.js_ts_alias_route(&site.caller, &site.callee_name, site)
            .map(|outcome| {
                outcome
                    .resolved
                    .iter()
                    .map(|r| (r.target.clone(), r.kind.as_str().to_string()))
                    .collect()
            })
    }

    /// The exact targets of a site whose public resolution came from the alias route (one
    /// `FunctionId` with its file, name and span), or `None` when the predicate is false.
    /// `#[doc(hidden)] pub` for the callers output, which must credit only the exact callee.
    #[doc(hidden)]
    pub fn js_ts_alias_route_outcome(&self, site: &CallSite) -> Option<Vec<FunctionId>> {
        self.alias_route_public_outcome(site)
            .map(|outcome| outcome.resolved.iter().map(|r| r.target.clone()).collect())
    }

    /// The public resolver's outcome for a followed binding, only when the resolver itself
    /// returned the alias route's hit for it (`via_alias_route`). Any answer produced before the
    /// alias arm (an intrinsic JSX tag, an installed owner, a pre-resolved target) is not one.
    fn alias_route_public_outcome(&self, site: &CallSite) -> Option<ResolutionOutcome<'_>> {
        if !site.local_binding.is_followed() {
            return None;
        }
        let outcome = self.resolve_call_site_full(site);
        outcome.via_alias_route.then_some(outcome)
    }

    /// The one predicate of the slice: the PUBLIC resolver's outcome for the site is the alias
    /// route's proven hit (`via_alias_route`). Reading it from the resolver, not from the route,
    /// makes "predicate true but the resolver answered otherwise" impossible for every return
    /// that precedes the alias arm, present and future. `#[doc(hidden)] pub` for the rule test.
    #[doc(hidden)]
    pub fn js_ts_alias_route_hit(&self, site: &CallSite) -> bool {
        self.alias_route_public_outcome(site).is_some()
    }

    /// A chain proven to end at the program-scope import local `local`: a direct call to
    /// `local` through the member-import route, without the caller-locals shadow guard on the
    /// site's own spelling (the binder already proved what the alias names). Proven only when
    /// the route yields exactly one source-backed target; otherwise `None`.
    fn js_ts_alias_import_outcome<'a>(
        &'a self,
        caller: &FunctionId,
        local: &str,
        site: &CallSite,
    ) -> Option<ResolutionOutcome<'a>> {
        let binding = self.import_bindings.get(&caller.file)?.iter().find(|b| {
            b.local == local
                && b.eligible
                && matches!(b.kind, crate::call_graph::ImportBindingKind::MemberImport)
        })?;
        let member = binding.member.as_deref()?;
        match self.js_ts_import_member_candidates(caller, binding, member, site, true) {
            Ok(ids) if ids.len() == 1 => Some(ResolutionOutcome::hit(exact(
                ids,
                ResolutionKind::ImportMember,
            ))),
            _ => None,
        }
    }

    /// A chain proven to end at member `member` of the namespace import of `module_path`:
    /// "member `m` of `P`'s namespace" is the named export `m` of `P`, so it resolves the way
    /// `import { m } from P` does: the relative module file, the per-export resolved facts, then
    /// the one function with that file, local name and span. The proof is per export and follows
    /// re-export chains as named imports do. It never uses the qualified-call stem match (R3's
    /// legacy fallback). A package or paths module, an unresolvable module, no entry, an entry
    /// without a span, a wrapped export at a non-JSX site, or anything short of one identity is
    /// not a proof: `None`.
    fn js_ts_alias_member_outcome<'a>(
        &'a self,
        module_path: &str,
        member: &str,
        site: &CallSite,
    ) -> Option<ResolutionOutcome<'a>> {
        let module_file = module_path
            .trim()
            .starts_with('.')
            .then(|| self.resolve_js_ts_member_module(module_path, &site.caller.file))
            .flatten()?;
        let resolved = self
            .js_ts_resolved_exports
            .get(&module_file)
            .and_then(|exports| exports.get(member))?;
        let (start, end) = resolved.span?;
        if resolved.wrapped && !site.jsx_element {
            return None;
        }
        let ids: Vec<&FunctionId> =
            self.functions
                .get(&resolved.local_name)
                .map_or_else(Vec::new, |ids| {
                    ids.iter()
                        .filter(|fid| {
                            fid.file == resolved.file
                                && !self.method_owners.contains_key(*fid)
                                && fid.start_line == start
                                && fid.end_line == end
                        })
                        .collect()
                });
        (ids.len() == 1).then(|| ResolutionOutcome::hit(exact(ids, ResolutionKind::ImportMember)))
    }
}
