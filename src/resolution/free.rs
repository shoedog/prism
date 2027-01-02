//! Shared admission for free-function candidate pools.
use crate::{
    call_graph::FunctionId,
    languages::{same_language_family, Language},
};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "free_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "family_tests.rs"]
mod family_tests;

pub(super) fn same_family(caller_file: &str, candidate: &FunctionId) -> bool {
    // Same-file lookup retains its existing behavior, including explicit-language
    // ParsedFile callers whose paths have no recognized extension.
    caller_file == candidate.file
        || match (
            Language::from_path(caller_file),
            Language::from_path(&candidate.file),
        ) {
            (Some(caller), Some(callee)) => same_language_family(caller, callee),
            _ => false,
        }
}

pub(super) fn candidates<'a>(
    ids: &'a [FunctionId],
    owners: &BTreeMap<FunctionId, String>,
) -> Vec<&'a FunctionId> {
    ids.iter()
        .filter(|fid| !owners.contains_key(*fid))
        .collect()
}

// Admission runs after the legacy rung has selected targets and confidence.
// A removed candidate is neither evidence of uniqueness nor permission to try
// a broader rung. This also preserves Go profile partitions and telemetry.
//
// Method rungs (R1 `T::m`, R3b qualifier owner, R4b implicit-this, the
// self/receiver-variable and recovered-receiver owner lookups, R6) pool owners
// from `CallGraph::methods`/`functions` without a language key, so they are
// admitted once, on the public full-resolution result (`admit_and_filter_family`,
// called by `resolve_call_site_full` in `resolution/js_ts/anonymous.rs` and its Go-memo twin): the rung, kind and confidence are
// the unfiltered pool's, foreign-family targets are then removed, and a pool
// left empty refuses with no later rung consulted (#585).
impl super::CallGraph {
    pub(super) fn cross_file_free_candidates<'a>(
        &'a self,
        caller: &FunctionId,
        name: &str,
    ) -> Vec<&'a FunctionId> {
        // A spelling alone gains no certainty when overloads leave the pool.
        self.functions_with_overloads_for(caller, name)
            .into_iter()
            .flatten()
            .filter(|fid| {
                !self.method_owners.contains_key(*fid) && !self.static_for(caller, &fid.file, name)
            })
            .collect()
    }

    /// The one tail every public full resolution ends with: anonymous-callable admission
    /// first, then the language-family filter. The order is load-bearing. Admission clears a
    /// multi-target pool at a site it cannot prove, so filtering first could narrow
    /// `{same-family, foreign}` to one target that admission would then keep as a NameOnly edge
    /// main drops (an addition). Both `CallGraph::resolve_call_site_full` and
    /// `GoSatisfierMemo::resolve_call_site_full` call this, so they cannot drift.
    pub(crate) fn admit_and_filter_family<'a>(
        &'a self,
        site: &super::CallSite,
        outcome: super::ResolutionOutcome<'a>,
    ) -> super::ResolutionOutcome<'a> {
        let outcome = self.admit_anonymous_exact(site, outcome);
        let outcome = self.js_ts_argument_follow(site, outcome);
        let outcome = outcome.retain_family(&site.caller.file);
        let outcome = self.admit_python_name_read(site, outcome);
        let outcome = self.refuse_python_accessors(outcome);
        let outcome = self.admit_python_class_method(site, outcome);
        let outcome = self.admit_python_super_call(site, outcome);
        let outcome = self.admit_super_call(site, outcome);
        let outcome = self.admit_cpp_member_call(site, outcome);
        let mut outcome = self.weigh_cpp_overloads(site, outcome);
        self.demote_cross_file_cpp_templates(site, &mut outcome);
        self.doubt_cpp_rivals(site, &mut outcome);
        let outcome = self.refuse_multi_occurrence(site, outcome);
        self.refuse_python_overload_stubs(site, outcome)
    }

    /// A site inside a Rust file that was populated as more than one module occurrence
    /// (`ScopeGraph::multi_occurrence_files`) cannot be tied to one occurrence, so what
    /// depends on the occurrence (`super::`, a child module, a parent import) must not
    /// bind: it keeps only targets in its own file, and only for an unqualified callee (a
    /// `crate::`/`super::`/module path can mean a different item per occurrence) (#765).
    fn refuse_multi_occurrence<'a>(
        &self,
        site: &super::CallSite,
        outcome: super::ResolutionOutcome<'a>,
    ) -> super::ResolutionOutcome<'a> {
        let Some(graph) = self.scope_graph.as_ref() else {
            return outcome;
        };
        if graph.multi_occurrence_files.is_empty()
            || outcome.resolved.is_empty()
            || (!site.callee_name.contains("::")
                && outcome
                    .resolved
                    .iter()
                    .all(|r| r.target.file == site.caller.file))
        {
            return outcome;
        }
        let in_multi = graph
            .file_paths
            .get(&site.caller.file)
            .is_some_and(|id| graph.multi_occurrence_files.contains(id));
        if in_multi {
            super::ResolutionOutcome::dropped(super::DropReason::UnknownName)
        } else {
            outcome
        }
    }

    /// #891 (D2): a cross-file R5 `free_single` hit from a caller parsed as JS/TS/TSX names its
    /// target by spelling only (another script's global of the name can be the real target).
    pub(crate) fn js_ts_foreign_free_single(
        &self,
        site: &super::CallSite,
        callee: &super::ResolvedCallee<'_>,
    ) -> bool {
        callee.kind == super::ResolutionKind::FreeSingle
            && callee.target.file != site.caller.file
            && self.js_anonymous.parsed_js_family(&site.caller.file)
    }

    /// The grade a resolved callee reports: NameOnly, with the same kind and target, for the
    /// JS/TS answers that only a spelling chose (`js_ts_foreign_free_single`,
    /// `js_ts_member_name_guess`, `js_ts_argument_name`; owner decision 2026-10-13: demote, do not
    /// drop). Only the reported
    /// call grade changes: the data-flow builder decides by the binding grade
    /// (`resolve_call_site_binding`) and every DataFlow edge keeps main's label.
    pub(crate) fn reported_confidence(
        &self,
        site: &super::CallSite,
        callee: &super::ResolvedCallee<'_>,
    ) -> super::ResolutionConfidence {
        if self.js_ts_foreign_free_single(site, callee)
            || self.js_ts_member_name_guess(site, callee)
            || self.js_ts_argument_name(site, callee)
        {
            super::ResolutionConfidence::NameOnly
        } else {
            callee.confidence
        }
    }

    /// `resolve_call_site`'s targets taken from the binding outcome (#891).
    pub(crate) fn resolve_call_site_binding_targets(
        &self,
        site: &super::CallSite,
    ) -> Vec<super::ResolvedCallee<'_>> {
        super::filter_func_value_fanout(self.resolve_call_site_binding(site).resolved)
    }

    /// The reported outcome of a binding outcome (`reported_confidence` per callee).
    pub(crate) fn report<'a>(
        &self,
        site: &super::CallSite,
        mut outcome: super::ResolutionOutcome<'a>,
    ) -> super::ResolutionOutcome<'a> {
        for callee in &mut outcome.resolved {
            callee.confidence = self.reported_confidence(site, callee);
        }
        outcome
    }
}

