use super::{
    GoEmbeddedInterfaceMethod, GoPromotedEmbeddedField, GoPromotedMethodSnapshot,
    GoPromotedProfileSnapshot, RawProfile, RawProfileKind,
};
use crate::call_graph::go::import_index::{base_of, go_reads};
use crate::call_graph::FunctionId;
use crate::resolution::go::build_profile::{active_profile_partitions, GoBuildProfile};
use crate::resolution::go::owner_partition::{
    exact_declaration_visibility, GoMethodDeclarations, GoOwnerReferenceMode,
};
use crate::resolution::GoOwnerIdentity;
use std::collections::{BTreeMap, BTreeSet};

/// What a type has by its embedded fields.
#[derive(Default)]
pub(super) struct PromotedSelectors {
    pub(super) promoted: BTreeSet<GoPromotedMethodSnapshot>,
    pub(super) ambiguous: BTreeSet<String>,
    pub(super) interface: BTreeMap<String, BTreeSet<GoEmbeddedInterfaceMethod>>,
    /// Revisit the disputed selectors under the call depth rule.
    pub(super) needs_call_view: bool,
    pub(super) conflict: bool,
}

/// What an embedded field supplies: a method, or a method of an interface value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Supplier {
    Method(FunctionId),
    Interface {
        defining_file: String,
        signature: String,
        alias_array_length: bool,
    },
}

