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
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolvedCallee};
use petgraph::visit::EdgeRef;

pub(super) const MAX_GO_INTERFACE_RETURN_TARGETS: usize = 5;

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
) -> Option<&'a CallSite> {
    (parsed.language == Language::Go
        && site.origin == CallSiteOrigin::Source
        && candidates.len() > 1
        && candidates
            .iter()
            .any(|entry| entry.kind == ResolutionKind::InterfaceDispatch))
    .then_some(site)
}

pub(super) enum ReturnPool<'a> {
    Single(&'a ResolvedCallee<'a>),
    Interface(Vec<&'a ResolvedCallee<'a>>),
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
        parsed: &ParsedFile,
        interface_site: Option<&CallSite>,
        candidates: &'a [ResolvedCallee<'a>],
    ) -> Self {
        use ResolutionConfidence::{Exact, NameOnly};
        if let [only] = candidates {
            if only.confidence == Exact {
                return Self::Single(only);
            }
        }
        let has_exact = candidates.iter().any(|entry| entry.confidence == Exact);
        let mixed = has_exact && candidates.iter().any(|entry| entry.confidence == NameOnly);
        if let Some(site) = interface_site.and_then(|site| tracked_site(parsed, site, candidates)) {
            if source_call(parsed, site).is_none() {
                return Self::Skipped(Skipped::UnsupportedCall);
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
            match targets.len() {
                2..=MAX_GO_INTERFACE_RETURN_TARGETS => return Self::Interface(targets),
                count if count > MAX_GO_INTERFACE_RETURN_TARGETS => {
                    return Self::Skipped(Skipped::GoTargetLimit)
                }
                _ => {}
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
    // Only methods that produced a return edge can start an extra walk.
    by_owner: BTreeMap<Owner, BTreeSet<GoCall>>,
    /// ReturnValue endpoints that no singleton call uses.
    pub(super) extra_inputs: BTreeSet<usize>,
    /// Sites whose shortcut the one-target assembly would suppress.
    certified: BTreeSet<(GoCall, FunctionId)>,
}

impl GoReturnSites {
    pub(super) fn is_empty(&self) -> bool {
        self.results.is_empty()
    }

    pub(crate) fn is_result(&self, node: NodeIndex) -> bool {
        self.results.contains_key(&node.index())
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
        certified: bool,
        results: impl IntoIterator<Item = NodeIndex>,
    ) {
        let call = GoCall::from(site);
        for result in results {
            self.results.insert(result.index(), call.clone());
        }
        self.by_owner
            .entry((target.file.clone(), target.name.clone(), target.start_line))
            .or_default()
            .insert(call.clone());
        self.bindings
            .entry(call.clone())
            .or_insert_with(|| targets.iter().map(|entry| entry.target.clone()).collect());
        if certified {
            self.certified.insert((call, target.clone()));
        }
    }
}

/// A singleton projection of an admitted interface pool. This view is used in a separate
/// walk, so selection and replay cannot change the original root's parents or refusals.
#[derive(Debug)]
pub(super) struct GoVariant {
    pub(super) kept: FunctionId,
    pub(super) removed: Vec<FunctionId>,
}

impl GoVariant {
    pub(super) fn removes(&self, target: &FunctionId) -> bool {
        self.removed.contains(target)
    }

    pub(super) fn removes_owner(&self, owner: (&str, &str, usize)) -> bool {
        self.removed
            .iter()
            .any(|target| borrow_owner(target) == owner)
    }

    fn only_target(&self, targets: &[FunctionId]) -> bool {
        targets.contains(&self.kept)
            && targets
                .iter()
                .all(|target| target == &self.kept || self.removes(target))
    }

    pub(super) fn admits(
        &self,
        sites: &GoReturnSites,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        sites.result_binding(to).is_some_and(|(_, targets)| {
            self.only_target(targets) && cpg.node_owner(from) == Some(borrow_owner(&self.kept))
        })
    }

    pub(super) fn supplies_input(&self, cpg: &CodePropertyGraph, node: NodeIndex) -> bool {
        cpg.graph.edges(node).any(|edge| {
            matches!(edge.weight(), CpgEdge::ReturnFlow { .. })
                && self.admits(&cpg.go_return_sites, cpg, node, edge.target())
        })
    }

    pub(super) fn suppresses(
        &self,
        sites: &GoReturnSites,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> bool {
        sites.result_binding(to).is_some_and(|(call, targets)| {
            let (start, end) = super::trace_cuts::byte_span(cpg.node(from));
            self.only_target(targets)
                && call.span.0 <= start
                && end <= call.span.1
                && sites.certified(call, &self.kept)
        })
    }
}

fn borrow_owner(target: &FunctionId) -> (&str, &str, usize) {
    (&target.file, &target.name, target.start_line)
}
