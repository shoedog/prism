//! Admission and cached bindings for the additive Go interface return walk.
mod walk;
#[cfg(test)]
pub(super) use walk::go_return_projections;
pub(super) use walk::ReturnIndex;

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::{CodePropertyGraph, CpgEdge, ReturnFlowStats};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::go::satisfiers::PreservedReturns;
use crate::resolution::{
    dir_of, ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee,
};
use petgraph::visit::EdgeRef;

pub(super) const MAX_GO_INTERFACE_RETURN_TYPES: usize = 5;

pub(super) fn source_call<'a>(
    parsed: &'a ParsedFile,
    site: &CallSite,
) -> Option<tree_sitter::Node<'a>> {
    if site.origin != CallSiteOrigin::Source {
        return None;
    }
    source_call_at(parsed, (site.start_byte, site.end_byte))
}

pub(super) fn source_call_at(
    parsed: &ParsedFile,
    (start, end): (usize, usize),
) -> Option<tree_sitter::Node<'_>> {
    let call = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end)?;
    (call.byte_range() == (start..end)
        && parsed.language.is_call_node(call.kind())
        && !call.has_error())
    .then_some(call)
}

pub(super) fn tracked_site<'a>(
    parsed: &ParsedFile,
    site: &'a CallSite,
    candidates: &[ResolvedCallee<'_>],
    returns: &PreservedReturns<'_>,
) -> Option<&'a CallSite> {
    (parsed.language == Language::Go
        && site.origin == CallSiteOrigin::Source
        && (candidates.len() > 1 || returns.unforwarded.is_some())
        && candidates
            .iter()
            .any(|entry| entry.kind == ResolutionKind::InterfaceDispatch))
    .then_some(site)
}

pub(super) fn ordinary_return_target<'a>(
    outcome: &'a ResolutionOutcome<'a>,
) -> Option<&'a ResolvedCallee<'a>> {
    if outcome.preserved_returns.unforwarded.is_none() {
        super::build::singleton_exact(outcome)
            .or_else(|| preserved_target(&outcome.resolved, outcome.preserved_returns.ordinary))
    } else {
        preserved_target(&outcome.resolved, outcome.preserved_returns.ordinary)
    }
}

fn preserved_target<'a>(
    candidates: &'a [ResolvedCallee<'a>],
    preserved: Option<&FunctionId>,
) -> Option<&'a ResolvedCallee<'a>> {
    let target = preserved?;
    candidates
        .iter()
        .find(|entry| entry.target == target && entry.confidence == ResolutionConfidence::Exact)
}

pub(super) enum ReturnPool<'a> {
    Single(&'a ResolvedCallee<'a>),
    Interface {
        targets: Vec<&'a ResolvedCallee<'a>>,
        ordinary: Option<&'a ResolvedCallee<'a>>,
        capped: bool,
    },
    Skipped(Skipped),
}

#[derive(Clone, Copy)]
pub(super) enum Skipped {
    NameOnly,
    Multi,
    Mixed,
    GoTargetLimit,
    UnsupportedCall,
}

impl Skipped {
    pub(super) fn record(self, stats: &mut ReturnFlowStats) {
        match self {
            Self::NameOnly => stats.return_flow_skipped_nameonly += 1,
            Self::Multi | Self::UnsupportedCall => stats.return_flow_skipped_multi += 1,
            Self::Mixed => stats.return_flow_skipped_mixed += 1,
            Self::GoTargetLimit => stats.return_flow_skipped_go_target_limit += 1,
        }
    }
}

