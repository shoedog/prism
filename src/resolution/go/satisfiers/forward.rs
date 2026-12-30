//! Build witnesses for bodies behind embedded interfaces.
use super::packages::PathPackages;
use super::*;
use crate::resolution::go::build_profile::profiles_match_build;
use crate::resolution::go::owner_partition::exact_cross_package_visibility;

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BuildCondition {
    active: BTreeSet<String>,
    inactive: BTreeSet<String>,
    pub(super) packages: PathPackages,
}

impl BuildCondition {
    pub(super) fn partition(
        graph: &CallGraph,
        files: &BTreeSet<String>,
        active: &BTreeSet<String>,
    ) -> Self {
        let mut condition = Self::default();
        for file in files
            .iter()
            .filter(|file| graph.go_file_profiles[*file].is_constrained())
        {
            if active.contains(file) {
                condition.active.insert(file.clone());
            } else {
                condition.inactive.insert(file.clone());
            }
        }
        condition
    }

    fn join(&self, other: &Self, graph: &CallGraph) -> Self {
        let join = |left: &BTreeSet<String>, right: &BTreeSet<String>| {
            if left.is_empty() || right.is_empty() {
                return if left.is_empty() {
                    right.clone()
                } else {
                    left.clone()
                };
            }
            // Equivalent file constraints must not multiply states around a cycle.
            let mut seen = BTreeSet::new();
            left.union(right)
                .filter(|file| {
                    let profile = &graph.go_file_profiles[*file];
                    seen.insert((&profile.goos, &profile.goarch, &profile.build_expr))
                })
                .cloned()
                .collect()
        };
        Self {
            active: join(&self.active, &other.active),
            inactive: join(&self.inactive, &other.inactive),
            packages: self.packages.join(&other.packages),
        }
    }

