//! `x.M()` on a struct that has `M` from an embedded interface `I` (#1257). Go runs `x.I.M()`,
//! so the answer is the one of a call through a named field of the type `I`, or no answer.
//!
//! It is given only when every line is proved:
//!
//! - S the promotion snapshot selects `I` for `M`: the shallowest supplier, in every build. No
//!   method, field or embed of that name stands above or beside it, and every embed at its depth
//!   or above was read. One way leads to `I`, counted by the fields and not by the types.
//! - B the struct, each struct on the way and `I` have one declaration each in any build, every
//!   build of the caller compiles them, and no `_test.go` file adds an `M` on the way.
//! - M the caller, those structs and `I` are of one module, and each embed names its type through
//!   an import that was resolved. Of another module Go may take a copy that is not here.
//! - T no type that the caller can meet may implement `I` with an `M` that the answer does not
//!   have, because its methods were read in part only (`partly_read`).
//! - K today's answer has no certain target, and each possible one that the new answer does not
//!   have belongs to a type that cannot implement `I`.
//!
//! Known limits, the same as for the named field: an implementer that only a `_test.go` file
//! declares, and a method body of a build that the caller's file does not decide.

mod partly_read;

pub(super) use partly_read::PartlyReadTypes;

use super::owner_partition::GoOwnerReferenceMode;
use super::promoted_route::paths_cover_caller;
use super::promoted_snapshot::{
    consult_promoted_snapshot_method, GoPromotedSnapshotMethodConsult as Consult,
};
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::{
    dir_of, GoOwnerIdentity, ResolutionConfidence, ResolutionOutcome, ResolvedCallee,
};
use std::collections::BTreeSet;