impl<'a> ReturnPool<'a> {
    pub(super) fn classify(
        graph: &CallGraph,
        parsed: &ParsedFile,
        interface_site: Option<&CallSite>,
        candidates: &'a [ResolvedCallee<'a>],
        preserved: &PreservedReturns<'_>,
    ) -> Self {
        use ResolutionConfidence::{Exact, NameOnly};
        if let [only] = candidates {
            if preserved.unforwarded.is_none() && only.confidence == Exact {
                return Self::Single(only);
            }
        }
        let has_exact = candidates.iter().any(|entry| entry.confidence == Exact);
        let mixed = has_exact && candidates.iter().any(|entry| entry.confidence == NameOnly);
        let ordinary = preserved_target(candidates, preserved.ordinary);
        if let Some(site) =
            interface_site.and_then(|site| tracked_site(parsed, site, candidates, preserved))
        {
            if source_call(parsed, site).is_none() {
                return ordinary.map_or(Self::Skipped(Skipped::UnsupportedCall), Self::Single);
            }
            let mut seen = BTreeSet::new();
            let targets: Vec<_> = candidates
                .iter()
                .filter(|entry| seen.insert(entry.target))
                .collect();
            let dispatch_only = candidates
                .iter()
                .all(|entry| entry.kind == ResolutionKind::InterfaceDispatch);
            if !dispatch_only || candidates.iter().any(|entry| entry.confidence != Exact) {
                return Self::Skipped(Skipped::Mixed);
            }
            if over_limit(graph, &targets) {
                let kept = preserved.unforwarded.as_ref().map(|base| {
                    targets
                        .iter()
                        .copied()
                        .filter(|entry| base.contains(&entry.target))
                        .collect::<Vec<_>>()
                });
                if let Some(targets) =
                    kept.filter(|pool| !pool.is_empty() && !over_limit(graph, pool))
                {
                    return Self::Interface {
                        targets,
                        ordinary,
                        capped: false,
                    };
                }
                let targets: Vec<_> = ordinary.into_iter().collect();
                return if targets.is_empty() {
                    Self::Skipped(Skipped::GoTargetLimit)
                } else {
                    Self::Interface {
                        targets,
                        ordinary,
                        capped: true,
                    }
                };
            }
            if targets.len() > 1 || (preserved.unforwarded.is_some() && !targets.is_empty()) {
                return Self::Interface {
                    targets,
                    ordinary,
                    capped: false,
                };
            }
        }
        Self::Skipped(if mixed {
            Skipped::Mixed
        } else if has_exact && candidates.len() > 1 {
            Skipped::Multi
        } else {
            Skipped::NameOnly
        })
    }
}

fn over_limit(graph: &CallGraph, targets: &[&ResolvedCallee<'_>]) -> bool {
    if targets.len() <= MAX_GO_INTERFACE_RETURN_TYPES {
        return false;
    }
    let mut types = BTreeSet::new();
    targets
        .iter()
        .filter(|entry| {
            let file = &entry.target.file;
            let package = graph
                .go_file_profiles
                .get(file)
                .map(|profile| profile.package_clause.as_str())
                .filter(|clause| !clause.is_empty());
            graph
                .method_owners
                .get(entry.target)
                .zip(package)
                .is_none_or(|(owner, clause)| types.insert((dir_of(file), clause, owner)))
        })
        .take(MAX_GO_INTERFACE_RETURN_TYPES + 1)
        .count()
        > MAX_GO_INTERFACE_RETURN_TYPES
}

pub(super) type Owner = (String, String, usize);

pub(super) fn matches_owner(target: &FunctionId, owner: &Owner) -> bool {
    (&target.file, &target.name, target.start_line) == (&owner.0, &owner.1, owner.2)
}

/// A physical source call. The byte range distinguishes calls on the same line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) struct GoCall {
    pub(super) file: String,
    pub(super) line: usize,
    pub(super) span: (usize, usize),
    pub(super) name: String,
}

impl From<&CallSite> for GoCall {
    fn from(site: &CallSite) -> Self {
        Self {
            file: site.caller.file.clone(),
            line: site.line,
            span: (site.start_byte, site.end_byte),
            name: site.callee_name.clone(),
        }
    }
}

