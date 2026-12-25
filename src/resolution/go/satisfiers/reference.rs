//! Pre-memo selection and visibility reference, with shared supplier checks.
use super::supply::Supply;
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
                direct: Vec::new(),
            };
        };
        let requires_interface_namespace = required
            .keys()
            .any(|name| !name.chars().next().is_some_and(char::is_uppercase));
        let mut all_satisfiers: BTreeSet<&'a FunctionId> = BTreeSet::new();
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
            let mut visible_methods: BTreeMap<
                &str,
                Vec<&crate::resolution::go::owner_partition::GoMethodDeclaration>,
            > = BTreeMap::new();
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
                visible_methods
                    .entry(&declaration.method_name)
                    .or_default()
                    .push(declaration);
            }
            if owner_uncertain {
                // Exactness belongs to this concrete owner's method set. An
                // uncertain owner cannot be admitted, but it also cannot
                // invalidate a separately proven structural satisfier.
                uncertain_owners += 1;
                continue;
            }
            if required.keys().any(|name| {
                visible_methods
                    .get(name.as_str())
                    .is_some_and(|methods| methods.len() > 1)
            }) {
                // Conflict belongs to this concrete owner's method set, not
                // to every independently-proven structural satisfier. Keep
                // this owner excluded; if no exact owner survives, preserve
                // the existing site-level conflict drop below.
                conflicting_owners += 1;
                continue;
            }
            let mut target = None;
            let satisfies = required.iter().all(|(name, signature)| {
                let own = visible_methods.get(name.as_str());
                let of_package = self.go_may_supply_name(concrete_owner, interface_owner, name);
                let supply =
                    if let Some(method) = own.filter(|_| of_package).and_then(|own| own.first()) {
                        // An own method shadows a promoted method even when its
                        // signature does not satisfy this interface.
                        let supplies = !method.generic
                            && self.go_method_supplies(method, interface_owner, signature);
                        supplies.then_some(Supply::Method(&method.function_id))
                    } else if include_promoted {
                        self.go_promoted_supply(
                            concrete_owner,
                            interface_owner,
                            (name, signature, defining_files[name.as_str()].as_ref()),
                            &mut path_is_visible,
                            &mut promoted_telemetry,
                        )
                    } else {
                        None
                    };
                if let (Some(Supply::Method(method)), true) = (&supply, name == method_name) {
                    target = Some(*method);
                }
                supply.is_some()
            });
            all_satisfiers.extend(target.filter(|_| satisfies));
        }
        if all_satisfiers.is_empty() && (conflicting_owners > 0 || uncertain_owners > 0) {
            evidence.conflict |= conflicting_owners > 0;
            evidence.uncertain |= uncertain_owners > 0;
            return GoCallerScopedSatisfiers {
                interface_selected: true,
                selection: crate::resolution::go::owner_partition::GoPartitionSelection {
                    value: None,
                    evidence,
                },
                promoted: promoted_telemetry,
                direct: Vec::new(),
            };
        }
        evidence.recovered |= conflicting_owners > 0 || uncertain_owners > 0;
        evidence.distinct_visible_values = all_satisfiers.len();
        GoCallerScopedSatisfiers {
            interface_selected: true,
            selection: crate::resolution::go::owner_partition::GoPartitionSelection {
                value: Some(all_satisfiers.into_iter().collect()),
                evidence,
            },
            promoted: promoted_telemetry,
            direct: if include_promoted {
                self.go_reference_caller_scoped_satisfiers(
                    interface_owner,
                    method_name,
                    caller_file,
                    false,
                )
                .selection
                .value
                .unwrap_or_default()
            } else {
                Vec::new()
            },
        }
    }
}
