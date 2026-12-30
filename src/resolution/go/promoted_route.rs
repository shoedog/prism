//! The one decision about a Go method promoted from an embedded type (#1257).
//!
//! The promotion snapshot's method view names the method, by the identity of the receiver's
//! type. The older lookup by bare name only says what the answer was before. That answer is
//! kept where the view cannot prove a method, and it is then no longer certain.
//!
//! Both a typed receiver and a method's own receiver ask `go_promoted_target`, after the
//! type's own method and own field; `nav`'s interface manifest asks the same function as the
//! resolver (`go_concrete_promotion`).

use super::build_profile::{
    active_profile_partitions, build_profile_implies, GoBuildImplication, GoBuildProfile,
};
use super::concrete_receiver::GoConcreteReceiverRoute;
use super::owner_partition::go_ignores;
use super::promoted_snapshot::{
    consult_promoted_snapshot_call, GoPromotedMethodSnapshot,
    GoPromotedSnapshotMethodConsult as Consult,
};
use crate::call_graph::go::import_index::{base_of, go_reads, GoImportIndex};
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{
    demoted, dir_of, exact, go_field_target_from_outcome, DropReason, GoOwnerIdentity,
    ReceiverRecovery, ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolutionTelemetry,
    ResolvedCallee,
};
use std::collections::{BTreeMap, BTreeSet};

/// How much of the rule a certain target that was not there before still has to pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::resolution) enum GoPromotionAsk {
    /// The builds, the packages and the test files of the way.
    Everything,
    /// The same checks, including test declarations when the caller is an ordinary file.
    FieldLocal,
    /// The older walk found a method for this type in its package, so a hit counts as the
    /// answer of before. Only the test files are asked.
    TestFiles,
    /// The method-result route uses its own build and package checks.
    Nothing,
}