    fn check(&self, graph: &CallGraph) -> Option<bool> {
        if !self.active.is_disjoint(&self.inactive) {
            return Some(false);
        }
        if self.active.is_empty() && self.inactive.is_empty() {
            return Some(true);
        }
        let profiles = |files: &BTreeSet<String>| {
            files
                .iter()
                .map(|file| graph.go_file_profiles.get(file))
                .collect::<Option<Vec<_>>>()
        };
        profiles_match_build(&profiles(&self.active)?, &profiles(&self.inactive)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Supplied<'a> {
    Body(&'a GoOwnerIdentity, &'a FunctionId),
    Through(&'a GoOwnerIdentity),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SupplierProof<'a> {
    pub(super) carrier: &'a GoOwnerIdentity,
    pub(super) supplied: Supplied<'a>,
    pub(super) condition: BuildCondition,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ForwardedBody<'a> {
    pub(super) carrier: &'a GoOwnerIdentity,
    pub(super) body: &'a FunctionId,
    pub(super) condition: BuildCondition,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PreservedReturns<'a> {
    pub(crate) ordinary: Option<&'a FunctionId>,
    // An empty old pool still distinguishes forwarding from ordinary dispatch.
    pub(crate) unforwarded: Option<Vec<&'a FunctionId>>,
}

impl PreservedReturns<'_> {
    pub(crate) fn was_single(&self) -> bool {
        self.unforwarded
            .as_ref()
            .is_some_and(|pool| pool.len() == 1)
    }
}

struct ForwardSearch<'a, 'q> {
    graph: &'a CallGraph,
    caller: &'q str,
    checked: BTreeMap<BuildCondition, Option<bool>>,
    withheld: usize,
}

impl ForwardSearch<'_, '_> {
    fn viable(&mut self, condition: &BuildCondition) -> bool {
        if !condition.packages.coexist(self.graph, self.caller) {
            return false;
        }
        if condition.active.is_empty() && condition.inactive.is_empty() {
            return true;
        }
        match *self
            .checked
            .entry(condition.clone())
            .or_insert_with(|| condition.check(self.graph))
        {
            Some(viable) => viable,
            None => {
                self.withheld += 1;
                false
            }
        }
    }

    // The type must have exactly one visible declaration in this build.
    fn declarations<'a>(
        &mut self,
        mut conditions: Vec<BuildCondition>,
        files: impl IntoIterator<Item = &'a str>,
    ) -> Vec<BuildCondition> {
        let mut visible = BTreeSet::new();
        for file in files {
            match exact_cross_package_visibility(self.caller, file, &self.graph.go_file_profiles) {
                (true, true) => {
                    visible.insert(file.to_string());
                }
                (true, false) => {
                    self.withheld += 1;
                    return Vec::new();
                }
                _ => {}
            }
        }
        if visible.len() == 1
            && !self.graph.go_file_profiles[visible.first().unwrap()].is_constrained()
        {
            for condition in &mut conditions {
                condition
                    .packages
                    .include(self.graph, visible.iter().map(String::as_str));
            }
            conditions.retain(|condition| condition.packages.coexist(self.graph, self.caller));
            return conditions;
        }
        if visible.is_empty() {
            self.withheld += 1;
            return Vec::new();
        }
        let choices = visible
            .iter()
            .map(|file| {
                let mut choice = BuildCondition::partition(
                    self.graph,
                    &visible,
                    &BTreeSet::from([file.clone()]),
                );
                choice.packages.include(self.graph, [file.as_str()]);
                choice
            })
            .collect::<Vec<_>>();
        let mut combined = Vec::new();
        for condition in conditions {
            for choice in &choices {
                let joined = condition.join(choice, self.graph);
                if self.viable(&joined) {
                    combined.push(joined);
                }
            }
        }
        combined
    }

    fn receiver(
        &mut self,
        owner: &GoOwnerIdentity,
        conditions: Vec<BuildCondition>,
    ) -> Vec<BuildCondition> {
        use crate::resolution::go::concrete_receiver::GoDeclarationKind::*;
        if self
            .graph
            .go_promoted_selector_snapshot()
            .assertion_generic_owner(owner)
        {
            self.withheld += 1;
            return Vec::new();
        }
        let index = &self.graph.go_import_facts.index;
        if index
            .dirs
            .get(dir_of(self.caller))
            .is_some_and(|facts| facts.import_path.is_some())
            && !index.has_unique_package_path(&owner.package_dir)
        {
            self.withheld += 1;
            return Vec::new();
        }
        let Some(entry) = self.graph.go_declaration_kind_index.get(owner) else {
            self.withheld += 1;
            return Vec::new();
        };
        match &entry.kind {
            Struct { .. } | DefinedNonInterface { .. } => {
                self.declarations(conditions, entry.declaring_file.as_deref())
            }
            AmbiguousProfileConflict if !entry.unread_alias => self.declarations(
                conditions,
                self.graph
                    .go_field_types
                    .get(owner)
                    .into_iter()
                    .flatten()
                    .map(|declaration| declaration.defining_file.as_str()),
            ),
            _ => {
                self.withheld += 1;
                Vec::new()
            }
        }
    }

    fn requirements(
        &mut self,
        raw: &GoCallerScopedSatisfiers<'_>,
        condition: BuildCondition,
    ) -> Vec<BuildCondition> {
        if raw.reads.is_empty()
            || !self
                .graph
                .go_interface_embeds_were_read(self.caller, &raw.reads)
        {
            self.withheld += 1;
            return Vec::new();
        }
        raw.reads
            .values()
            .fold(vec![condition], |conditions, declarations| {
                self.declarations(
                    conditions,
                    declarations.iter().map(|d| d.defining_file.as_str()),
                )
            })
    }

    fn advance<'a>(
        &mut self,
        entry: &GoCallerScopedSatisfiers<'a>,
        condition: BuildCondition,
    ) -> BTreeSet<(Supplied<'a>, BuildCondition)> {
        let mut next = BTreeSet::new();
        if entry.selection.value.is_none() {
            self.withheld += 1;
            return next;
        }
        for condition in self.requirements(entry, condition) {
            for proof in entry.proofs.iter() {
                let joint = condition.join(&proof.condition, self.graph);
                if !self.viable(&joint) {
                    continue;
                }
                let builds = self.receiver(proof.carrier, vec![joint]);
                let builds = match proof.supplied {
                    Supplied::Body(owner, _) if owner != proof.carrier && !builds.is_empty() => {
                        self.receiver(owner, builds)
                    }
                    _ => builds,
                };
                next.extend(builds.into_iter().map(|build| (proof.supplied, build)));
            }
        }
        next
    }
}

impl CallGraph {
    pub(in crate::resolution) fn go_compute_caller_scoped_satisfiers<'a>(
        &'a self,
        interface: &GoOwnerIdentity,
        method: &str,
        caller: &str,
        promoted: bool,
    ) -> GoCallerScopedSatisfiers<'a> {
        let raw = |owner: &GoOwnerIdentity| {
            self.go_raw_caller_scoped_satisfiers(owner, method, caller, promoted)
        };
        self.go_follow_interface_suppliers(interface, caller, raw(interface), raw)
    }

    pub(super) fn go_follow_interface_suppliers<'a>(
        &'a self,
        root: &GoOwnerIdentity,
        caller: &str,
        mut answer: GoCallerScopedSatisfiers<'a>,
        raw: impl Fn(&GoOwnerIdentity) -> GoCallerScopedSatisfiers<'a>,
    ) -> GoCallerScopedSatisfiers<'a> {
        if answer.selection.value.is_none()
            || !answer
                .proofs
                .iter()
                .any(|proof| matches!(proof.supplied, Supplied::Through(_)))
        {
            return answer;
        }
        let mut search = ForwardSearch {
            graph: self,
            caller,
            checked: BTreeMap::new(),
            withheld: 0,
        };
        let caller_files = BTreeSet::from([caller.to_string()]);
        let mut initial = BuildCondition::partition(self, &caller_files, &caller_files);
        initial.packages.include(self, [caller]);
        let mut pending = Vec::new();
        for condition in search.requirements(&answer, initial) {
            for proof in answer.proofs.iter() {
                if let Supplied::Through(interface) = proof.supplied {
                    let joint = condition.join(&proof.condition, self);
                    if search.viable(&joint) {
                        for joint in search.receiver(proof.carrier, vec![joint]) {
                            pending.push((proof.carrier, interface, joint));
                        }
                    }
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut bodies = BTreeSet::new();
        let mut read = BTreeMap::from([(root, answer.clone())]);
        let mut steps = BTreeMap::new();
        while let Some((carrier, interface, condition)) = pending.pop() {
            if !seen.insert((carrier, interface, condition.clone())) {
                continue;
            }
            // Carriers can reach the same interface and build. Share the proof,
            // retaining each origin for the operand check at an assertion.
            let next = steps
                .entry((interface, condition.clone()))
                .or_insert_with(|| {
                    let entry = read.entry(interface).or_insert_with(|| raw(interface));
                    search.advance(entry, condition)
                });
            for (supplied, condition) in next.iter() {
                match *supplied {
                    Supplied::Body(_, body) => {
                        bodies.insert(ForwardedBody {
                            carrier,
                            body,
                            condition: condition.clone(),
                        });
                    }
                    Supplied::Through(next) => pending.push((carrier, next, condition.clone())),
                }
            }
        }
        answer.forwarded = bodies.into_iter().collect::<Vec<_>>().into();
        answer.withheld += search.withheld
            + read
                .iter()
                .filter(|(owner, _)| **owner != root)
                .map(|(_, entry)| entry.withheld)
                .sum::<usize>();
        answer
    }
}

impl CallGraph {
    pub(super) fn go_add_forwarded_bodies<'a>(
        &'a self,
        site: &CallSite,
        asserted: Option<&GoOwnerIdentity>,
        targets: &mut Vec<&'a FunctionId>,
        forwarded: &[ForwardedBody<'a>],
        memo: Option<&GoSatisfierMemo<'a>>,
    ) {
        use crate::resolution::go::assertion_proof::AssertionSearch;
        if forwarded.is_empty() {
            return;
        }
        let add = |targets: &mut Vec<&'a FunctionId>, hit: &ForwardedBody<'a>| {
            if arity_admits(
                site.arg_count,
                site.arg_spread,
                self.method_arity.get(hit.body),
            ) {
                targets.push(hit.body);
            }
        };
        let operand = self.go_assertion_operand(site, memo);
        if operand.is_none()
            && (site.receiver_recovery == Some(ReceiverRecovery::TypeAssertion)
                || site
                    .qualifier
                    .as_ref()
                    .is_some_and(|qualifier| qualifier.contains(".(")))
        {
            return;
        }
        if let Some(Some(operand)) = operand {
            let caller = &site.caller.file;
            let (operand, _) =
                crate::call_graph::go::asserted_operand::decode_direct_operand(operand);
            let Some(operand) = self.go_assertion_methods(&operand, caller, memo) else {
                return;
            };
            let Some(asserted) =
                asserted.and_then(|owner| self.go_assertion_methods(owner, caller, memo))
            else {
                return;
            };
            let Some(namespace) = asserted.iter().find(|req| req.name == site.callee_name) else {
                return;
            };
            let required = asserted.iter().chain(operand.iter()).collect::<Vec<_>>();
            let search = AssertionSearch {
                graph: self,
                caller,
                namespace: &namespace.owner,
                name: &site.callee_name,
                required: &required,
            };
            for hit in forwarded {
                if search.proves_carrier(
                    hit.carrier,
                    hit.body,
                    &hit.condition.active,
                    &hit.condition.inactive,
                    |files| {
                        let mut packages = hit.condition.packages.clone();
                        packages.include(
                            self,
                            files.iter().map(String::as_str).filter(|file| {
                                exact_cross_package_visibility(caller, file, &self.go_file_profiles)
                                    .0
                            }),
                        );
                        packages.coexist(self, caller)
                    },
                ) {
                    add(targets, hit);
                }
            }
        } else {
            for hit in forwarded {
                add(targets, hit);
            }
        }
        targets.sort_unstable();
        targets.dedup();
    }

    pub(crate) fn go_manifest_implementers<'a>(
        &'a self,
        recv_ty: &str,
        owner: Option<&GoOwnerIdentity>,
        interface: &str,
        site: &CallSite,
        asserted: Option<&GoOwnerIdentity>,
    ) -> Vec<&'a FunctionId> {
        if self.go_is_assertion_local(site) {
            return self
                .resolve_call_site_full(site)
                .resolved
                .into_iter()
                .map(|callee| callee.target)
                .collect();
        }
        let answer = self.go_visible_s4_implementers_with_memo(
            recv_ty,
            owner,
            interface,
            &site.callee_name,
            &site.caller.file,
            (true, None),
        );
        let mut targets = self.go_admitted_implementers(
            site,
            asserted,
            answer.selection.value.unwrap_or_default(),
            None,
        );
        self.go_add_forwarded_bodies(site, asserted, &mut targets, &answer.forwarded, None);
        targets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ast::ParsedFile, languages::Language};

    #[test]
    fn a_cycle_does_not_accumulate_equivalent_file_constraints() {
        let files = ["a.go", "b.go", "c.go"]
            .into_iter()
            .map(|file| {
                let source = "//go:build tag\n\npackage p";
                (
                    file.to_string(),
                    ParsedFile::parse(file, source, Language::Go).unwrap(),
                )
            })
            .collect();
        let graph = CallGraph::build(&files);
        let condition = |file: &str, active: bool| {
            let files = BTreeSet::from([file.to_string()]);
            let selected = if active {
                files.clone()
            } else {
                BTreeSet::new()
            };
            BuildCondition::partition(&graph, &files, &selected)
        };
        let a = condition("a.go", true);
        let b = condition("b.go", true);
        let c = condition("c.go", false);
        let joined = b.join(&a, &graph);
        assert_eq!(joined, a);
        assert_eq!(joined.check(&graph), Some(true));
        assert_eq!(joined.join(&c, &graph).check(&graph), Some(false));
    }
}
