//! Select one body and its required method set in the same Go build.

use super::asserted_operand::Requirement;
use super::build_profile::active_profile_partitions;
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::{exact_cross_package_visibility, GoMethodDeclaration};
use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::GoOwnerIdentity;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AssertionVerdict {
    Disproven,
    Unknown,
    Proven,
}

#[derive(Default, Debug)]
pub(super) struct AssertionIndex {
    pub(super) bodies: BTreeMap<String, Vec<(GoOwnerIdentity, FunctionId)>>,
    pub(super) embedders: BTreeMap<GoOwnerIdentity, BTreeSet<GoOwnerIdentity>>,
}

#[derive(Default, Debug)]
pub(super) struct AssertionIndexCache(OnceLock<AssertionIndex>);

impl Clone for AssertionIndexCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for AssertionIndexCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for AssertionIndexCache {}

impl CallGraph {
    pub(super) fn go_assertion_index(&self) -> &AssertionIndex {
        let snapshot = self.go_promoted_selector_snapshot();
        snapshot.assertion_index.0.get_or_init(|| {
            let mut index = AssertionIndex::default();
            for (owner, methods) in &self.go_method_declarations {
                for method in methods {
                    index
                        .bodies
                        .entry(method.method_name.clone())
                        .or_default()
                        .push((owner.clone(), method.function_id.clone()));
                }
            }
            for (owner, entry) in &self.go_declaration_kind_index {
                let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
                if let Some(fields) = snapshot.owners.get(shape) {
                    for field in fields.declarations.iter().flat_map(|d| &d.embedded_fields) {
                        index
                            .embedders
                            .entry(field.target.clone())
                            .or_default()
                            .insert(owner.clone());
                    }
                }
            }
            index
        })
    }

    /// Existential over carriers and builds. A missing fact never certifies a body,
    /// even when the same name occurs elsewhere in the method set.
    pub(super) fn go_assertion_admits(
        &self,
        search: &AssertionSearch<'_>,
        owner: &GoOwnerIdentity,
        target: &FunctionId,
    ) -> AssertionVerdict {
        use AssertionVerdict::*;
        let Some(method) = self
            .go_method_declarations
            .get(owner)
            .and_then(|methods| methods.iter().find(|method| method.function_id == *target))
        else {
            return Unknown;
        };
        let (visible, _) = exact_cross_package_visibility(
            search.caller,
            &method.defining_file,
            &self.go_file_profiles,
        );
        if !visible || !self.go_may_supply_name(owner, search.namespace, search.name) {
            return Disproven;
        }
        if search.required.iter().any(|req| {
            req.name == search.name
                && self.go_may_supply_name(owner, &req.owner, &req.name)
                && self.go_assertion_method_supplies(method, req) == Some(false)
        }) {
            return Disproven;
        }
        let index = self.go_assertion_index();
        let mut seen = BTreeSet::from([owner]);
        let mut pending = vec![owner];
        let mut result = Disproven;
        while let Some(carrier) = pending.pop() {
            match search.prove(carrier, target) {
                Proven => return Proven,
                Unknown => result = Unknown,
                Disproven => {}
            }
            if self
                .go_promoted_selector_snapshot()
                .assertion_carrier_embeds
                .contains(carrier)
            {
                result = Unknown;
            }
            pending.extend(
                index
                    .embedders
                    .get(carrier)
                    .into_iter()
                    .flatten()
                    .filter(|o| seen.insert(o)),
            );
        }
        result
    }
}

pub(super) struct AssertionSearch<'a> {
    pub(super) graph: &'a CallGraph,
    pub(super) caller: &'a str,
    pub(super) namespace: &'a GoOwnerIdentity,
    pub(super) name: &'a str,
    pub(super) required: &'a [&'a Requirement],
}

