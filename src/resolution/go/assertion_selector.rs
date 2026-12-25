//! Concrete selectors used by type assertions. The walk is keyed by declaration
//! identity, and a body must be the same in every build containing the call.

use super::build_profile::{build_profile_implies, GoBuildImplication};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::exact_declaration_visibility;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{
    exact, GoOwnerIdentity, ReceiverRecovery, ResolutionKind, ResolutionOutcome,
};
use std::collections::BTreeSet;

impl CallGraph {
    pub(crate) fn go_assertion_selector(
        &self,
        root: &GoOwnerIdentity,
        name: &str,
        caller: &str,
        pointer: bool,
    ) -> Option<(&FunctionId, bool)> {
        self.go_assertion_selector_proof(root, name, caller, pointer)
            .flatten()
    }

    /// An unread selector is distinct from one proved absent or ambiguous.
    pub(super) fn go_assertion_selector_proof(
        &self,
        root: &GoOwnerIdentity,
        name: &str,
        caller: &str,
        pointer: bool,
    ) -> Option<Option<(&FunctionId, bool)>> {
        let mut pending = vec![(root, pointer, BTreeSet::from([root]))];
        let mut promoted = false;
        let mut budget = 256usize;
        while !pending.is_empty() {
            let mut next = Vec::new();
            let mut selected = None;
            let mut suppliers = 0;
            let mut unread_embeds = false;
            for (owner, pointer, path) in pending {
                budget = budget.checked_sub(1)?;
                let entry = self.go_declaration_kind_index.get(owner)?;
                self.go_assertion_declaration_covers(
                    owner,
                    caller,
                    entry.declaring_file.as_deref()?,
                )?;
                let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
                let declaration = match &entry.kind {
                    GoDeclarationKind::Struct { .. }
                    | GoDeclarationKind::DefinedNonInterface { .. } => {
                        self.go_promoted_selector_snapshot().owners.get(shape)
                    }
                    _ => return None,
                };
                let visible = |file| {
                    exact_declaration_visibility(
                        owner,
                        caller,
                        self.go_owner_reference_mode(owner, caller),
                        file,
                        &self.go_file_profiles,
                    )
                    .0
                };
                let prior_suppliers = suppliers;
                for method in self
                    .go_method_declarations
                    .get(owner)
                    .into_iter()
                    .flatten()
                    .filter(|method| method.method_name == name && visible(&method.defining_file))
                {
                    self.go_assertion_declaration_covers(owner, caller, &method.defining_file)?;
                    suppliers += 1;
                    if !method.generic && (!method.is_pointer_receiver || pointer) {
                        selected = Some(&method.function_id);
                    }
                }
                if let Some(snapshot) = declaration {
                    let [fields] = snapshot.declarations.as_slice() else {
                        return None;
                    };
                    self.go_assertion_declaration_covers(shape, caller, &fields.defining_file)?;
                    if fields.ordinary_fields.contains(name)
                        || fields
                            .embedded_fields
                            .iter()
                            .any(|field| field.selector == name)
                    {
                        suppliers += 1;
                    }
                    unread_embeds |= !fields.unresolved_embedded_fields.is_empty();
                    for field in &fields.embedded_fields {
                        let mut path = path.clone();
                        if path.insert(&field.target) {
                            next.push((&field.target, pointer || field.pointer, path));
                        }
                    }
                } else if !entry.fieldless && suppliers == prior_suppliers {
                    return None;
                }
            }
            if suppliers != 0 {
                return Some(
                    selected
                        .filter(|_| suppliers == 1)
                        .map(|target| (target, promoted)),
                );
            }
            if unread_embeds {
                return None;
            }
            pending = next;
            promoted = true;
        }
        Some(None)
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
        let (target, promoted) =
            self.go_assertion_selector(owner, &site.callee_name, caller, pointer)?;
        promoted.then(|| {
            ResolutionOutcome::hit(exact(
                [target].into_iter(),
                ResolutionKind::EmbeddedPromotion,
            ))
        })
    }
}
