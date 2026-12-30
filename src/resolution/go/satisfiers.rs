//! Go satisfier memo scoped to a borrowed call graph.
use super::asserted_operand::{OperandMethodCache, OperandMethods};
use super::interface_methods::same_package;
use super::owner_partition_s4::GoInterfaceReads;
use crate::call_graph::go::method_values::GoMethodValueFacts;
use crate::resolution::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

pub(super) mod array_lengths;
pub(crate) use array_lengths::is_length_literal;
mod builds;
mod compute;
mod forward;
mod outcome;
mod packages;
pub(crate) use forward::PreservedReturns;
#[cfg(test)]
mod reference;
mod supply;
#[cfg(test)]
mod tests;

/// A method of an interface: its signature, and the interface that declares it, whose package
/// is part of an unexported name and is where the names of the signature are read.
pub(super) struct GoRequirement {
    pub(super) signature: String,
    pub(super) owner: GoOwnerIdentity,
}

pub(super) type Requirements = BTreeMap<String, GoRequirement>;

/// Whether an unexported method of `required` is of another package than the type `owner`.
fn unexported_of_another_package(required: &Requirements, owner: &GoOwnerIdentity) -> bool {
    required.iter().any(|(name, method)| {
        !name.starts_with(char::is_uppercase) && !same_package(&method.owner, owner)
    })
}

// None means one of the visible declarations introduced a nonliteral length
// through an alias, so its signature cannot establish promoted supply.
type PromotedRequirementFiles<'a> = BTreeMap<&'a str, Option<BTreeSet<&'a str>>>;

impl CallGraph {
    /// Field-local dispatch needs every embedded requirement. Declared suppliers also
    /// compare array lengths by spelling, even on methods other than the one called.
    pub(super) fn go_field_local_interface_requirements_are_safe(
        &self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
    ) -> bool {
        let mut reads = GoInterfaceReads::new();
        let (selection, files) =
            self.go_satisfier_requirements(owner, caller_file, true, Some(&mut reads));
        selection.value.is_some_and(|methods| {
            methods.into_iter().all(|(name, method)| {
                !array_lengths::has_array_length(&method.signature)
                    && files.get(name.as_str()).is_some_and(Option::is_some)
            }) && self.go_interface_embeds_were_read(caller_file, &reads)
        })
    }