impl AssertionSearch<'_> {
    fn prove(&self, owner: &GoOwnerIdentity, target: &FunctionId) -> AssertionVerdict {
        use AssertionVerdict::*;
        let Some(files) = self.files(owner, target) else {
            return Unknown;
        };
        if files.iter().all(|file| {
            self.graph.go_file_profiles.get(file).is_some_and(|p| {
                !p.is_constrained()
                    && !p.is_test_file
                    && super::build_profile::profile_allows_exact(Some(p))
            })
        }) {
            return self.prove_in_build(owner, target, None);
        }
        let Some(builds) = active_profile_partitions(&self.graph.go_file_profiles, &files) else {
            return Unknown;
        };
        let mut result = Disproven;
        for build in builds
            .iter()
            .filter(|b| b.contains(self.caller) && b.contains(&target.file))
        {
            match self.prove_in_build(owner, target, Some(build)) {
                Proven => return Proven,
                Unknown => result = Unknown,
                Disproven => {}
            }
        }
        result
    }

    fn prove_in_build(
        &self,
        owner: &GoOwnerIdentity,
        target: &FunctionId,
        build: Option<&BTreeSet<String>>,
    ) -> AssertionVerdict {
        use AssertionVerdict::*;
        let selector = Selector {
            graph: self.graph,
            caller: self.caller,
            build,
        };
        let result = match selector.select(owner, self.namespace, self.name, true, false) {
            Selection::Method(method) if method.function_id == *target => Proven,
            Selection::Unread(_) => Unknown,
            _ => return Disproven,
        };
        self.prove_requirements(&selector, owner, result)
    }

    fn prove_requirements(
        &self,
        selector: &Selector<'_, '_>,
        owner: &GoOwnerIdentity,
        mut result: AssertionVerdict,
    ) -> AssertionVerdict {
        use AssertionVerdict::*;
        for required in self.required {
            let supply = selector.select(owner, &required.owner, &required.name, true, false);
            let same = match supply {
                Selection::Method(method) => {
                    self.graph.go_assertion_method_supplies(method, required)
                }
                Selection::Interface(supply) => self
                    .graph
                    .go_assertion_interface_supplies(&supply, required),
                Selection::Unread(_) => None,
                Selection::Absent => return Disproven,
            };
            match same {
                Some(false) => return Disproven,
                None => result = Unknown,
                Some(true) => {}
            }
        }
        result
    }

    pub(super) fn proves_carrier(
        &self,
        owner: &GoOwnerIdentity,
        target: &FunctionId,
        active: &BTreeSet<String>,
        inactive: &BTreeSet<String>,
        packages_coexist: impl Fn(&BTreeSet<String>) -> bool,
    ) -> bool {
        let Some(mut files) = self.files(owner, target) else {
            return false;
        };
        files.extend(active.iter().chain(inactive).cloned());
        files.extend(self.required.iter().map(|req| req.file.clone()));
        let proves = |build: Option<&BTreeSet<String>>| {
            if !packages_coexist(build.unwrap_or(&files)) {
                return false;
            }
            let selector = Selector {
                graph: self.graph,
                caller: self.caller,
                build,
            };
            self.prove_requirements(&selector, owner, AssertionVerdict::Proven)
                == AssertionVerdict::Proven
        };
        if files.iter().all(|file| {
            self.graph
                .go_file_profiles
                .get(file)
                .is_some_and(|profile| !profile.is_constrained() && !profile.build_unparsed)
        }) {
            return proves(None);
        }
        active_profile_partitions(&self.graph.go_file_profiles, &files).is_some_and(|builds| {
            builds.iter().any(|build| {
                build.contains(self.caller)
                    && build.contains(&target.file)
                    && active.is_subset(build)
                    && inactive.is_disjoint(build)
                    && proves(Some(build))
            })
        })
    }

    /// Include method and shape files along the same paths selection reads.
    fn files(&self, root: &GoOwnerIdentity, target: &FunctionId) -> Option<BTreeSet<String>> {
        let mut files = BTreeSet::from([self.caller.to_owned(), target.file.clone()]);
        let (mut seen, mut pending) = (BTreeSet::from([root]), vec![root]);
        while let Some(owner) = pending.pop() {
            if seen.len() > 256 {
                return None;
            }
            let graph = self.graph;
            let Some(entry) = graph.go_declaration_kind_index.get(owner) else {
                continue;
            };
            files.extend(entry.declaring_file.iter().cloned());
            files.extend(
                graph
                    .go_method_declarations
                    .get(owner)
                    .into_iter()
                    .flatten()
                    .filter(|method| {
                        method.method_name == self.name
                            || self
                                .required
                                .iter()
                                .any(|req| req.name == method.method_name)
                    })
                    .map(|method| method.defining_file.clone()),
            );
            let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
            if let Some(snapshot) = graph.go_promoted_selector_snapshot().owners.get(shape) {
                for fields in &snapshot.declarations {
                    files.insert(fields.defining_file.clone());
                    pending.extend(
                        fields
                            .embedded_fields
                            .iter()
                            .map(|f| &f.target)
                            .filter(|child| seen.insert(child)),
                    );
                }
            }
        }
        Some(files)
    }
}

pub(super) struct Selector<'graph, 'build> {
    pub(super) graph: &'graph CallGraph,
    pub(super) caller: &'build str,
    pub(super) build: Option<&'build BTreeSet<String>>,
}