type Variants<'a> = BTreeMap<SelectionShape, BTreeSet<&'a ProfiledCandidate>>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ProfiledCandidate {
    selector_path: Vec<GoPromotedEmbeddedField>,
    method: String,
    supplier: Supplier,
    target_owner: GoOwnerIdentity,
    depth: usize,
    value_method_set: bool,
    required_profiles: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ProfiledField {
    name: String,
    depth: usize,
    required_profiles: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SelectionShape {
    selector_path: Vec<GoPromotedEmbeddedField>,
    method: String,
    target_owner: GoOwnerIdentity,
    depth: usize,
    field_shadowed: bool,
    value_method_set: bool,
}

impl SelectionShape {
    fn from_candidate(candidate: &ProfiledCandidate, field_shadowed: bool) -> Self {
        Self {
            selector_path: candidate.selector_path.clone(),
            method: candidate.method.clone(),
            target_owner: candidate.target_owner.clone(),
            depth: candidate.depth,
            field_shadowed,
            value_method_set: candidate.value_method_set,
        }
    }

    fn into_snapshot(
        self,
        profile_variants: BTreeSet<FunctionId>,
        profile_paths: BTreeSet<BTreeSet<String>>,
    ) -> Option<GoPromotedMethodSnapshot> {
        let target = profile_variants.iter().next()?.clone();
        Some(GoPromotedMethodSnapshot {
            method: self.method,
            target,
            profile_variants,
            profile_paths,
            target_owner: self.target_owner,
            depth: self.depth,
            field_shadowed: self.field_shadowed,
            value_method_set: self.value_method_set,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OutcomeKind {
    Absent,
    Ambiguous,
    Selected(BTreeSet<SelectionShape>),
    Shadowed,
    Conflict,
}

struct WorldOutcome<'a> {
    kind: OutcomeKind,
    variants: Variants<'a>,
}

struct WalkEvidence {
    uncertain: bool,
    unread_depth: usize,
    partial_interface_depth: usize,
    interface_files: BTreeSet<String>,
    for_interfaces: bool,
    for_calls: bool,
    uncertain_methods: BTreeMap<String, usize>,
    omitted: Vec<(usize, Option<BTreeSet<String>>)>,
}

impl WalkEvidence {
    fn record_omitted(
        &mut self,
        profile: &RawProfile,
        depth: usize,
        required: &BTreeSet<String>,
        profiles: &BTreeMap<String, GoBuildProfile>,
    ) {
        let mut files = required.clone();
        files.insert(profile.snapshot.defining_file.clone());
        if active_profile_partitions(profiles, &files).is_none_or(|worlds| worlds.contains(&files))
        {
            self.omitted.push((
                depth,
                (!profile.unresolved).then(|| profile.snapshot.own_methods.clone()),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn promoted_for_profile(
    outer: &GoOwnerIdentity,
    outer_profile: &RawProfile,
    raw: &BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    conflicts: Option<&BTreeMap<GoOwnerIdentity, bool>>,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
    for_interfaces: bool,
) -> PromotedSelectors {
    let outer_file = outer_profile.snapshot.defining_file.clone();
    let outer_required = BTreeSet::from([outer_file.clone()]);
    let mut fields = BTreeSet::new();
    record_fields(&outer_profile.snapshot, 0, &outer_required, &mut fields);
    let mut candidates = BTreeSet::new();
    let for_calls = conflicts.is_none();
    let mut root_alternatives = BTreeSet::new();
    if for_calls {
        root_alternatives.insert(outer_required.clone());
    }
    let mut evidence = WalkEvidence {
        uncertain: false,
        unread_depth: if !for_interfaces
            || outer_profile.snapshot.unresolved_embedded_fields.is_empty()
        {
            usize::MAX
        } else {
            1
        },
        partial_interface_depth: usize::MAX,
        interface_files: BTreeSet::new(),
        for_interfaces,
        for_calls,
        uncertain_methods: BTreeMap::new(),
        omitted: Vec::new(),
    };
    let mut path = BTreeSet::from([outer.clone()]);
    for embedded in &outer_profile.snapshot.embedded_fields {
        let mut selector_path = vec![embedded.clone()];
        walk_target(
            embedded,
            &outer_file,
            1,
            embedded.pointer,
            raw,
            conflicts,
            methods,
            profiles,
            &mut path,
            &mut selector_path,
            &outer_required,
            &mut root_alternatives,
            &mut fields,
            &mut candidates,
            &mut evidence,
        );
    }

    candidates.retain(|candidate| {
        !outer_profile
            .snapshot
            .own_methods
            .contains(&candidate.method)
    });
    let walked = Walked {
        fields,
        root_alternatives,
        evidence,
    };
    let limit = walked.evidence.unread_depth;
    let partial = walked.evidence.partial_interface_depth;
    if for_calls {
        // Select with all known competitors first. An unknown selector can hide the
        // winner only from a smaller depth in a compiling program.
        let mut by_method = BTreeMap::<_, BTreeSet<_>>::new();
        for candidate in candidates {
            by_method
                .entry(candidate.method.clone())
                .or_default()
                .insert(candidate);
        }
        let mut out = PromotedSelectors::default();
        for (name, candidates) in by_method {
            let uncertain = walked.evidence.uncertain_methods.get(&name).copied();
            let selected = select(&candidates, &walked, profiles, for_interfaces, Some(&name));
            if !selected.interface.contains_key(&name) {
                out.promoted
                    .extend(selected.promoted.into_iter().filter(|hit| {
                        hit.depth <= limit.min(partial)
                            && uncertain.is_none_or(|depth| hit.depth < depth)
                    }));
            }
        }
        return out;
    }

    candidates.retain(|candidate| candidate.depth < limit);
    let mut out = select(&candidates, &walked, profiles, for_interfaces, None);
    out.conflict |= partial != usize::MAX;
    out.needs_call_view = out.conflict || limit != usize::MAX;
    out
}

/// What the walk of one declaration recorded besides its candidates.
struct Walked {
    fields: BTreeSet<ProfiledField>,
    root_alternatives: BTreeSet<BTreeSet<String>>,
    evidence: WalkEvidence,
}

/// The selector of every method name among `candidates`, the same in every build.
fn select(
    candidates: &BTreeSet<ProfiledCandidate>,
    walked: &Walked,
    profiles: &BTreeMap<String, GoBuildProfile>,
    for_interfaces: bool,
    selector: Option<&str>,
) -> PromotedSelectors {
    let Walked {
        fields,
        root_alternatives,
        evidence,
    } = walked;
    let method_names = candidates
        .iter()
        .map(|candidate| candidate.method.clone())
        .collect::<BTreeSet<_>>();
    if method_names.is_empty() {
        return PromotedSelectors {
            conflict: evidence.uncertain,
            ..Default::default()
        };
    }

    let relevant_files = candidates
        .iter()
        .flat_map(|candidate| candidate.required_profiles.iter().cloned())
        .chain(
            fields
                .iter()
                .filter(|field| selector.is_none_or(|name| field.name == name))
                .flat_map(|field| field.required_profiles.iter().cloned()),
        )
        .chain(
            root_alternatives
                .iter()
                .flat_map(|alternative| alternative.iter().cloned()),
        )
        .chain(
            evidence
                .interface_files
                .iter()
                .filter(|_| selector.is_none())
                .cloned(),
        )
        .collect::<BTreeSet<_>>();
    let Some(partitions) = active_profile_partitions(profiles, &relevant_files) else {
        return PromotedSelectors {
            conflict: true,
            ..Default::default()
        };
    };
    let worlds = partitions
        .into_iter()
        .filter(|active| {
            root_alternatives
                .iter()
                .any(|alternative| alternative.is_subset(active))
        })
        .collect::<Vec<_>>();
    if worlds.is_empty() {
        return PromotedSelectors {
            conflict: true,
            ..Default::default()
        };
    }

    let mut out = PromotedSelectors {
        conflict: evidence.uncertain,
        ..Default::default()
    };
    for method in method_names {
        let mut expected = None;
        let mut variants = Variants::new();
        for world in &worlds {
            let outcome = select_in_world(&method, world, candidates, fields);
            if outcome.kind == OutcomeKind::Conflict {
                out.conflict = true;
                expected = None;
                break;
            }
            if expected
                .as_ref()
                .is_some_and(|prior: &OutcomeKind| prior != &outcome.kind)
            {
                out.conflict = true;
                expected = None;
                break;
            }
            expected.get_or_insert_with(|| outcome.kind.clone());
            for (shape, targets) in outcome.variants {
                variants.entry(shape).or_default().extend(targets);
            }
        }
        match expected {
            Some(OutcomeKind::Ambiguous) => {
                out.ambiguous.insert(method);
            }
            Some(OutcomeKind::Selected(_)) | Some(OutcomeKind::Shadowed) => {
                for (shape, suppliers) in variants {
                    // An omitted shape is only evidence against a deeper answer for a name
                    // it might supply. It never contributes a candidate of its own.
                    if evidence.omitted.iter().any(|(depth, names)| {
                        *depth < shape.depth
                            && names.as_ref().is_none_or(|names| names.contains(&method))
                    }) {
                        continue;
                    }
                    let mut targets = BTreeSet::new();
                    let mut profile_paths = BTreeSet::new();
                    let mut declared = BTreeSet::new();
                    for candidate in suppliers {
                        match &candidate.supplier {
                            Supplier::Method(target) => {
                                targets.insert(target.clone());
                                profile_paths.insert(candidate.required_profiles.clone());
                            }
                            Supplier::Interface {
                                defining_file,
                                signature,
                                alias_array_length,
                            } => {
                                declared.insert(GoEmbeddedInterfaceMethod {
                                    defining_file: defining_file.clone(),
                                    signature: signature.clone(),
                                    required_profiles: candidate.required_profiles.clone(),
                                    alias_array_length: *alias_array_length,
                                });
                            }
                        }
                    }
                    if for_interfaces && !shape.field_shadowed && targets.len() > 1 {
                        out.conflict = true;
                    }
                    if !declared.is_empty() && !shape.field_shadowed {
                        out.interface.insert(method.clone(), declared);
                    }
                    out.promoted
                        .extend(shape.into_snapshot(targets, profile_paths));
                }
            }
            Some(OutcomeKind::Absent) | None => {}
            Some(OutcomeKind::Conflict) => unreachable!("conflict handled above"),
        }
    }
    out
}

fn select_in_world<'a>(
    method: &str,
    active: &BTreeSet<String>,
    candidates: &'a BTreeSet<ProfiledCandidate>,
    fields: &BTreeSet<ProfiledField>,
) -> WorldOutcome<'a> {
    let active_candidates = candidates
        .iter()
        .filter(|candidate| {
            candidate.method == method && candidate.required_profiles.is_subset(active)
        })
        .collect::<Vec<_>>();
    let Some(shallowest_depth) = active_candidates
        .iter()
        .map(|candidate| candidate.depth)
        .min()
    else {
        return WorldOutcome {
            kind: OutcomeKind::Absent,
            variants: BTreeMap::new(),
        };
    };
    let shallowest = active_candidates
        .into_iter()
        .filter(|candidate| candidate.depth == shallowest_depth)
        .collect::<Vec<_>>();
    let field_depth = fields
        .iter()
        .filter(|field| field.name == method && field.required_profiles.is_subset(active))
        .map(|field| field.depth)
        .min();
    if field_depth.is_some_and(|depth| depth <= shallowest_depth) {
        return outcome_for_shapes(shallowest, true, OutcomeKind::Shadowed);
    }

    let selector_paths = shallowest
        .iter()
        .map(|candidate| &candidate.selector_path)
        .collect::<BTreeSet<_>>();
    if selector_paths.len() > 1 {
        return WorldOutcome {
            kind: OutcomeKind::Ambiguous,
            variants: BTreeMap::new(),
        };
    }

    let outcome = outcome_for_shapes(shallowest, false, OutcomeKind::Selected(BTreeSet::new()));
    let shapes = outcome.variants.keys().cloned().collect::<BTreeSet<_>>();
    if shapes.len() != 1 {
        return WorldOutcome {
            kind: OutcomeKind::Conflict,
            variants: BTreeMap::new(),
        };
    }
    WorldOutcome {
        kind: OutcomeKind::Selected(shapes),
        variants: outcome.variants,
    }
}

fn outcome_for_shapes(
    candidates: Vec<&ProfiledCandidate>,
    field_shadowed: bool,
    kind: OutcomeKind,
) -> WorldOutcome<'_> {
    let mut variants = Variants::new();
    for candidate in candidates {
        variants
            .entry(SelectionShape::from_candidate(candidate, field_shadowed))
            .or_default()
            .insert(candidate);
    }
    WorldOutcome { kind, variants }
}

#[allow(clippy::too_many_arguments)]
fn walk_target(
    embedded: &GoPromotedEmbeddedField,
    consumer_file: &str,
    depth: usize,
    value_can_use_pointer_receiver: bool,
    raw: &BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    conflicts: Option<&BTreeMap<GoOwnerIdentity, bool>>,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
    path: &mut BTreeSet<GoOwnerIdentity>,
    selector_path: &mut Vec<GoPromotedEmbeddedField>,
    required_profiles: &BTreeSet<String>,
    root_alternatives: &mut BTreeSet<BTreeSet<String>>,
    fields: &mut BTreeSet<ProfiledField>,
    candidates: &mut BTreeSet<ProfiledCandidate>,
    evidence: &mut WalkEvidence,
) {
    if conflicts.is_some_and(|conflicts| conflicts.get(&embedded.target).copied().unwrap_or(true))
        || !path.insert(embedded.target.clone())
    {
        return;
    }
    let mode = reference_mode(consumer_file, &embedded.target, profiles);
    let Some(target_profiles) = raw.get(&embedded.target) else {
        evidence.uncertain = true;
        evidence.unread_depth = evidence.unread_depth.min(depth);
        path.remove(&embedded.target);
        return;
    };
    for target_profile in target_profiles {
        let target_file = &target_profile.snapshot.defining_file;
        let (visible, exact) = exact_declaration_visibility(
            &embedded.target,
            consumer_file,
            mode,
            target_file,
            profiles,
        );
        if target_profile.kind == RawProfileKind::Omitted {
            if visible && (go_reads(base_of(target_file)) || !go_reads(base_of(consumer_file))) {
                evidence.record_omitted(target_profile, depth, required_profiles, profiles);
            }
            continue;
        }
        if visible && !exact {
            evidence.uncertain = true;
            if evidence.for_calls {
                evidence.unread_depth = evidence.unread_depth.min(depth);
            }
            continue;
        }
        if !exact {
            continue;
        }
        let mut next_required = required_profiles.clone();
        next_required.insert(target_file.clone());
        if depth == 1 && !evidence.for_calls {
            root_alternatives.insert(next_required.clone());
        }
        if evidence.for_interfaces && target_profile.kind == RawProfileKind::Interface {
            interface_methods(
                &embedded.target,
                target_profile,
                depth,
                raw,
                profiles,
                &mut BTreeSet::new(),
                selector_path,
                &next_required,
                candidates,
                evidence,
            );
            continue;
        }
        record_fields(&target_profile.snapshot, depth, &next_required, fields);
        if evidence.for_interfaces
            && target_profile.kind == (RawProfileKind::Defined { fieldless: false })
        {
            // The underlying shape can compete at this depth, even with no other unread embed.
            evidence.unread_depth = evidence.unread_depth.min(depth);
        }
        if evidence.for_interfaces
            && !target_profile
                .snapshot
                .unresolved_embedded_fields
                .is_empty()
        {
            // The written field selector is at this depth. Its unread type
            // can introduce any field or method starting one level deeper.
            evidence.unread_depth = evidence.unread_depth.min(depth + 1);
        }
        let target_mode = reference_mode(target_file, &embedded.target, profiles);
        let (visible_methods, methods_uncertain) = super::visible_methods(
            &embedded.target,
            target_file,
            target_mode,
            methods,
            profiles,
        );
        evidence.uncertain |= !methods_uncertain.is_empty();
        if evidence.for_calls {
            for method in methods_uncertain {
                let prior = evidence.uncertain_methods.entry(method).or_insert(depth);
                *prior = (*prior).min(depth);
            }
        }
        for method in visible_methods {
            let mut method_profiles = next_required.clone();
            method_profiles.insert(method.defining_file.clone());
            candidates.insert(ProfiledCandidate {
                selector_path: selector_path.clone(),
                method: method.method_name,
                supplier: Supplier::Method(method.function_id),
                target_owner: embedded.target.clone(),
                depth,
                value_method_set: !method.is_pointer_receiver || value_can_use_pointer_receiver,
                required_profiles: method_profiles,
            });
        }
        for child in &target_profile.snapshot.embedded_fields {
            selector_path.push(child.clone());
            walk_target(
                child,
                target_file,
                depth + 1,
                value_can_use_pointer_receiver || child.pointer,
                raw,
                conflicts,
                methods,
                profiles,
                path,
                selector_path,
                &next_required,
                root_alternatives,
                fields,
                candidates,
                evidence,
            );
            selector_path.pop();
        }
    }
    path.remove(&embedded.target);
}

/// Every method of the embedded interface `outer`, those of the interfaces it embeds too: a
/// value of it has them all at one depth.
#[allow(clippy::too_many_arguments)]
fn interface_methods(
    outer: &GoOwnerIdentity,
    profile: &RawProfile,
    depth: usize,
    raw: &BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    profiles: &BTreeMap<String, GoBuildProfile>,
    seen: &mut BTreeSet<GoOwnerIdentity>,
    selector_path: &[GoPromotedEmbeddedField],
    required_profiles: &BTreeSet<String>,
    candidates: &mut BTreeSet<ProfiledCandidate>,
    evidence: &mut WalkEvidence,
) {
    let file = &profile.snapshot.defining_file;
    if evidence.for_calls && profile.unresolved {
        evidence.partial_interface_depth = evidence.partial_interface_depth.min(depth);
    }
    for (method, signature) in &profile.comparison.interface_method_signatures {
        candidates.insert(ProfiledCandidate {
            selector_path: selector_path.to_vec(),
            method: method.clone(),
            supplier: Supplier::Interface {
                defining_file: file.clone(),
                signature: signature.clone(),
                alias_array_length: profile.alias_array_methods.contains(method),
            },
            target_owner: outer.clone(),
            depth,
            value_method_set: true,
            required_profiles: required_profiles.clone(),
        });
    }
    for child in &profile.snapshot.embedded_fields {
        if !seen.insert(child.target.clone()) {
            continue;
        }
        let mode = reference_mode(file, &child.target, profiles);
        let mut declarations = BTreeSet::new();
        for declared in raw.get(&child.target).into_iter().flatten() {
            let target_file = &declared.snapshot.defining_file;
            let (visible, exact) =
                exact_declaration_visibility(&child.target, file, mode, target_file, profiles);
            if declared.kind == RawProfileKind::Omitted {
                if visible && (go_reads(base_of(target_file)) || !go_reads(base_of(file))) {
                    evidence.record_omitted(declared, depth, required_profiles, profiles);
                }
                continue;
            }
            if visible && !exact {
                evidence.partial_interface_depth = evidence.partial_interface_depth.min(depth);
            }
            if exact {
                declarations.insert(target_file.clone());
                let mut required = required_profiles.clone();
                required.insert(target_file.clone());
                interface_methods(
                    outer,
                    declared,
                    depth,
                    raw,
                    profiles,
                    seen,
                    selector_path,
                    &required,
                    candidates,
                    evidence,
                );
            }
        }
        // Missing parts invalidate the interface method set. Selectors are still compared
        // across all builds.
        if declarations.is_disjoint(required_profiles) {
            let files = required_profiles.union(&declarations).cloned().collect();
            let complete = super::super::build_profile::active_profile_partitions(profiles, &files)
                .is_some_and(|builds| {
                    builds.iter().all(|active| {
                        !required_profiles.is_subset(active) || !declarations.is_disjoint(active)
                    })
                });
            if !complete {
                evidence.partial_interface_depth = evidence.partial_interface_depth.min(depth);
            }
        }
        evidence.interface_files.extend(declarations);
        seen.remove(&child.target);
    }
}

pub(super) fn reference_mode(
    profile_file: &str,
    target: &GoOwnerIdentity,
    profiles: &BTreeMap<String, GoBuildProfile>,
) -> GoOwnerReferenceMode {
    let same_package = profiles.get(profile_file).is_some_and(|profile| {
        crate::resolution::dir_of(profile_file) == target.package_dir
            && profile.package_clause == target.package_clause
    });
    if same_package {
        GoOwnerReferenceMode::Bare
    } else {
        GoOwnerReferenceMode::Qualified
    }
}

fn record_fields(
    profile: &GoPromotedProfileSnapshot,
    depth: usize,
    required_profiles: &BTreeSet<String>,
    fields: &mut BTreeSet<ProfiledField>,
) {
    for name in profile
        .ordinary_fields
        .iter()
        .chain(profile.embedded_fields.iter().map(|field| &field.selector))
    {
        fields.insert(ProfiledField {
            name: name.clone(),
            depth,
            required_profiles: required_profiles.clone(),
        });
    }
}
