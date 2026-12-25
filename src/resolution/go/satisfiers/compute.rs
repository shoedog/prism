//! Caller-dependent selection of declared and promoted method suppliers.
use super::builds::{GoSatisfierBuilds, SatisfierTargets, VisibleMethods};
use super::*;
use crate::resolution::go::owner_partition::exact_cross_package_visibility;
use std::collections::HashMap;

impl CallGraph {
    pub(in crate::resolution) fn go_compute_caller_scoped_satisfiers<'a>(
        &'a self,
        interface_owner: &GoOwnerIdentity,
        method_name: &str,
        caller_file: &str,
        include_promoted: bool,
    ) -> GoCallerScopedSatisfiers<'a> {
        let mut evidence = crate::resolution::go::owner_partition::GoPartitionEvidence::default();
        let mut path_is_visible = self.go_path_visibility(caller_file);
        let mut promoted_telemetry = GoProvenPromotedSupplyTelemetry::default();
        let (interface, defining_files) =
            self.go_satisfier_requirements(interface_owner, caller_file, include_promoted);
        evidence.merge(interface.evidence);
        let Some(required) = interface.value else {
            return GoCallerScopedSatisfiers {
                interface_selected: false,
                selection: crate::resolution::go::owner_partition::GoPartitionSelection {
                    value: None,
                    evidence,
                },
                promoted: promoted_telemetry,
                previous: Vec::new(),
                direct: Vec::new(),
            };
        };
        let mut builds = GoSatisfierBuilds::new(
            self,
            caller_file,
            interface_owner,
            method_name,
            &required,
            &defining_files,
        );
        let requires_interface_namespace = required
            .keys()
            .any(|name| !name.chars().next().is_some_and(char::is_uppercase));
        let mut targets = SatisfierTargets::default();
        let mut conflicting_owners = 0usize;
        let mut uncertain_owners = 0usize;
        // Visibility depends only on the two files and their profiles. The caller
        // and profiles are fixed throughout this search.
        let mut visibility_by_file = HashMap::new();
        let methods = &self.go_method_declarations;
        let declared_owners = methods
            .iter()
            .map(|(owner, declarations)| (owner, Some(declarations)));
        let promoted_owners = include_promoted
            .then(|| self.go_promoted_selector_snapshot().supply_owners.iter())
            .into_iter()
            .flatten()
            .filter(|owner| !methods.contains_key(*owner))
            .map(|owner| (owner, None));
        for (concrete_owner, declarations) in declared_owners.chain(promoted_owners) {
            if requires_interface_namespace
                && (concrete_owner.package_dir != interface_owner.package_dir
                    || concrete_owner.package_clause != interface_owner.package_clause)
                && !(include_promoted
                    && self
                        .go_promoted_selector_snapshot()
                        .interface_owners
                        .contains_key(concrete_owner))
            {
                continue;
            }
            let mut visible_methods = VisibleMethods::new();
            let mut constrained_own = false;
            let mut owner_uncertain = false;
            for declaration in declarations.into_iter().flatten() {
                let defining_file = declaration.defining_file.as_str();
                let (visible, exact, constrained) =
                    *visibility_by_file.entry(defining_file).or_insert_with(|| {
                        let (visible, exact) = exact_cross_package_visibility(
                            caller_file,
                            defining_file,
                            &self.go_file_profiles,
                        );
                        (
                            visible,
                            exact,
                            visible && exact && builds.constrained(defining_file),
                        )
                    });
                if !visible {
                    continue;
                }
                if !exact {
                    owner_uncertain = true;
                    break;
                }
                // Any visible declaration can make the owner uncertain.
                // Only required names participate in the remaining checks.
                if required.contains_key(&declaration.method_name) {
                    constrained_own |= constrained;
                    visible_methods
                        .entry(&declaration.method_name)
                        .or_default()
                        .push(declaration);
                }
            }
            if owner_uncertain {
                // Exactness belongs to this concrete owner's method set. An
                // uncertain owner cannot be admitted, but it also cannot
                // invalidate a separately proven structural satisfier.
                uncertain_owners += 1;
                continue;
            }
            conflicting_owners += usize::from(builds.record_owner(
                concrete_owner,
                &visible_methods,
                constrained_own,
                include_promoted,
                &mut path_is_visible,
                &mut promoted_telemetry,
                &mut targets,
            ));
        }
        if targets.current.is_empty() && (conflicting_owners > 0 || uncertain_owners > 0) {
            evidence.conflict |= conflicting_owners > 0;
            evidence.uncertain |= uncertain_owners > 0;
            return GoCallerScopedSatisfiers {
                interface_selected: true,
                selection: crate::resolution::go::owner_partition::GoPartitionSelection {
                    value: None,
                    evidence,
                },
                promoted: promoted_telemetry,
                previous: Vec::new(),
                direct: Vec::new(),
            };
        }
        evidence.recovered |= conflicting_owners > 0 || uncertain_owners > 0;
        evidence.distinct_visible_values = targets.current.len();
        GoCallerScopedSatisfiers {
            interface_selected: true,
            selection: crate::resolution::go::owner_partition::GoPartitionSelection {
                value: Some(targets.current.into_iter().collect()),
                evidence,
            },
            promoted: promoted_telemetry,
            previous: targets.previous.into_iter().collect(),
            direct: targets.direct.into_iter().collect(),
        }
    }
}
