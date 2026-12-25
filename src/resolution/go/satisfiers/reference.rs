//! Pre-memo selection and visibility reference, with shared supplier checks.
use super::builds::{GoSatisfierBuilds, SatisfierTargets, VisibleMethods};
use super::*;

impl CallGraph {
    pub(in crate::resolution) fn go_reference_caller_scoped_satisfiers<'a>(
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
        let mut concrete_owners: BTreeSet<&GoOwnerIdentity> =
            self.go_method_declarations.keys().collect();
        if include_promoted {
            concrete_owners.extend(&self.go_promoted_selector_snapshot().supply_owners);
        }
        for concrete_owner in concrete_owners {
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
            for declaration in self
                .go_method_declarations
                .get(concrete_owner)
                .into_iter()
                .flatten()
            {
                let (visible, exact) =
                    crate::resolution::go::owner_partition::reference_cross_package_visibility(
                        caller_file,
                        &declaration.defining_file,
                        &self.go_file_profiles,
                    );
                if !visible {
                    continue;
                }
                if !exact {
                    owner_uncertain = true;
                    break;
                }
                if required.contains_key(&declaration.method_name) {
                    constrained_own |= builds.constrained(&declaration.defining_file);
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
