//! Join the files that supply an interface's methods in a single build.
use super::forward::{BuildCondition, Supplied, SupplierProof};
use super::supply::Supply;
use super::*;
use crate::resolution::go::build_profile::{active_profile_partitions, GoBuildProfile};
use crate::resolution::go::owner_partition::GoMethodDeclaration;

pub(super) type VisibleMethods<'a> = BTreeMap<&'a str, Vec<&'a GoMethodDeclaration>>;
type Files = BTreeSet<String>;

#[derive(Default)]
pub(super) struct SatisfierTargets<'a> {
    pub(super) current: BTreeSet<&'a FunctionId>,
    pub(super) previous: BTreeSet<&'a FunctionId>,
    pub(super) direct: BTreeSet<&'a FunctionId>,
    pub(super) proofs: Vec<SupplierProof<'a>>,
    pub(super) withheld: usize,
}

pub(super) struct GoSatisfierBuilds<'a, 'query> {
    graph: &'a CallGraph,
    caller: &'query str,
    called_method: &'query str,
    required: &'query Requirements,
    promoted_files: &'query PromotedRequirementFiles<'a>,
    partitions: BTreeMap<Files, Option<Vec<Files>>>,
}

impl<'a, 'query> GoSatisfierBuilds<'a, 'query> {
    pub(super) fn new(
        graph: &'a CallGraph,
        caller: &'query str,
        called_method: &'query str,
        required: &'query Requirements,
        promoted_files: &'query PromotedRequirementFiles<'a>,
    ) -> Self {
        Self {
            graph,
            caller,
            called_method,
            required,
            promoted_files,
            partitions: BTreeMap::new(),
        }
    }

    pub(super) fn constrained(&self, file: &str) -> bool {
        self.graph
            .go_file_profiles
            .get(file)
            .is_some_and(GoBuildProfile::is_constrained)
    }

    /// Append the owner's targets and report whether conflict prevented a proof.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_owner(
        &mut self,
        owner: &'a GoOwnerIdentity,
        visible: &VisibleMethods<'a>,
        constrained_own: bool,
        include_promoted: bool,
        path_visibility: &mut impl FnMut(&'a Files) -> (bool, bool),
        telemetry: &mut GoProvenPromotedSupplyTelemetry,
        targets: &mut SatisfierTargets<'a>,
    ) -> bool {
        let duplicate = visible.values().any(|methods| methods.len() > 1);
        if duplicate && !constrained_own {
            return true;
        }
        let previous = if !duplicate {
            // Main checked caller visibility method by method. Keep its complete set
            // for the uniqueness check, including competitors rejected per build.
            let mut previous_telemetry = GoProvenPromotedSupplyTelemetry::default();
            let supplier_telemetry = if constrained_own {
                &mut previous_telemetry
            } else {
                &mut *telemetry
            };
            let mut constrained_path = false;
            let mut direct = true;
            let mut called = None;
            let mut called_path = None;
            let mut forwarding_matches = true;
            let mut companion_files = Vec::new();
            let satisfies = self.required.iter().all(|(name, required)| {
                let is_called = name == self.called_method;
                let signature = required.signature.as_str();
                let of_package = self.graph.go_may_supply_name(owner, &required.owner, name);
                let supply = if let Some(method) = visible.get(name.as_str()).filter(|_| of_package)
                {
                    forwarding_matches &=
                        !include_promoted || self.forwarding_own_matches(name, method[0], required);
                    if include_promoted && !is_called {
                        companion_files.push(method[0].defining_file.as_str());
                    }
                    self.own_supply(method[0], required)
                } else if include_promoted {
                    direct = false;
                    self.graph.go_promoted_supply(
                        owner,
                        &required.owner,
                        (name, signature, self.promoted_files[name.as_str()].as_ref()),
                        |mut paths| {
                            Iterator::any(&mut paths, |path| {
                                let (visible, constrained) = path_visibility(path);
                                constrained_path |= visible && constrained;
                                if visible {
                                    if is_called {
                                        called_path = Some(path);
                                    } else {
                                        companion_files.extend(path.iter().map(String::as_str));
                                    }
                                }
                                visible
                            })
                        },
                        supplier_telemetry,
                    )
                } else {
                    None
                };
                if is_called {
                    called = supply;
                    called.is_some()
                } else {
                    supply.is_some()
                }
            });
            let target = called
                .as_ref()
                .and_then(Supply::target)
                .filter(|_| satisfies);
            targets.previous.extend(target);
            if include_promoted && direct {
                targets.direct.extend(target);
            }
            if !constrained_own && (!satisfies || !constrained_path) {
                targets.current.extend(target);
                if let Some(supply) = called
                    .as_ref()
                    .filter(|_| satisfies && include_promoted && forwarding_matches)
                {
                    let mut condition = BuildCondition::default();
                    condition.packages.include(self.graph, companion_files);
                    targets.record_proof(self.graph, owner, supply, condition, |path| {
                        called_path == Some(path)
                    });
                }
                return false;
            }
            target
        } else {
            None
        };

        let mut methods = Vec::with_capacity(self.required.len());
        let mut deciding = BTreeSet::from([self.caller.to_owned()]);
        for (name, required) in self.required {
            let signature = required.signature.as_str();
            let own = visible.get(name.as_str()).map_or(&[][..], Vec::as_slice);
            deciding.extend(own.iter().map(|method| method.defining_file.clone()));
            let of_package = self.graph.go_may_supply_name(owner, &required.owner, name);
            let mut paths = Vec::new();
            let promoted = if include_promoted
                && (!of_package
                    || own.iter().all(|method| {
                        method.defining_file != self.caller
                            && self.constrained(&method.defining_file)
                    })) {
                self.graph.go_promoted_supply(
                    owner,
                    &required.owner,
                    (name, signature, self.promoted_files[name.as_str()].as_ref()),
                    |candidates| {
                        paths.extend(candidates.filter(|path| path_visibility(path).0));
                        !paths.is_empty()
                    },
                    telemetry,
                )
            } else {
                None
            };
            if own.is_empty() && promoted.is_none() {
                return false;
            }
            if promoted.is_some() {
                deciding.extend(paths.iter().flat_map(|path| path.iter().cloned()));
            }
            let own = own
                .iter()
                .map(|method| {
                    (
                        method.defining_file.as_str(),
                        of_package
                            .then(|| self.own_supply(method, required))
                            .flatten(),
                        !include_promoted || self.forwarding_own_matches(name, method, required),
                    )
                })
                .collect();
            methods.push(BuildSuppliers {
                own,
                promoted,
                paths,
                of_package,
                called: name == self.called_method,
            });
        }

        let deciding_files = &deciding;
        let builds = if self.partitions.contains_key(deciding_files) {
            &self.partitions[&deciding]
        } else {
            let builds = active_profile_partitions(&self.graph.go_file_profiles, &deciding).map(
                |partitions| {
                    partitions
                        .into_iter()
                        .filter(|build| build.contains(self.caller))
                        .collect()
                },
            );
            self.partitions.entry(deciding.clone()).or_insert(builds)
        };
        let Some(builds) = builds else {
            targets.current.extend(previous);
            targets.withheld += usize::from(include_promoted);
            return duplicate;
        };

        let mut conflict = false;
        let mut has_valid_build = false;
        for build in builds {
            let mut called = None;
            let mut forwarding_matches = true;
            let mut companion_files = Vec::new();
            let satisfies = methods.iter().all(|method| {
                let mut own = method.own.iter().filter(|(file, ..)| build.contains(*file));
                let first = own.next();
                if own.next().is_some() {
                    conflict = true;
                    return false;
                }
                let supply =
                    if let Some((file, supply, matches)) = first.filter(|_| method.of_package) {
                        // A declaration shadows a promotion even if its signature disagrees.
                        forwarding_matches &= matches;
                        if include_promoted && !method.called {
                            companion_files.push(*file);
                        }
                        supply.as_ref()
                    } else {
                        let path = method.paths.iter().find(|path| path.is_subset(build));
                        if let Some(path) = path.filter(|_| !method.called) {
                            companion_files.extend(path.iter().map(String::as_str));
                        }
                        method.promoted.as_ref().filter(|_| path.is_some())
                    };
                if method.called {
                    called = supply;
                }
                supply.is_some()
            });
            if satisfies {
                has_valid_build = true;
                targets.current.extend(called.and_then(Supply::target));
                if let Some(supply) = called.filter(|_| include_promoted && forwarding_matches) {
                    let mut condition =
                        BuildCondition::partition(self.graph, deciding_files, build);
                    condition.packages.include(self.graph, companion_files);
                    targets.record_proof(self.graph, owner, supply, condition, |path| {
                        path.is_subset(build)
                    });
                }
            }
        }
        conflict && !has_valid_build
    }