pub(super) enum Selection<'a> {
    Method(&'a GoMethodDeclaration),
    Interface(Requirement),
    Absent,
    Unread(Option<&'a GoMethodDeclaration>),
}

impl<'graph> Selector<'graph, '_> {
    fn active(&self, file: &str) -> Option<bool> {
        let (visible, exact) =
            exact_cross_package_visibility(self.caller, file, &self.graph.go_file_profiles);
        if !visible || self.build.is_some_and(|build| !build.contains(file)) {
            return Some(false);
        }
        if self.build.is_none() && self.unstable(file) {
            return None;
        }
        exact.then_some(true)
    }

    fn unstable(&self, file: &str) -> bool {
        use super::build_profile::{build_profile_implies, GoBuildImplication};
        let profiles = &self.graph.go_file_profiles;
        profiles
            .get(self.caller)
            .zip(profiles.get(file))
            .is_none_or(|(caller, declaration)| {
                declaration.is_constrained()
                    && build_profile_implies(caller, declaration) != GoBuildImplication::Proven
            })
    }

    /// Breadth-first selector search. Only the earliest depth with a matching
    /// field or method matters. The same owner reached by two paths is ambiguous.
    pub(super) fn select(
        &self,
        root: &GoOwnerIdentity,
        namespace: &GoOwnerIdentity,
        name: &str,
        pointer: bool,
        addressable: bool,
    ) -> Selection<'graph> {
        use Selection::*;
        let graph = self.graph;
        let (mut pending, mut unread, mut budget) =
            (vec![(root, pointer, vec![root])], false, 256usize);
        while !pending.is_empty() {
            let (mut next, mut count, mut selected) = (Vec::new(), 0, Absent);
            let mut unread_at_next_depth = false;
            for (owner, pointer, path) in pending {
                let Some(left) = budget.checked_sub(1) else {
                    return Unread(None);
                };
                budget = left;
                if graph
                    .go_promoted_selector_snapshot()
                    .assertion_generic_owner(owner)
                {
                    unread = true;
                    continue;
                }
                let Some(entry) = graph.go_declaration_kind_index.get(owner) else {
                    unread = true;
                    continue;
                };
                let Some(file) = entry.declaring_file.as_deref() else {
                    unread = true;
                    continue;
                };
                match self.active(file) {
                    Some(false) => continue,
                    None => {
                        unread = true;
                        continue;
                    }
                    Some(true) => {}
                }
                if matches!(
                    entry.kind,
                    GoDeclarationKind::Interface { .. }
                        | GoDeclarationKind::AliasToInterface { .. }
                ) {
                    match graph.go_operand_methods(owner, self.caller, &mut BTreeMap::new()) {
                        Some(methods) => {
                            if let Some(found) = methods.iter().find(|req| {
                                req.name == name
                                    && graph.go_may_supply_name(&req.owner, namespace, name)
                            }) {
                                count += 1;
                                selected = Interface(found.clone());
                            }
                        }
                        None => unread = true,
                    }
                    continue;
                }
                if graph.go_may_supply_name(owner, namespace, name) {
                    for method in graph
                        .go_method_declarations
                        .get(owner)
                        .into_iter()
                        .flatten()
                        .filter(|method| method.method_name == name)
                    {
                        match self.active(&method.defining_file) {
                            Some(false) => continue,
                            None => {
                                unread = true;
                                continue;
                            }
                            Some(true) => {}
                        }
                        count += 1;
                        selected = if method.generic {
                            Unread(Some(method))
                        } else if pointer || addressable || !method.is_pointer_receiver {
                            Method(method)
                        } else {
                            Absent
                        };
                    }
                }
                let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
                if let Some(snapshot) = graph.go_promoted_selector_snapshot().owners.get(shape) {
                    let [fields] = snapshot.declarations.as_slice() else {
                        unread = true;
                        continue;
                    };
                    if self.active(&fields.defining_file) != Some(true) {
                        unread = true;
                        continue;
                    }
                    if graph.go_may_supply_name(shape, namespace, name)
                        && (fields.ordinary_fields.contains(name)
                            || fields.embedded_fields.iter().any(|f| f.selector == name))
                    {
                        count += 1;
                    }
                    // The type behind such a field can only supply names at the next depth.
                    // The snapshot already retains its own selector in ordinary_fields.
                    next.extend(
                        fields
                            .embedded_fields
                            .iter()
                            .filter(|field| !path.contains(&&field.target))
                            .map(|field| {
                                let mut branch = path.clone();
                                branch.push(&field.target);
                                (&field.target, pointer || field.pointer, branch)
                            }),
                    );
                    unread_at_next_depth |= !fields.unresolved_embedded_fields.is_empty();
                } else if !entry.embed_fieldless {
                    unread = true;
                }
            }
            if count != 0 {
                return match (count, unread, selected) {
                    (1, true, Method(method)) => Unread(Some(method)),
                    (_, true, _) => Unread(None),
                    (1, false, selected) => selected,
                    _ => Absent,
                };
            }
            unread |= unread_at_next_depth;
            pending = next;
        }
        if unread {
            Unread(None)
        } else {
            Absent
        }
    }
}

#[cfg(test)]
#[path = "assertion_proof_tests.rs"]
mod assertion_proof_boundary;
