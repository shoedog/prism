//! Concrete selectors used by type assertions. The walk is keyed by declaration
//! identity, and a body must be the same in every build containing the call.

use super::assertion_proof::{Selection, Selector};
use super::build_profile::{build_profile_implies, GoBuildImplication};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::exact_declaration_visibility;
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::{
    exact, GoOwnerIdentity, ReceiverRecovery, ResolutionKind, ResolutionOutcome,
};
use crate::resolution::{ResolutionConfidence, ResolvedCallee};

impl CallGraph {
    pub(super) fn go_is_assertion_local(&self, site: &CallSite) -> bool {
        site.receiver_recovery == Some(ReceiverRecovery::TypeAssertion)
            && site.caller.file.ends_with(".go")
            && site
                .qualifier
                .as_deref()
                .is_some_and(crate::call_graph::go::import_sites::is_bare_identifier)
    }

    fn go_assertion_local_baseline<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> ResolutionOutcome<'a> {
        let mut baseline = site.clone();
        baseline.receiver_type = None;
        baseline.receiver_owner_identity = None;
        baseline.receiver_recovery = None;
        baseline.receiver_outcome = None;
        baseline.receiver_materialized = false;
        baseline.receiver_newly_recovered = false;
        self.resolve_call_site_candidates_unfiltered(&baseline, memo)
    }

    pub(in crate::resolution) fn resolve_with_go_assertion_fallback<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> ResolutionOutcome<'a> {
        let outcome = self.resolve_call_site_candidates_unfiltered(site, memo);
        if outcome.resolved.is_empty() && self.go_is_assertion_local(site) {
            return self.go_assertion_local_baseline(site, memo);
        }
        outcome
    }

    fn go_assertion_declaration_covers(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        declaration: &str,
    ) -> Option<()> {
        let (_, exact) = exact_declaration_visibility(
            owner,
            caller,
            self.go_owner_reference_mode(owner, caller),
            declaration,
            &self.go_file_profiles,
        );
        let caller = self.go_file_profiles.get(caller)?;
        let declaration = self.go_file_profiles.get(declaration)?;
        (exact && build_profile_implies(caller, declaration) == GoBuildImplication::Proven)
            .then_some(())
    }

    pub(crate) fn go_assertion_concrete_owner(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
    ) -> Option<(&GoOwnerIdentity, bool)> {
        let entry = self.go_declaration_kind_index.get(owner)?;
        let target = match &entry.kind {
            GoDeclarationKind::Struct { target }
            | GoDeclarationKind::DefinedNonInterface { target }
            | GoDeclarationKind::AliasToConcrete { target } => target,
            _ => return None,
        };
        self.go_assertion_declaration_covers(owner, caller, entry.declaring_file.as_deref()?)?;
        Some((&target.owner, target.is_pointer))
    }

    pub(in crate::resolution) fn go_recovered_receiver_early_outcome(
        &self,
        site: &CallSite,
        recv_ty: &str,
    ) -> Option<ResolutionOutcome<'_>> {
        if crate::resolution::go_receiver_owner_is_terminally_unproven(site) {
            return Some(ResolutionOutcome::dropped(
                crate::resolution::DropReason::ExternalReceiver,
            ));
        }
        if site.receiver_recovery != Some(ReceiverRecovery::TypeAssertion)
            || site.receiver_local_type_shadowed
        {
            return None;
        }
        let caller = &site.caller.file;
        let owner =
            self.go_receiver_owner(recv_ty, caller, site.receiver_owner_identity.as_ref())?;
        let (owner, alias_pointer) = self.go_assertion_concrete_owner(&owner, caller)?;
        // The normalization used by receiver recovery drops the pointer spelling.
        // Locals are addressable. A direct assertion is addressable only through a pointer.
        let pointer = alias_pointer
            || site.qualifier.as_deref().is_some_and(|text| {
                text.rsplit_once(".(").is_none_or(|(_, ty)| {
                    ty.trim_start_matches(|ch: char| ch == '(' || ch.is_whitespace())
                        .starts_with('*')
                })
            });
        let local = self.go_is_assertion_local(site);
        let selector = Selector {
            graph: self,
            caller,
            build: None,
        };
        let profile = self.go_file_profiles.get(caller)?;
        let namespace = GoOwnerIdentity {
            package_dir: crate::resolution::dir_of(caller).to_owned(),
            package_clause: profile.package_clause.clone(),
            name: String::new(),
        };
        match selector.select(owner, &namespace, &site.callee_name, pointer, local) {
            Selection::Method(method) => {
                let own = self
                    .go_method_declarations
                    .get(owner)
                    .is_some_and(|own| own.contains(method));
                (!own || local).then(|| {
                    ResolutionOutcome::hit(exact(
                        [&method.function_id].into_iter(),
                        if own {
                            ResolutionKind::TypedParam
                        } else {
                            ResolutionKind::EmbeddedPromotion
                        },
                    ))
                })
            }
            Selection::Unread(Some(method)) if local => {
                Some(ResolutionOutcome::hit(vec![ResolvedCallee {
                    target: &method.function_id,
                    confidence: ResolutionConfidence::NameOnly,
                    kind: ResolutionKind::EmbeddedPromotion,
                }]))
            }
            _ => None,
        }
    }
}