impl super::ResolutionOutcome<'_> {
    pub(crate) fn retain_family(mut self, caller_file: &str) -> Self {
        if !self.resolved.is_empty() {
            self.resolved.retain(|r| same_family(caller_file, r.target));
            if self.resolved.is_empty() {
                self.drop = Some(super::DropReason::UnknownName);
            }
        }
        self
    }
}

use super::go_visible_value_candidates;

/// P5 (Go func-value callbacks, S2): resolve a bare identifier used as a
/// VALUE (not a call) to the unique in-repo free function it names, using the
/// SAME same-package/import conventions as ordinary Go name resolution
/// (R4/R4.5) — same-file wins, else a single same-directory (package) free
/// function. Deliberately stops there: "NEVER bare cross-package name
/// matching" (spec-review MAJOR) means we do not fall through to a
/// repo-wide/FreeMulti search the way R5 does for calls.
pub fn resolve_go_bare_value_ref(
    functions: &BTreeMap<String, Vec<FunctionId>>,
    method_owners: &BTreeMap<FunctionId, String>,
    go_file_profiles: &BTreeMap<String, crate::resolution::go::build_profile::GoBuildProfile>,
    ambiguous_counter: &mut usize,
    caller_file: &str,
    name: &str,
) -> Option<FunctionId> {
    let ids = functions.get(name)?;
    let free = candidates(ids, method_owners);
    let local: Vec<&FunctionId> = free
        .iter()
        .copied()
        .filter(|f| f.file == caller_file)
        .collect();
    if local.len() == 1 {
        return Some(local[0].clone());
    }
    if !local.is_empty() {
        return None; // >1 same-file free fn of this name: ambiguous, not our problem to disambiguate
    }
    let same_pkg: Vec<&FunctionId> = free
        .iter()
        .copied()
        .filter(|f| super::go::bare_call::declares_for(caller_file, &f.file))
        .collect();
    let raw_ambiguous = same_pkg.len() > 1;
    if raw_ambiguous {
        *ambiguous_counter += 1;
    }
    let same_pkg = go_visible_value_candidates(caller_file, &same_pkg, go_file_profiles);
    if same_pkg.len() == 1 {
        let (target, exact_allowed) = same_pkg[0];
        // A foreign-only result is refused, not an ambiguous Go value.
        if !same_family(caller_file, target) {
            return None;
        }
        if !exact_allowed {
            if !raw_ambiguous {
                *ambiguous_counter += 1;
            }
            return None;
        }
        return Some(target.clone());
    }
    None
}