    pub(super) fn go_satisfier_requirements<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
        include_promoted: bool,
        mut reads: Option<&mut GoInterfaceReads<'a>>,
    ) -> (
        go::owner_partition::GoPartitionSelection<Requirements>,
        PromotedRequirementFiles<'a>,
    ) {
        let mut files = PromotedRequirementFiles::new();
        let selection = go::owner_partition_s4::select_interface_signatures_recording_files(
            owner,
            caller_file,
            self.go_owner_reference_mode(owner, caller_file),
            &self.go_interface_declarations,
            &self.go_file_profiles,
            |_, method, file, alias_array_length| {
                if include_promoted {
                    let defining_files =
                        files.entry(method).or_insert_with(|| Some(BTreeSet::new()));
                    if alias_array_length {
                        *defining_files = None;
                    } else if let Some(defining_files) = defining_files {
                        defining_files.insert(file);
                    }
                }
            },
            reads.as_deref_mut(),
        );
        // Only an interface that this reading gives up is read by identity, so no other one
        // can change.
        if selection.evidence.uncertain {
            if let Some(reads) = &mut reads {
                reads.clear();
            }
            if let Some(read) =
                self.go_embedding_requirements(owner, caller_file, include_promoted, reads)
            {
                return read;
            }
        }
        let own = |(name, signature)| {
            let owner = owner.clone();
            (name, GoRequirement { signature, owner })
        };
        let value = selection
            .value
            .map(|methods| methods.into_iter().map(own).collect());
        let evidence = selection.evidence;
        (
            go::owner_partition::GoPartitionSelection { value, evidence },
            files,
        )
    }

    /// The requirements of an interface with an embed of another package.
    fn go_embedding_requirements<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
        include_promoted: bool,
        reads: Option<&mut GoInterfaceReads<'a>>,
    ) -> Option<(
        go::owner_partition::GoPartitionSelection<Requirements>,
        PromotedRequirementFiles<'a>,
    )> {
        let mut evidence = go::owner_partition::GoPartitionEvidence::default();
        let methods = self.go_interface_methods_recording_declarations(
            owner,
            caller_file,
            &mut evidence,
            reads,
        )?;
        evidence.recovered |= evidence.filtered_declarations > 0;
        let mut files = PromotedRequirementFiles::new();
        let mut requirements = Requirements::new();
        for (name, method) in methods {
            if include_promoted {
                let defining = (!method.alias_array_length).then_some(method.files);
                files.insert(name, defining);
            }
            let requirement = GoRequirement {
                signature: method.signature.to_string(),
                owner: method.owner,
            };
            requirements.insert(name.to_string(), requirement);
        }
        let value = Some(requirements);
        Some((
            go::owner_partition::GoPartitionSelection { value, evidence },
            files,
        ))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::resolution) struct GoCallerScopedSatisfiers<'a> {
    pub(in crate::resolution) interface_selected: bool,
    pub(in crate::resolution) selection:
        super::owner_partition::GoPartitionSelection<Vec<&'a FunctionId>>,
    pub(in crate::resolution) promoted: GoProvenPromotedSupplyTelemetry,
    // Caller-visible single-body selection before per-build matching.
    previous: Vec<&'a FunctionId>,
    // The same selection restricted to types supplying every method directly.
    direct: Vec<&'a FunctionId>,
    proofs: Arc<[forward::SupplierProof<'a>]>,
    reads: Arc<GoInterfaceReads<'a>>,
    forwarded: Arc<[forward::ForwardedBody<'a>]>,
    withheld: usize,
}

type Key = (GoOwnerIdentity, String, String, bool);
type Entry<'a> = Arc<OnceLock<GoCallerScopedSatisfiers<'a>>>;
type Shard<'a> = Mutex<BTreeMap<Key, Entry<'a>>>;
const SHARDS: usize = 16;

pub(crate) struct GoSatisfierMemo<'a> {
    graph: &'a CallGraph,
    pub(crate) method_values: Option<&'a GoMethodValueFacts>,
    entries: [Shard<'a>; SHARDS],
    raw: [Shard<'a>; SHARDS],
    operand_methods: Mutex<OperandMethodCache>,
    #[cfg(test)]
    computations: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    reference: bool,
    #[cfg(test)]
    observe_assembly_phases: bool,
    #[cfg(test)]
    phase: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    requests: [std::sync::atomic::AtomicUsize; 3],
}

impl<'a> GoSatisfierMemo<'a> {
    pub(crate) fn new(graph: &'a CallGraph) -> Self {
        Self::with_phase_observation(graph, true)
    }

    pub(in crate::resolution) fn for_receiver_pass(graph: &'a CallGraph) -> Self {
        Self::with_phase_observation(graph, false)
    }

    fn with_phase_observation(graph: &'a CallGraph, _observe_assembly_phases: bool) -> Self {
        Self {
            graph,
            method_values: None,
            entries: std::array::from_fn(|_| Mutex::new(BTreeMap::new())),
            raw: std::array::from_fn(|_| Mutex::new(BTreeMap::new())),
            operand_methods: Mutex::new(OperandMethodCache::new()),
            #[cfg(test)]
            computations: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            reference: reference_enabled(),
            #[cfg(test)]
            observe_assembly_phases: _observe_assembly_phases,
            #[cfg(test)]
            phase: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            requests: std::array::from_fn(|_| std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    pub(super) fn operand_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
    ) -> Option<OperandMethods> {
        self.graph
            .go_operand_methods(owner, caller, &mut self.operand_methods.lock().unwrap())
    }

    pub(crate) fn operand_is_readable(&self, owner: &GoOwnerIdentity, caller: &str) -> bool {
        self.operand_methods(owner, caller).is_some()
    }

    pub(crate) fn graph(&self) -> &'a CallGraph {
        self.graph
    }

    #[cfg(test)]
    pub(crate) fn set_phase(&self, phase: usize) {
        self.phase
            .store(phase, std::sync::atomic::Ordering::Relaxed);
    }

    pub(in crate::resolution) fn get(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
        include_promoted: bool,
    ) -> GoCallerScopedSatisfiers<'a> {
        #[cfg(test)]
        self.requests[self.phase.load(std::sync::atomic::Ordering::Relaxed)]
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self::cached(
            &self.entries,
            owner,
            method,
            caller_file,
            include_promoted,
            || {
                #[cfg(test)]
                self.computations
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let raw = |owner: &GoOwnerIdentity| {
                    self.get_raw(owner, method, caller_file, include_promoted)
                };
                self.graph
                    .go_follow_interface_suppliers(owner, caller_file, raw(owner), raw)
            },
        )
    }

    pub(in crate::resolution) fn get_raw(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
        include_promoted: bool,
    ) -> GoCallerScopedSatisfiers<'a> {
        Self::cached(
            &self.raw,
            owner,
            method,
            caller_file,
            include_promoted,
            || {
                #[cfg(test)]
                if self.reference {
                    return self.graph.go_reference_raw_satisfiers(
                        owner,
                        method,
                        caller_file,
                        include_promoted,
                    );
                }
                self.graph.go_raw_caller_scoped_satisfiers(
                    owner,
                    method,
                    caller_file,
                    include_promoted,
                )
            },
        )
    }

    fn cached(
        shards: &[Shard<'a>; SHARDS],
        owner: &GoOwnerIdentity,
        method: &str,
        caller: &str,
        promoted: bool,
        compute: impl FnOnce() -> GoCallerScopedSatisfiers<'a>,
    ) -> GoCallerScopedSatisfiers<'a> {
        let mut hasher = DefaultHasher::new();
        (
            &owner.package_dir,
            &owner.package_clause,
            &owner.name,
            method,
            caller,
            promoted,
        )
            .hash(&mut hasher);
        let key = (
            owner.clone(),
            method.to_string(),
            caller.to_string(),
            promoted,
        );
        let entry = shards[hasher.finish() as usize % SHARDS]
            .lock()
            .expect("Go satisfier memo lock")
            .entry(key)
            .or_default()
            .clone();
        // A final entry can wait on a raw entry, which never asks either table.
        entry.get_or_init(compute).clone()
    }

    pub(crate) fn resolve_site_execution(&self, site: &CallSite) -> Vec<ResolvedCallee<'a>> {
        filter_func_value_fanout(
            self.graph
                .with_execution_link(site, self.resolve_call_site_full(site))
                .resolved,
        )
    }

    /// The binding outcome (`CallGraph::resolve_call_site_binding`): the CPG decides by it.
    pub(crate) fn resolve_call_site_full(&self, site: &CallSite) -> ResolutionOutcome<'a> {
        #[cfg(test)]
        if self.reference && self.method_values.is_none() {
            return with_reference(|| self.graph.resolve_call_site_binding(site));
        }
        let outcome = self
            .graph
            .resolve_call_site_candidates_with_go_memo(site, Some(self));
        self.graph.admit_and_filter_family(site, outcome)
    }

    /// The same reported grades as `CallGraph::resolve_call_site_full`.
    pub(crate) fn resolve_call_site_reported(&self, site: &CallSite) -> ResolutionOutcome<'a> {
        self.graph.report(site, self.resolve_call_site_full(site))
    }
}

