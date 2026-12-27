//! Exact visibility for Go cross-file receiver facts.

use super::receiver_index::{GoReturnTypes, GoTypedFact};
use crate::ast::go::declared_local::GoCallRhs;
use crate::resolution::go::owner_partition::{
    exact_declaration_visibility, go_ignores, GoOwnerReferenceMode, GoPartitionSelection,
};
use crate::resolution::go::type_name::GoTypeNames;
use crate::resolution::{resolve_go_receiver_owner_identity, GoOwnerIdentity};
use std::collections::BTreeSet;

/// Resolve the call on a right side (`newDemux` or `pkg.New`, as written)
/// to its recorded S1 return type. Reuses `resolve_go_owner_identity`'s
/// bare/`pkg.`-qualified resolution rules and fails closed on every ambiguous
/// or inexact build-profile consult.
pub(crate) fn resolve_go_return_type_call(
    rhs: &GoCallRhs,
    caller_file: &str,
    return_types: &GoReturnTypes,
    names: GoTypeNames<'_>,
) -> GoPartitionSelection<GoOwnerIdentity> {
    let unproven = || GoPartitionSelection {
        value: None,
        evidence: crate::resolution::go::owner_partition::GoPartitionEvidence {
            uncertain: true,
            ..Default::default()
        },
    };
    let callee_text = rhs.callee.as_str();
    if !names.callee_is_package_level(callee_text, caller_file, rhs.span) {
        return unproven();
    }
    let Some(identity) = resolve_go_receiver_owner_identity(callee_text, caller_file, names) else {
        return unproven();
    };
    let facts = return_types
        .get(&identity)
        .into_iter()
        .flatten()
        .filter_map(|fact| Some((fact.legacy_first.as_deref()?, fact.defining_file.as_str())));
    if facts.clone().next().is_none() {
        // No readable result. Without a type here the spelling of the local is looked up
        // next: only where the spelled import map leads to this same callee.
        return if names.spelled_owner(callee_text, caller_file) == Some(identity) {
            Default::default()
        } else {
            unproven()
        };
    }
    unique_visible_return_owner(
        &identity,
        caller_file,
        GoOwnerReferenceMode::from_type_text(callee_text),
        facts,
        names,
    )
}

/// Resolve one selected struct field's declared type in the declaration file's
/// package/import namespace. Returning only the raw field type is insufficient:
/// a bare `Gadget` in `factory.Widget` must not later be rebound as
/// `app.Gadget` by the caller that happens to use the widget.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GoResolvedStructField {
    pub owner: GoOwnerIdentity,
    pub raw_type: String,
    pub embedded: bool,
}

pub(crate) fn resolve_go_struct_field_owner(
    owner: &GoOwnerIdentity,
    caller_file: &str,
    mode: GoOwnerReferenceMode,
    field_name: &str,
    declarations: &BTreeSet<crate::resolution::go::owner_partition::GoStructDeclaration>,
    names: GoTypeNames<'_>,
) -> GoPartitionSelection<GoResolvedStructField> {
    resolve_go_struct_field_type(
        owner,
        caller_file,
        mode,
        field_name,
        declarations,
        names,
        None,
    )
}

