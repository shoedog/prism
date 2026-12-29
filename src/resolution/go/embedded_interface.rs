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
//! - M the caller, every written receiver type, the embed path and the interfaces that declare
//!   the requirements are of one module. A target can be in another module when its import
//!   path names one repository directory; a vendored copy is not looked at.
//! - T a receiver alias that writes a required name keeps the call open. So does a possible
//!   implementer with a body that the named-field answer lacks. The method walk includes local
//!   and anonymous structs with two embeds or more and reads embeds of generic instances.
//!   Private names carry their package. An unread embed may supply any missing method.
//!   An outside embed or generic definition can supply exported methods without repository
//!   types in their signatures. A same-origin dependency can also name repository types
//!   or forward a private method from another repository package. A dependency from another
//!   origin can import this repository too, which is a known limit.
//! - K the old answer has no certain target. A possible one goes only when neither its type nor
//!   any type that embeds it may implement the interface. An own method hides deeper bodies
//!   when its declarations cover every build of the type. A different own method excludes a
//!   type under the same coverage rule. Compare signature positions independently by arity,
//!   constructor and known type identity. Nondecimal array dimensions stay unknown.
//!
//! The named-field answer has method-set gaps too (#1370), and lacks a body that comes in through an
//! embedded interface or an outside type. This guard also keeps the named
//! field's existing limits for test-only implementers and per-build method bodies.

mod partly_read;
mod signatures;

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
        let index = &self.go_import_facts.index;
        if !after
            .iter()
            .all(|hit| index.has_unique_package_path(dir_of(&hit.target.file)))
        {
            return false;
        }
        let answered: BTreeSet<_> = after.iter().map(|hit| hit.target).collect();
        let old: BTreeSet<_> = before
            .iter()
            .map(|hit| hit.target)
            .filter(|id| !answered.contains(id))
            .collect();
        self.go_satisfier_requirements(interface, caller, true, None)
            .0
            .value
            .is_some_and(|required| {
                index.one_module(
                    std::iter::once(dir_of(caller))
                        .chain(required.values().map(|one| one.owner.package_dir.as_str())),
                ) && !self.go_has_required_alias_method(&required)
                    && !self
                        .go_has_unlisted_possible_body(&required, method, caller, &answered, &old)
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