impl CallGraph {
    /// The embedded interface that a call of `method` on the struct `owner` runs through: lines S,
    /// B and M.
    pub(crate) fn go_supplying_interface<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> Option<&'a GoOwnerIdentity> {
        let snapshot = self.go_promoted_selector_snapshot();
        let methods = &self.go_method_declarations;
        let Consult::Interface(declared) =
            consult_promoted_snapshot_method(snapshot, methods, owner, method)
        else {
            return None;
        };
        let interface = &declared.first()?.interface;
        // A private method is one of the package that writes it.
        let of_caller = |file: &str| self.go_same_package(file, caller_file);
        if !declared.iter().all(|one| {
            one.interface == *interface
                && (method.starts_with(char::is_uppercase) || of_caller(&one.defining_file))
        }) {
            return None;
        }
        let way = self.go_one_way_to(owner, interface)?;
        let levels = self.go_embed_levels(owner, way.len());
        let aliased = snapshot
            .alias_method_owners(&self.go_declaration_kind_index, methods, method)
            .is_some_and(|aliases| levels.iter().any(|level| aliases.include_one_of(level)));
        let types = || way.iter().copied().chain([interface]);
        let index = &self.go_import_facts.index;
        let proved = !aliased
            && !self.go_test_file_declares(&levels, method, None)
            && types().all(|ty| self.go_sole_declaration(ty).is_some())
            && self.go_embeds_are_read(&levels)
            && paths_cover_caller(
                &self.go_file_profiles,
                index,
                caller_file,
                declared.iter().map(|one| &one.required_profiles),
            )
            && types()
                .zip(types().skip(1))
                .all(|(from, to)| self.go_embed_is_named(from, to))
            && index.one_module(
                types()
                    .map(|ty| ty.package_dir.as_str())
                    .chain([dir_of(caller_file)]),
            );
        proved.then_some(interface)
    }

    /// The structs from `owner` down to the one that embeds `interface`, if one shortest way
    /// leads there.
    fn go_one_way_to<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        interface: &GoOwnerIdentity,
    ) -> Option<Vec<&'a GoOwnerIdentity>> {
        let owners = &self.go_promoted_selector_snapshot().interface_owners;
        let mut ways = vec![vec![owners.get_key_value(owner)?.0]];
        while !ways.is_empty() {
            let mut found = Vec::new();
            let mut deeper = Vec::new();
            for way in &ways {
                let last = owners.get(way[way.len() - 1]);
                for declaration in last.into_iter().flat_map(|last| &last.declarations) {
                    for field in &declaration.embedded_fields {
                        if field.target == *interface {
                            found.push(way.clone());
                        } else if let Some((next, _)) = owners.get_key_value(&field.target) {
                            if !way.contains(&next) {
                                deeper.push(way.iter().copied().chain([next]).collect());
                            }
                        }
                    }
                }
            }
            if !found.is_empty() {
                return found.pop().filter(|_| found.is_empty());
            }
            ways = deeper;
        }
        None
    }

    /// The file of the only declaration of the type in any build.
    fn go_sole_declaration(&self, owner: &GoOwnerIdentity) -> Option<&str> {
        let entry = self.go_declaration_kind_index.get(owner)?;
        let file = entry.declaring_file.as_deref()?;
        self.no_other_build_unread(file).then_some(file)
    }

    /// Whether the struct `from` embeds `to` by its own name: a bare one of its package, or one
    /// through an import that was resolved. An alias is not followed.
    fn go_embed_is_named(&self, from: &GoOwnerIdentity, to: &GoOwnerIdentity) -> bool {
        let structs = self.go_field_types.get(from).into_iter().flatten();
        let mut named = structs.flat_map(|declaration| {
            let file = declaration.defining_file.as_str();
            let texts = declaration.embedded_fields.values();
            texts.map(move |text| self.go_named_type(from, text, file))
        });
        named.any(|owner| owner.flatten().as_ref() == Some(to))
    }

    /// The type that `text` names in `file`, a file of the package of `of`: `Some(None)` for one
    /// outside the repository, `None` when the import was not resolved.
    fn go_named_type(
        &self,
        of: &GoOwnerIdentity,
        text: &str,
        file: &str,
    ) -> Option<Option<GoOwnerIdentity>> {
        let text = text.trim().trim_start_matches('*').trim();
        if GoOwnerReferenceMode::from_type_text(text) == GoOwnerReferenceMode::Qualified {
            return self.go_type_names().owner(text, file);
        }
        let name = text.to_string();
        Some(Some(GoOwnerIdentity { name, ..of.clone() }))
    }

    /// Lines T and K for an answer over `interface`. `before` is the answer without this rule.
    pub(crate) fn go_interface_answer_is_proved(
        &self,
        interface: &GoOwnerIdentity,
        site: &CallSite,
        before: &[ResolvedCallee<'_>],
        after: &[ResolvedCallee<'_>],
    ) -> bool {
        let certain = |hit: &ResolvedCallee<'_>| hit.confidence == ResolutionConfidence::Exact;
        if after.is_empty() || !after.iter().all(certain) || before.iter().any(certain) {
            return false;
        }
        let (method, caller) = (site.callee_name.as_str(), site.caller.file.as_str());
        let answered: BTreeSet<_> = after.iter().map(|hit| hit.target).collect();
        self.go_satisfier_requirements(interface, caller, true, None)
            .0
            .value
            .is_some_and(|required| {
                !self.go_hides_implementer(&required, method, caller, &answered)
                    && before.iter().all(|old| {
                        answered.contains(old.target)
                            || self.go_cannot_implement(old.target, &required)
                    })
            })
    }

    /// The answer of the method's own receiver, whose type `owner` does not declare the method.
    pub(super) fn go_own_receiver_interface<'a>(
        &'a self,
        site: &CallSite,
        owner: &GoOwnerIdentity,
        before: &[ResolvedCallee<'a>],
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> Option<ResolutionOutcome<'a>> {
        let interface = self.go_supplying_interface(owner, &site.callee_name, &site.caller.file)?;
        let outcome = self.go_interface_dispatch_outcome(
            &interface.name,
            Some(interface),
            &interface.name,
            site,
            memo,
            (Some(interface), Default::default()),
        );
        self.go_interface_answer_is_proved(interface, site, before, &outcome.resolved)
            .then_some(outcome)
    }
}