    fn own_supply(
        &self,
        method: &'a GoMethodDeclaration,
        required: &GoRequirement,
    ) -> Option<Supply<'a>> {
        (!method.generic
            && self
                .graph
                .go_method_supplies(method, &required.owner, &required.signature))
        .then_some(Supply::Method(&method.function_id))
    }

    fn forwarding_own_matches(
        &self,
        name: &str,
        method: &GoMethodDeclaration,
        required: &GoRequirement,
    ) -> bool {
        let Some(written) = method.signature.as_deref() else {
            return false;
        };
        let files = self.promoted_files[name].as_ref();
        // Promoted suppliers already use the declaration-scoped comparison.
        // Declared suppliers need it for forwarding only.
        !method.alias_array_length
            && files.is_some()
            && (!(written.contains('[') || required.signature.contains('['))
                || self.graph.go_promoted_signatures_match(
                    written,
                    &method.defining_file,
                    &required.signature,
                    files,
                ))
    }
}

struct BuildSuppliers<'a> {
    own: Vec<(&'a str, Option<Supply<'a>>, bool)>,
    promoted: Option<Supply<'a>>,
    paths: Vec<&'a Files>,
    of_package: bool,
    called: bool,
}

impl<'a> SatisfierTargets<'a> {
    fn record_proof(
        &mut self,
        graph: &CallGraph,
        carrier: &'a GoOwnerIdentity,
        supply: &Supply<'a>,
        condition: BuildCondition,
        selected: impl Fn(&Files) -> bool,
    ) {
        let mut push = |supplied, files: &Files| {
            let mut condition = condition.clone();
            condition
                .packages
                .include(graph, files.iter().map(String::as_str));
            self.proofs.push(SupplierProof {
                carrier,
                supplied,
                condition,
            })
        };
        match supply {
            Supply::Method(body) => push(
                Supplied::Body(carrier, body),
                &BTreeSet::from([body.file.clone()]),
            ),
            Supply::Promoted(hit) => {
                for path in hit
                    .promoted
                    .profile_paths
                    .iter()
                    .filter(|path| selected(path))
                {
                    push(
                        Supplied::Body(&hit.promoted.target_owner, &hit.promoted.target),
                        path,
                    );
                }
            }
            Supply::Interface(declarations) => {
                for declaration in declarations
                    .iter()
                    .filter(|d| selected(&d.required_profiles))
                {
                    push(
                        Supplied::Through(&declaration.interface),
                        &declaration.required_profiles,
                    );
                }
            }
        }
    }
}