impl CallGraph {
    /// The promoted targets of `method` on `owner`, a type that does not declare it. `before`
    /// holds the targets the older lookup gives, with their grades; the answer is empty when
    /// the call has no promoted target. The view's own verdict comes with it, for counters.
    ///
    /// Known limit: a shallower method in a file that is not loaded is missed here as by the
    /// older lookup, which is why a target that was certain before stays certain.
    pub(in crate::resolution) fn go_promoted_target<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
        before: Vec<ResolvedCallee<'a>>,
        ask: GoPromotionAsk,
    ) -> (Vec<ResolvedCallee<'a>>, Consult<'a>) {
        let consult = consult_promoted_snapshot_call(
            self.go_promoted_selector_snapshot(),
            &self.go_method_declarations,
            owner,
            method,
            match before.as_slice() {
                [one] if one.confidence == ResolutionConfidence::Exact => Some(one.target),
                _ => None,
            },
        );
        // The view compares names as text and cannot see that a private method of another
        // package is invisible: only one of the caller's own package counts.
        if !method.starts_with(char::is_uppercase)
            && !match &consult {
                Consult::Hit(hit) => self.go_same_package(&hit.promoted.target.file, caller_file),
                Consult::CallVariants(targets) => targets
                    .iter()
                    .all(|t| self.go_same_package(&t.file, caller_file)),
                _ => false,
            }
        {
            return (before, consult);
        }
        let resolved = match &consult {
            Consult::Hit(hit) => {
                self.go_promoted_hit(owner, caller_file, hit.promoted, before, ask)
            }
            Consult::CallVariants(variants) => {
                let mut targets = possible(before);
                let existing: BTreeSet<_> = targets.iter().map(|callee| callee.target).collect();
                targets.extend(demoted(
                    variants.iter().filter(|target| !existing.contains(target)),
                    ResolutionKind::EmbeddedPromotion,
                ));
                targets
            }
            // The value behind an embedded interface is not known.
            Consult::Interface(_)
            | Consult::Miss
            | Consult::ConflictDrop
            | Consult::VariantDrop
            | Consult::InvariantDrop => possible(before),
        };
        (resolved, consult)
    }

    fn go_promoted_hit<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
        promoted: &'a GoPromotedMethodSnapshot,
        before: Vec<ResolvedCallee<'a>>,
        ask: GoPromotionAsk,
    ) -> Vec<ResolvedCallee<'a>> {
        let target: &FunctionId = &promoted.target;
        if matches!(before.as_slice(), [one]
            if one.target == target && one.confidence == ResolutionConfidence::Exact)
        {
            return before;
        }
        let alias_owners = self.go_promoted_selector_snapshot().alias_method_owners(
            &self.go_declaration_kind_index,
            &self.go_method_declarations,
            &promoted.method,
        );
        if ask != GoPromotionAsk::Nothing || alias_owners.is_some() {
            let levels = self.go_embed_levels(owner, promoted.depth);
            // An alias at or above the selected depth can supply the selector.
            if alias_owners
                .is_some_and(|aliases| levels.iter().any(|level| aliases.include_one_of(level)))
            {
                return before;
            }
            // A test declaration can hide a method the view found. The selected
            // method itself can come from a test file in the caller's package.
            let field_local = ask == GoPromotionAsk::FieldLocal;
            if (field_local || caller_file.ends_with("_test.go"))
                && self.go_test_file_declares(
                    &levels,
                    &promoted.method,
                    (field_local || self.go_same_package(&target.file, caller_file))
                        .then_some(target),
                )
            {
                return before;
            }
            if (field_local || ask == GoPromotionAsk::Everything)
                && !(self.go_way_covers_caller(caller_file, promoted)
                    && self.go_embeds_are_read(&levels))
            {
                return possible(before);
            }
        }
        exact([target], ResolutionKind::EmbeddedPromotion)
    }

    /// The files that declare the type, each struct passed and the method cover the caller's
    /// build. A `_test.go` file on the way needs a `_test.go` caller.
    fn go_way_covers_caller(&self, caller: &str, promoted: &GoPromotedMethodSnapshot) -> bool {
        let test_caller = caller.ends_with("_test.go");
        paths_cover_caller(
            &self.go_file_profiles,
            &self.go_import_facts.index,
            caller,
            promoted
                .profile_paths
                .iter()
                .filter(|path| test_caller || !path.iter().any(|file| file.ends_with("_test.go"))),
        )
    }

    /// Level 0 is `owner`; level `n` holds what the types of level `n - 1` embed. This
    /// collects types, it looks for no winner.
    pub(super) fn go_embed_levels(
        &self,
        owner: &GoOwnerIdentity,
        depth: usize,
    ) -> Vec<BTreeSet<GoOwnerIdentity>> {
        let owners = &self.go_promoted_selector_snapshot().interface_owners;
        let mut levels = vec![BTreeSet::from([owner.clone()])];
        for level in 0..depth {
            let next = levels[level]
                .iter()
                .filter_map(|owner| owners.get(owner))
                .flat_map(|owner| &owner.declarations)
                .flat_map(|declaration| &declaration.embedded_fields)
                .map(|field| field.target.clone())
                .collect();
            levels.push(next);
        }
        levels
    }

    /// Every type embedded above the method's depth was read with its whole package: a file
    /// that is not loaded could give it a nearer method, or a second one.
    pub(super) fn go_embeds_are_read(&self, levels: &[BTreeSet<GoOwnerIdentity>]) -> bool {
        let above = levels.len().saturating_sub(1);
        levels.iter().take(above).skip(1).flatten().all(|owner| {
            let files = self.go_declaring_files(owner);
            !files.is_empty()
                && files
                    .iter()
                    .all(|file| self.go_import_facts.index.complete_package(file))
        })
    }

    fn go_declaring_files(&self, owner: &GoOwnerIdentity) -> BTreeSet<&str> {
        let structs = self.go_field_types.get(owner).into_iter().flatten();
        let interfaces = self.go_interface_declarations.get(owner);
        let other = self.go_declaration_kind_index.get(owner);
        structs
            .map(|declaration| declaration.defining_file.as_str())
            .chain(
                interfaces
                    .into_iter()
                    .flatten()
                    .map(|declaration| declaration.defining_file.as_str()),
            )
            .chain(other.and_then(|entry| entry.declaring_file.as_deref()))
            .filter(|file| go_reads(base_of(file)))
            .collect()
    }

    /// Whether a `_test.go` file declares a selector named `name` other than the selected method.
    pub(super) fn go_test_file_declares(
        &self,
        levels: &[BTreeSet<GoOwnerIdentity>],
        name: &str,
        selected: Option<&FunctionId>,
    ) -> bool {
        let test_file = |file: &str| file.ends_with("_test.go") && go_reads(base_of(file));
        levels.iter().flatten().any(|owner| {
            self.go_method_declarations
                .get(owner)
                .into_iter()
                .flatten()
                .any(|method| {
                    method.method_name == name
                        && test_file(&method.defining_file)
                        && Some(&method.function_id) != selected
                })
                || self
                    .go_field_types
                    .get(owner)
                    .into_iter()
                    .flatten()
                    .any(|declaration| {
                        test_file(&declaration.defining_file)
                            && (declaration.fields.contains_key(name)
                                || declaration.embedded_fields.contains_key(name))
                    })
        })
    }

    pub(crate) fn go_same_package(&self, file: &str, caller: &str) -> bool {
        let clause = |file| {
            self.go_file_profiles
                .get(file)
                .map(|profile| &profile.package_clause)
        };
        dir_of(file) == dir_of(caller) && clause(file).is_some_and(|c| Some(c) == clause(caller))
    }

    /// Whether the type itself declares the method or a field of that name.
    pub(super) fn go_declares_selector(
        &self,
        owner: &GoOwnerIdentity,
        name: &str,
        caller_file: &str,
    ) -> bool {
        self.go_method_declarations
            .get(owner)
            .into_iter()
            .flatten()
            .any(|method| {
                method.method_name == name && !go_ignores(caller_file, &method.defining_file)
            })
            || self
                .go_field_types
                .get(owner)
                .into_iter()
                .flatten()
                .any(|declaration| {
                    !go_ignores(caller_file, &declaration.defining_file)
                        && (declaration.fields.contains_key(name)
                            || declaration.embedded_fields.contains_key(name))
                })
    }

    /// The authoritative outcome when a field receiver carries a proven owner.
    pub(crate) fn go_field_proof_outcome(
        &self,
        site: &CallSite,
        receiver: &str,
    ) -> Option<ResolutionOutcome<'_>> {
        if site.receiver_recovery != Some(ReceiverRecovery::FieldTyped) {
            return None;
        }
        let target = site
            .receiver_outcome
            .as_ref()
            .and_then(go_field_target_from_outcome)?;
        if target.owner.name != receiver {
            return Some(ResolutionOutcome::dropped(DropReason::ExternalReceiver));
        }
        let name = &site.callee_name;
        let today = self.go_field_target_lookup(&target, name, ResolutionKind::FieldTyped);
        Some(self.go_field_promotion(today, &target.owner, name, &site.caller.file))
    }

    /// A receiver read through an embedded struct field (`s.PT.M()`). `today` is what the
    /// lookup by the field type's bare name answers, a promoted method included.
    pub(in crate::resolution) fn go_field_promotion<'a>(
        &'a self,
        today: ResolutionOutcome<'a>,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> ResolutionOutcome<'a> {
        if self.go_declares_selector(owner, method, caller_file) {
            return today;
        }
        let before = today.resolved.clone();
        let there: BTreeSet<&FunctionId> = before.iter().map(|callee| callee.target).collect();
        let ask = GoPromotionAsk::Everything;
        let (resolved, _) = self.go_promoted_target(owner, method, caller_file, before, ask);
        if resolved.is_empty() {
            return if today.resolved.is_empty() {
                today
            } else {
                ResolutionOutcome::dropped_with_telemetry(
                    DropReason::ExternalReceiver,
                    today.telemetry,
                )
            };
        }
        let mut telemetry = today.telemetry;
        if !resolved.iter().all(|callee| there.contains(callee.target)) {
            telemetry.go_promoted_snapshot_hits = 1;
        }
        ResolutionOutcome::hit_with_telemetry(resolved, telemetry)
    }

    /// The answer for a typed receiver whose method may be promoted, with the route the
    /// interface manifest names. `None`: the route is of another kind.
    pub(crate) fn go_concrete_promotion<'a>(
        &'a self,
        route: &GoConcreteReceiverRoute,
        site: &CallSite,
    ) -> Option<(ResolutionOutcome<'a>, &'static str)> {
        let method = site.callee_name.as_str();
        let typed_by_result =
            site.receiver_recovery == Some(ReceiverRecovery::GoPromotedMethodResult);
        let (owner, ask, no_selector) = match route {
            GoConcreteReceiverRoute::ConcretePromoted { owner } => {
                (owner, GoPromotionAsk::Everything, None)
            }
            GoConcreteReceiverRoute::ConcretePromotedDeferred { owner } => {
                (owner, GoPromotionAsk::TestFiles, None)
            }
            GoConcreteReceiverRoute::ConcreteNoSelector { owner, evidence } => {
                (owner, GoPromotionAsk::Everything, Some(*evidence))
            }
            _ => return None,
        };
        let ask = if typed_by_result {
            GoPromotionAsk::Nothing
        } else {
            ask
        };
        let before = match (route, site.receiver_type.as_deref()) {
            (GoConcreteReceiverRoute::ConcretePromoted { .. }, Some(receiver))
                if !typed_by_result =>
            {
                self.owner_lookup(&site.caller, receiver, method)
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let there: BTreeSet<&FunctionId> = before.iter().map(|callee| callee.target).collect();
        let (resolved, consult) = if self.go_declares_selector(owner, method, &site.caller.file) {
            (before, Consult::Miss)
        } else {
            self.go_promoted_target(owner, method, &site.caller.file, before, ask)
        };
        let mut telemetry = ResolutionTelemetry::default();
        if !resolved.is_empty() {
            let route = if resolved.iter().all(|callee| there.contains(callee.target)) {
                telemetry.go_concrete_receiver_promoted_existing = 1;
                "concrete_promoted"
            } else {
                telemetry.go_promoted_snapshot_hits = 1;
                "concrete_promoted_snapshot"
            };
            return Some((
                ResolutionOutcome::hit_with_telemetry(resolved, telemetry),
                route,
            ));
        }
        if let Some(evidence) = no_selector {
            let mut telemetry = ResolutionTelemetry::with_go_owner_partition(evidence, 0);
            telemetry.go_concrete_receiver_no_selector_drop = 1;
            let drop = DropReason::ConcreteReceiverNoSelector;
            return Some((
                ResolutionOutcome::dropped_with_telemetry(drop, telemetry),
                "concrete_no_selector_drop",
            ));
        }
        match consult {
            Consult::ConflictDrop => telemetry.go_promoted_snapshot_conflict_drop = 1,
            Consult::VariantDrop => telemetry.go_promoted_snapshot_variant_drop = 1,
            Consult::InvariantDrop => telemetry.go_promoted_snapshot_invariant_drop = 1,
            Consult::Hit(_) | Consult::CallVariants(_) | Consult::Interface(_) | Consult::Miss => {}
        }
        telemetry.go_concrete_receiver_promoted_deferred = 1;
        let drop = DropReason::ConcreteReceiverPromotedDeferred;
        Some((
            ResolutionOutcome::dropped_with_telemetry(drop, telemetry),
            "concrete_promoted_deferred_drop",
        ))
    }
}

/// The targets, none of them certain.
fn possible(mut targets: Vec<ResolvedCallee<'_>>) -> Vec<ResolvedCallee<'_>> {
    for target in &mut targets {
        target.confidence = ResolutionConfidence::NameOnly;
    }
    targets
}

/// Whether the files of `paths` cover every build of `caller`, each package read whole. A
/// promotion path requires all its files. Alternative paths to the same declaration can
/// together cover the caller without any one path covering it.
pub(crate) fn paths_cover_caller<'a>(
    profiles: &BTreeMap<String, GoBuildProfile>,
    index: &GoImportIndex,
    caller: &str,
    paths: impl Iterator<Item = &'a BTreeSet<String>>,
) -> bool {
    let Some(caller_profile) = profiles.get(caller) else {
        return false;
    };
    let paths: Vec<_> = paths
        .filter(|path| !path.is_empty() && path.iter().all(|file| index.complete_package(file)))
        .collect();
    if paths.iter().any(|path| {
        path.iter().all(|file| {
            profiles.get(file).is_some_and(|profile| {
                build_profile_implies(caller_profile, profile) == GoBuildImplication::Proven
            })
        })
    }) {
        return true;
    }
    if paths.len() < 2 {
        return false;
    }
    let files = paths
        .iter()
        .flat_map(|path| path.iter().cloned())
        .chain(std::iter::once(caller.to_owned()))
        .collect();
    active_profile_partitions(profiles, &files).is_some_and(|partitions| {
        partitions
            .iter()
            .filter(|active| active.contains(caller))
            .all(|active| paths.iter().any(|path| path.is_subset(active)))
    })
}