pub(crate) type ProjectGoField<'a> = dyn for<'r> Fn(&'r str) -> Option<&'r str> + 'a;

/// Resolve either the written field type or a type inside it, in the field's namespace.
pub(crate) fn resolve_go_struct_field_type(
    owner: &GoOwnerIdentity,
    caller_file: &str,
    mode: GoOwnerReferenceMode,
    field_name: &str,
    declarations: &BTreeSet<crate::resolution::go::owner_partition::GoStructDeclaration>,
    names: GoTypeNames<'_>,
    project: Option<&ProjectGoField<'_>>,
) -> GoPartitionSelection<GoResolvedStructField> {
    let all_values: BTreeSet<Option<String>> = declarations
        .iter()
        .map(|declaration| declaration.fields.get(field_name).cloned())
        .collect();
    let mut evidence = crate::resolution::go::owner_partition::GoPartitionEvidence::default();
    let mut visible_values = BTreeSet::new();
    let mut resolved_fields = BTreeSet::new();
    for declaration in declarations {
        let (visible, exact) = exact_declaration_visibility(
            owner,
            caller_file,
            mode,
            &declaration.defining_file,
            names.profiles,
        );
        if !visible {
            evidence.filtered_declarations += 1;
            continue;
        }
        evidence.visible_declarations += 1;
        if !exact {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        }
        let field_type = declaration.fields.get(field_name).cloned();
        visible_values.insert(field_type.clone());
        let Some(field_type) = field_type else {
            continue;
        };
        let projected = project.map_or(Some(field_type.as_str()), |project| project(&field_type));
        let Some(field_owner) = projected.and_then(|ty| {
            resolve_go_receiver_owner_identity(ty, &declaration.defining_file, names)
        }) else {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        };
        resolved_fields.insert(GoResolvedStructField {
            owner: field_owner,
            raw_type: field_type,
            embedded: declaration.embedded_fields.contains_key(field_name),
        });
    }
    evidence.distinct_visible_values = visible_values.len().max(resolved_fields.len());
    evidence.conflict = visible_values.len() > 1 || resolved_fields.len() > 1;
    if evidence.conflict {
        return GoPartitionSelection {
            value: None,
            evidence,
        };
    }
    evidence.recovered = all_values.len() > 1
        && evidence.filtered_declarations > 0
        && visible_values.len() == 1
        && resolved_fields.len() == 1;
    GoPartitionSelection {
        value: resolved_fields.into_iter().next(),
        evidence,
    }
}

pub(super) fn unique_visible_return_owner<'a>(
    owner: &GoOwnerIdentity,
    caller_file: &str,
    mode: GoOwnerReferenceMode,
    facts: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    names: GoTypeNames<'_>,
) -> GoPartitionSelection<GoOwnerIdentity> {
    let all_values: BTreeSet<_> = facts.clone().map(|(ty, _)| ty).collect();
    let mut evidence = crate::resolution::go::owner_partition::GoPartitionEvidence::default();
    let mut owners = BTreeSet::new();
    let mut visible_types = BTreeSet::new();
    for (ty, defining_file) in facts {
        let (visible, exact) =
            exact_declaration_visibility(owner, caller_file, mode, defining_file, names.profiles);
        if !visible {
            evidence.filtered_declarations += 1;
            continue;
        }
        evidence.visible_declarations += 1;
        if !exact {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        }
        let Some(return_owner) = resolve_go_receiver_owner_identity(ty, defining_file, names)
        else {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        };
        visible_types.insert(ty);
        owners.insert(return_owner);
    }
    evidence.distinct_visible_values = visible_types.len().max(owners.len());
    evidence.conflict = visible_types.len() > 1 || owners.len() > 1;
    if evidence.conflict {
        return GoPartitionSelection {
            value: None,
            evidence,
        };
    }
    evidence.recovered = all_values.len() > 1
        && evidence.filtered_declarations > 0
        && visible_types.len() == 1
        && owners.len() == 1;
    GoPartitionSelection {
        value: owners.into_iter().next(),
        evidence,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GoResolvedPackageVarType {
    pub owner: GoOwnerIdentity,
    pub raw_type: String,
    pub from_assertion: bool,
}

impl GoResolvedPackageVarType {
    pub(super) fn usable_for_receiver(
        &self,
        facts: &super::receiver_index::GoReceiverFacts<'_>,
    ) -> bool {
        use crate::resolution::go::concrete_receiver::GoDeclarationKind;
        !self.from_assertion
            || facts
                .declaration_kinds
                .get(&self.owner)
                .is_some_and(|entry| {
                    matches!(
                        entry.kind,
                        GoDeclarationKind::Struct { .. }
                            | GoDeclarationKind::DefinedNonInterface { .. }
                            | GoDeclarationKind::AliasToConcrete { .. }
                    )
                })
    }
}

pub(crate) fn unique_visible_package_var_type(
    caller_file: &str,
    facts: &BTreeSet<GoTypedFact>,
    names: GoTypeNames<'_>,
) -> GoPartitionSelection<GoResolvedPackageVarType> {
    let selection = select_visible_package_var_type(caller_file, facts.iter(), names);
    if selection.value.is_none() && facts.iter().any(|fact| fact.from_assertion) {
        return select_visible_package_var_type(
            caller_file,
            facts.iter().filter(|fact| !fact.from_assertion),
            names,
        );
    }
    selection
}

fn select_visible_package_var_type<'a>(
    caller_file: &str,
    facts: impl Iterator<Item = &'a GoTypedFact> + Clone,
    names: GoTypeNames<'_>,
) -> GoPartitionSelection<GoResolvedPackageVarType> {
    let facts = facts.filter(|fact| !go_ignores(caller_file, &fact.defining_file));
    let all_values: BTreeSet<_> = facts.clone().map(|fact| fact.ty.clone()).collect();
    let mut evidence = crate::resolution::go::owner_partition::GoPartitionEvidence::default();
    let Some(caller_profile) = names.profiles.get(caller_file) else {
        evidence.uncertain = true;
        return GoPartitionSelection {
            value: None,
            evidence,
        };
    };
    if !crate::resolution::go::build_profile::profile_allows_exact(Some(caller_profile)) {
        evidence.uncertain = true;
        return GoPartitionSelection {
            value: None,
            evidence,
        };
    }

    let mut visible_types = BTreeSet::new();
    let mut owners = BTreeSet::new();
    let mut resolved = BTreeSet::new();
    for fact in facts {
        if crate::resolution::dir_of(caller_file) != crate::resolution::dir_of(&fact.defining_file)
        {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        }
        let Some(defining_profile) = names.profiles.get(&fact.defining_file) else {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        };
        let visibility = crate::resolution::go::build_profile::go_same_package_visible_detailed(
            caller_profile,
            defining_profile,
        );
        if !visibility.visible {
            evidence.filtered_declarations += 1;
            continue;
        }
        evidence.visible_declarations += 1;
        if !crate::resolution::go::build_profile::visibility_allows_exact(
            Some(defining_profile),
            &visibility,
        ) {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        }
        let Some(owner) = resolve_go_receiver_owner_identity(&fact.ty, &fact.defining_file, names)
        else {
            evidence.uncertain = true;
            return GoPartitionSelection {
                value: None,
                evidence,
            };
        };
        visible_types.insert(fact.ty.clone());
        owners.insert(owner.clone());
        resolved.insert(GoResolvedPackageVarType {
            owner,
            raw_type: fact.ty.clone(),
            from_assertion: fact.from_assertion,
        });
    }
    evidence.distinct_visible_values = visible_types.len().max(owners.len());
    // Equal written types agree even when one build gets its type from an
    // assertion. The ordered facts prefer the explicit declaration.
    evidence.conflict = visible_types.len() > 1 || owners.len() > 1;
    if evidence.conflict {
        return GoPartitionSelection {
            value: None,
            evidence,
        };
    }
    evidence.recovered = all_values.len() > 1
        && evidence.filtered_declarations > 0
        && visible_types.len() == 1
        && owners.len() == 1;
    GoPartitionSelection {
        value: resolved.into_iter().next(),
        evidence,
    }
}