pub(super) fn method_name(cg: &CallGraph, target: &FunctionId) -> String {
    cg.method_owners.get(target).map_or_else(
        || target.name.clone(),
        |owner| format!("{owner}.{}", target.name),
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoReturnSites {
    results: BTreeMap<usize, GoCall>,
    bindings: BTreeMap<GoCall, Vec<FunctionId>>,
    // Only methods that produced an additive return edge can start an extra walk.
    by_owner: BTreeMap<Owner, BTreeSet<GoCall>>,
    /// ReturnValue endpoints that no singleton call uses.
    pub(super) extra_inputs: BTreeSet<usize>,
    /// Sites whose shortcut the one-target assembly would suppress.
    certified: BTreeSet<(GoCall, FunctionId)>,
}

impl GoReturnSites {
    pub(super) fn is_empty(&self) -> bool {
        self.by_owner.is_empty()
    }

    pub(super) fn result_binding(&self, node: NodeIndex) -> Option<(&GoCall, &[FunctionId])> {
        let call = self.results.get(&node.index())?;
        Some((call, &self.bindings.get(call)?[..]))
    }

    pub(super) fn pools(&self, owner: &Owner) -> impl Iterator<Item = &[FunctionId]> {
        self.by_owner
            .get(owner)
            .into_iter()
            .flatten()
            .map(|call| self.bindings[call].as_slice())
    }

    pub(super) fn certified(&self, call: &GoCall, target: &FunctionId) -> bool {
        self.certified.contains(&(call.clone(), target.clone()))
    }

    pub(super) fn record(
        &mut self,
        site: &CallSite,
        targets: &[&ResolvedCallee<'_>],
        target: &FunctionId,
        additive: bool,
        certified: bool,
        results: impl IntoIterator<Item = NodeIndex>,
    ) {
        let call = GoCall::from(site);
        for result in results {
            self.results.insert(result.index(), call.clone());
        }
        if additive {
            self.by_owner
                .entry((target.file.clone(), target.name.clone(), target.start_line))
                .or_default()
                .insert(call.clone());
        }
        self.bindings
            .entry(call.clone())
            .or_insert_with(|| targets.iter().map(|entry| entry.target.clone()).collect());
        if certified {
            self.certified.insert((call, target.clone()));
        }
    }
}

impl CodePropertyGraph {
    pub(super) fn is_additive_go_return(&self, from: NodeIndex, to: NodeIndex) -> bool {
        self.go_return_sites
            .result_binding(to)
            .is_some_and(|(call, _)| {
                self.node_file_fn(from).is_some_and(|owner| {
                    self.go_return_sites
                        .by_owner
                        .get(&owner)
                        .is_some_and(|calls| calls.contains(call))
                })
            })
    }
}

/// A singleton projection of an admitted interface pool. This view is used in a separate
/// walk, so selection and replay cannot change the original root's parents or refusals.
#[derive(Debug)]
pub(super) struct GoVariant {
    pub(super) kept: FunctionId,
    pub(super) removed: Vec<FunctionId>,
    pub(super) singleton_site: Option<GoCall>,
    pub(super) cache: std::rc::Rc<ProjectionCache>,
    pub(super) cfg: std::rc::Rc<std::cell::RefCell<BTreeMap<(usize, NodeIndex), bool>>>,
}

#[derive(Debug, Default)]
pub(super) struct ProjectionCache {
    bindings: std::cell::RefCell<BTreeMap<(NodeIndex, NodeIndex), Option<GoCall>>>,
    pub(super) frames: std::cell::RefCell<
        BTreeMap<(NodeIndex, NodeIndex, bool), Option<super::trace_frames::EntryFrame>>,
    >,
}

impl ProjectionCache {
    fn with_binding<T>(
        &self,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
        read: impl FnOnce(Option<&GoCall>) -> T,
    ) -> T {
        let mut cache = self.bindings.borrow_mut();
        let call = cache.entry((from, to)).or_insert_with(|| {
            let call = GoCall::from(cpg.binding_site(from, to).ok()?);
            cpg.go_return_sites
                .bindings
                .contains_key(&call)
                .then_some(call)
        });
        read(call.as_ref())
    }
}

impl GoVariant {
    fn restricts(&self, call: &GoCall, targets: &[FunctionId]) -> bool {
        if let Some(site) = &self.singleton_site {
            return call == site;
        }
        targets.contains(&self.kept) && targets.iter().any(|target| self.removed.contains(target))
    }

    pub(super) fn restricts_descent(
        &self,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        self.cache.with_binding(cpg, from, to, |call| {
            call.is_some_and(|call| self.restricts(call, &cpg.go_return_sites.bindings[call]))
        })
    }

    pub(super) fn blocks_descent(
        &self,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        cpg.node_owner(to)
            .is_some_and(|owner| owner.1 == self.kept.name && owner != borrow_owner(&self.kept))
            && self.restricts_descent(cpg, from, to)
    }

    pub(super) fn admits(
        &self,
        sites: &GoReturnSites,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        sites.result_binding(to).is_some_and(|(call, targets)| {
            self.restricts(call, targets) && cpg.node_owner(from) == Some(borrow_owner(&self.kept))
        })
    }

    pub(super) fn supplies_input(&self, cpg: &CodePropertyGraph, node: NodeIndex) -> bool {
        cpg.graph.edges(node).any(|edge| {
            matches!(edge.weight(), CpgEdge::ReturnFlow { .. })
                && self.admits(&cpg.go_return_sites, cpg, node, edge.target())
        })
    }

    pub(super) fn shortcut_override(
        &self,
        sites: &GoReturnSites,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<bool> {
        let (call, targets) = sites.result_binding(to)?;
        let (start, end) = super::trace_cuts::byte_span(cpg.node(from));
        (self.restricts(call, targets) && call.span.0 <= start && end <= call.span.1)
            .then(|| sites.certified(call, &self.kept))
    }

    pub(super) fn blocks_ordinary_return(
        &self,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        cpg.go_return_sites
            .result_binding(to)
            .is_some_and(|(call, targets)| {
                self.restricts(call, targets)
                    && cpg.node_owner(from) != Some(borrow_owner(&self.kept))
            })
    }
}

fn borrow_owner(target: &FunctionId) -> (&str, &str, usize) {
    (&target.file, &target.name, target.start_line)
}