#[cfg(test)]
thread_local! {
    static REFERENCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(in crate::resolution) fn reference_enabled() -> bool {
    REFERENCE.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn with_reference<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            REFERENCE.with(|flag| flag.set(self.0));
        }
    }
    let _reset = Reset(REFERENCE.with(|flag| flag.replace(true)));
    f()
}

/// Shared CPG emission seam; the ordinary graph implementation keeps serial
/// reference helpers and their fanout filtering identical. Both resolve the binding outcome.
pub(crate) trait CpgCallResolver {
    fn call_graph(&self) -> &CallGraph;
    fn resolve_site_binding(&self, site: &CallSite) -> Vec<ResolvedCallee<'_>>;

    /// Check export authority for the candidate already selected at this site.
    fn js_ts_props_export_matches(
        &self,
        site: &CallSite,
        target: &FunctionId,
        parsed: &crate::ast::ParsedFile,
    ) -> bool {
        self.call_graph()
            .js_ts_props_export_matches(site, target, parsed)
    }
}

impl CpgCallResolver for CallGraph {
    fn call_graph(&self) -> &CallGraph {
        self
    }

    fn resolve_site_binding(&self, site: &CallSite) -> Vec<ResolvedCallee<'_>> {
        self.resolve_call_site_binding_targets(site)
    }
}

impl CpgCallResolver for GoSatisfierMemo<'_> {
    fn call_graph(&self) -> &CallGraph {
        self.graph()
    }

    fn resolve_site_binding(&self, site: &CallSite) -> Vec<ResolvedCallee<'_>> {
        filter_func_value_fanout(self.resolve_call_site_full(site).resolved)
    }
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
struct MemoObservation {
    computations: usize,
    requests: [usize; 3],
}

#[cfg(test)]
struct PhaseObservation {
    files: Vec<String>,
    counts: Vec<MemoObservation>,
}

#[cfg(test)]
thread_local! {
    static PHASE_COUNTS: std::cell::RefCell<Option<PhaseObservation>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn observe_phases<T>(files: Vec<String>, f: impl FnOnce() -> T) -> (T, Vec<MemoObservation>) {
    struct Reset(Option<PhaseObservation>);
    impl Drop for Reset {
        fn drop(&mut self) {
            PHASE_COUNTS.with(|slot| slot.replace(self.0.take()));
        }
    }
    let _reset = Reset(PHASE_COUNTS.with(|slot| {
        slot.replace(Some(PhaseObservation {
            files,
            counts: Vec::new(),
        }))
    }));
    let result = f();
    let counts = PHASE_COUNTS.with(|slot| slot.replace(None).unwrap().counts);
    (result, counts)
}

#[cfg(test)]
impl Drop for GoSatisfierMemo<'_> {
    fn drop(&mut self) {
        if !self.observe_assembly_phases {
            return;
        }
        PHASE_COUNTS.with(|slot| {
            if let Some(observation) = slot.borrow_mut().as_mut() {
                if observation
                    .files
                    .iter()
                    .eq(self.graph.go_file_profiles.keys())
                {
                    observation.counts.push(MemoObservation {
                        computations: self.computations.load(std::sync::atomic::Ordering::Relaxed),
                        requests: std::array::from_fn(|i| {
                            self.requests[i].load(std::sync::atomic::Ordering::Relaxed)
                        }),
                    });
                }
            }
        });
    }
}
