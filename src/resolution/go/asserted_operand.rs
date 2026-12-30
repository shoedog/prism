//! The implementers that a call `x.(T).M()` can reach: a value in `x` has the methods of the
//! type of `x` too (#1155).

use super::assertion_proof::{AssertionSearch, AssertionVerdict};
use super::build_profile::{
    active_profile_partitions, build_profile_implies, GoBuildImplication, GoBuildProfile,
};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::{exact_declaration_visibility, select_interface_signatures_with_mode};
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{
    arity_admits, GoOwnerIdentity, ResolutionConfidence, ResolutionKind, ResolvedCallee,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The declaring package is part of an unexported method's identity.
#[derive(Clone)]
pub(super) struct Requirement {
    pub(super) owner: GoOwnerIdentity,
    pub(super) file: String,
    pub(super) name: String,
    pub(super) signature: String,
    pub(super) alias_array_length: bool,
}

pub(super) type OperandMethods = Arc<Vec<Requirement>>;
pub(super) type OperandMethodCache = BTreeMap<(GoOwnerIdentity, String), Option<OperandMethods>>;

impl CallGraph {
    /// Read the operand interface and its embeds in their declaration scopes.
    pub(super) fn go_operand_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        cache: &mut OperandMethodCache,
    ) -> Option<OperandMethods> {
        let key = (owner.clone(), caller.to_owned());
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
        // In-progress entries also break cycles in incomplete source.
        cache.insert(key.clone(), None);
        let methods = self
            .read_operand_methods(owner, caller, cache)
            .map(Arc::new);
        cache.insert(key, methods.clone());
        methods
    }

    fn read_operand_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        cache: &mut OperandMethodCache,
    ) -> Option<Vec<Requirement>> {
        let entry = self.go_declaration_kind_index.get(owner)?;
        let canonical = match &entry.kind {
            GoDeclarationKind::Interface { interface_of } => &interface_of.owner,
            GoDeclarationKind::AliasToInterface { target } => &target.owner,
            _ => return None,
        };
        let mode = self.go_owner_reference_mode(canonical, caller);
        let declarations = &self.go_interface_declarations;
        let profiles = &self.go_file_profiles;
        let choices = declarations.get(canonical)?;
        let declaration = choices
            .first()
            .filter(|d| choices.len() == 1 && d.dispatchable)?;
        let (_, exact) = exact_declaration_visibility(
            canonical,
            caller,
            mode,
            &declaration.defining_file,
            profiles,
        );
        if !exact
            || build_profile_implies(
                profiles.get(caller)?,
                profiles.get(&declaration.defining_file)?,
            ) != GoBuildImplication::Proven
        {
            return None;
        }
        if declaration.methods.len() != declaration.method_signatures.len() {
            return None;
        }
        let mut methods: Vec<_> = declaration
            .method_signatures
            .iter()
            .map(|(name, signature)| Requirement {
                owner: canonical.clone(),
                file: declaration.defining_file.clone(),
                name: name.clone(),
                signature: signature.clone(),
                alias_array_length: declaration.alias_array_methods.contains(name),
            })
            .collect();
        for embedded in &declaration.embedded_types {
            let owner = if embedded.contains('.') {
                self.go_type_names()
                    .owner(embedded, &declaration.defining_file)??
            } else {
                GoOwnerIdentity {
                    name: embedded.clone(),
                    ..canonical.clone()
                }
            };
            methods.extend(
                self.go_operand_methods(&owner, &declaration.defining_file, cache)?
                    .iter()
                    .cloned(),
            );
        }
        Some(methods)
    }

    pub(crate) fn go_assertion_operand<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&'a GoSatisfierMemo<'_>>,
    ) -> Option<&'a Option<GoOwnerIdentity>> {
        let facts = memo
            .and_then(|memo| memo.method_values)
            .map_or(&self.go_import_facts.asserted, |values| &values.asserted);
        facts
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
    }

    pub(super) fn go_assertion_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) -> Option<OperandMethods> {
        match memo {
            Some(memo) => memo.operand_methods(owner, caller),
            None => self.go_operand_methods(owner, caller, &mut BTreeMap::new()),
        }
    }

    fn go_assertion_arity(&self, site: &CallSite, target: &FunctionId) -> bool {
        arity_admits(
            site.arg_count,
            site.arg_spread,
            self.method_arity.get(target),
        )
    }

    pub(super) fn go_local_assertion_targets<'a>(
        &'a self,
        site: &CallSite,
        asserted: &GoOwnerIdentity,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> Option<Vec<ResolvedCallee<'a>>> {
        let caller = &site.caller.file;
        let operand = match self.go_assertion_operand(site, memo)? {
            Some(operand) => Some(self.go_assertion_methods(operand, caller, memo)?),
            None => None,
        };
        let asserted_methods = self.go_assertion_methods(asserted, caller, memo)?;
        let required: Vec<_> = asserted_methods
            .iter()
            .chain(operand.iter().flat_map(|m| m.iter()))
            .collect();
        let namespace = required.iter().find(|req| req.name == site.callee_name)?;
        let search = AssertionSearch {
            graph: self,
            caller,
            namespace: &namespace.owner,
            name: &site.callee_name,
            required: &required,
        };
        let mut proven = false;
        let mut targets: Vec<_> = self
            .go_assertion_index()
            .bodies
            .get(&site.callee_name)?
            .iter()
            .filter(|(_, target)| self.go_assertion_arity(site, target))
            .filter_map(|(owner, target)| {
                let confidence = match self.go_assertion_admits(&search, owner, target) {
                    AssertionVerdict::Proven => {
                        proven = true;
                        ResolutionConfidence::Exact
                    }
                    AssertionVerdict::Unknown => ResolutionConfidence::NameOnly,
                    AssertionVerdict::Disproven => return None,
                };
                Some(ResolvedCallee {
                    target,
                    confidence,
                    kind: ResolutionKind::InterfaceDispatch,
                })
            })
            .collect();
        targets.sort_unstable_by_key(|edge| edge.target);
        targets.dedup_by_key(|edge| edge.target);
        proven.then_some(targets)
    }

    /// Preserve the main candidate pool for direct assertions, then remove
    /// candidates only when the carrier proof rules them out.
    pub(crate) fn go_admitted_implementers<'a>(
        &'a self,
        site: &CallSite,
        asserted: Option<&GoOwnerIdentity>,
        mut targets: Vec<&'a FunctionId>,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> Vec<&'a FunctionId> {
        targets.retain(|target| self.go_assertion_arity(site, target));
        let Some(Some(operand)) = self.go_assertion_operand(site, memo) else {
            return targets;
        };
        if !site
            .qualifier
            .as_deref()
            .is_some_and(|text| text.contains(".("))
            || targets.is_empty()
        {
            return targets;
        }
        let (operand, proof_only) =
            crate::call_graph::go::asserted_operand::decode_direct_operand(operand);
        let caller = &site.caller.file;
        let signatures = |owner| {
            select_interface_signatures_with_mode(
                owner,
                caller,
                self.go_owner_reference_mode(owner, caller),
                &self.go_interface_declarations,
                &self.go_file_profiles,
            )
            .value
        };
        let legacy_operand = (!proof_only).then(|| signatures(&operand)).flatten();
        let legacy_asserted = asserted.and_then(signatures);
        let operand = self.go_assertion_methods(&operand, caller, memo);
        let asserted_methods =
            asserted.and_then(|owner| self.go_assertion_methods(owner, caller, memo));
        let required: Vec<_> = asserted_methods
            .iter()
            .chain(&operand)
            .flat_map(|methods| methods.iter())
            .collect();
        let search = asserted_methods
            .as_ref()
            .zip(operand.as_ref())
            .and_then(|(methods, _)| {
                let namespace = methods.iter().find(|req| req.name == site.callee_name)?;
                Some(AssertionSearch {
                    graph: self,
                    caller,
                    namespace: &namespace.owner,
                    name: &site.callee_name,
                    required: &required,
                })
            });
        let index = self.go_assertion_index();
        targets.retain(|target| {
            let owner = index
                .bodies
                .get(&site.callee_name)
                .into_iter()
                .flatten()
                .find(|(_, body)| body == *target)
                .map(|(owner, _)| owner);
            let Some(owner) = owner else { return true };
            let in_main = legacy_operand.as_ref().is_none_or(|methods| {
                let required: Vec<_> = methods
                    .keys()
                    .chain(legacy_asserted.iter().flat_map(|m| m.keys()))
                    .collect();
                self.go_main_assertion_admits(
                    owner,
                    caller,
                    target,
                    &required,
                    legacy_asserted.is_some(),
                )
            });
            in_main
                && search.as_ref().is_none_or(|search| {
                    self.go_assertion_admits(search, owner, target) != AssertionVerdict::Disproven
                })
        });
        targets
    }

    fn go_main_assertion_admits(
        &self,
        declaring: &GoOwnerIdentity,
        caller: &str,
        target: &FunctionId,
        required: &[&String],
        asserted_read: bool,
    ) -> bool {
        let (mut seen, mut pending) = (BTreeSet::from([declaring]), vec![declaring]);
        let index = self.go_assertion_index();
        while let Some(owner) = pending.pop() {
            if required
                .iter()
                .all(|name| self.go_may_have(owner, name, &mut BTreeSet::new()))
                && (owner != declaring
                    || !asserted_read
                    || self.go_assertion_body_shares_build(
                        owner,
                        caller,
                        target,
                        required.iter().copied(),
                    ))
            {
                return true;
            }
            pending.extend(
                index
                    .embedders
                    .get(owner)
                    .into_iter()
                    .flatten()
                    .filter(|outer| {
                        self.go_promoted_selector_snapshot()
                            .owners
                            .contains_key(*outer)
                            && seen.insert(outer)
                    }),
            );
        }
        false
    }

    /// Refine the name check for a struct with one read declaration and no embedded fields.
    fn go_assertion_body_shares_build<'a>(
        &self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
        target: &FunctionId,
        required: impl Iterator<Item = &'a String>,
    ) -> bool {
        let Some(entry) = self.go_declaration_kind_index.get(owner) else {
            return true;
        };
        if !matches!(&entry.kind, GoDeclarationKind::Struct { .. }) {
            return true;
        }
        let snapshot = self.go_promoted_selector_snapshot().owners.get(owner);
        if !matches!(
            snapshot.map(|s| s.declarations.as_slice()),
            Some([declaration])
                if declaration.embedded_fields.is_empty()
                    && declaration.unresolved_embedded_fields.is_empty()
        ) {
            return true;
        }
        let Some(own) = self.go_method_declarations.get(owner) else {
            return true;
        };
        let mut deciding = BTreeSet::from([caller_file.to_owned(), target.file.clone()]);
        let mut requirements = Vec::new();
        for name in required {
            let files: Vec<_> = own
                .iter()
                .filter(|method| method.method_name == *name)
                .map(|method| method.defining_file.as_str())
                .collect();
            if files.is_empty() {
                return true;
            }
            deciding.extend(files.iter().map(|file| (*file).to_owned()));
            requirements.push(files);
        }
        if !deciding.iter().any(|file| {
            self.go_file_profiles
                .get(file)
                .is_some_and(GoBuildProfile::is_constrained)
        }) {
            return true;
        }
        active_profile_partitions(&self.go_file_profiles, &deciding).is_none_or(|builds| {
            builds.iter().any(|build| {
                build.contains(caller_file)
                    && build.contains(&target.file)
                    && requirements
                        .iter()
                        .all(|files| files.iter().any(|file| build.contains(*file)))
            })
        })
    }

    /// Whether `owner` declares `method` in any file, or embeds what can supply it. A type that
    /// was not read in full may have every method.
    fn go_may_have<'a>(
        &'a self,
        owner: &'a GoOwnerIdentity,
        method: &String,
        seen: &mut BTreeSet<&'a GoOwnerIdentity>,
    ) -> bool {
        if !seen.insert(owner) {
            return false;
        }
        let own = self.go_method_declarations.get(owner).into_iter().flatten();
        if own.into_iter().any(|own| own.method_name == *method) {
            return true;
        }
        let Some(entry) = self.go_declaration_kind_index.get(owner) else {
            return true;
        };
        if entry.fieldless {
            return false;
        }
        let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
        let snapshot = self.go_promoted_selector_snapshot().owners.get(shape);
        match (&entry.kind, snapshot.map(|s| s.declarations.as_slice())) {
            (GoDeclarationKind::Struct { .. }, Some([declaration])) => {
                !declaration.unresolved_embedded_fields.is_empty()
                    || declaration
                        .embedded_fields
                        .iter()
                        .any(|field| self.go_may_have(&field.target, method, seen))
            }
            _ => true,
        }
    }
}
