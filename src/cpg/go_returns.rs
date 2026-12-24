//! Shared admission and the incomplete-site evidence a walk cannot get from return edges.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::{CodePropertyGraph, CpgNode, ReturnFlowStats, SameLineOrderView, VarAccess};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolvedCallee};

mod omissions;

pub(crate) use omissions::omission_notes;
pub use omissions::GoReturnGap;
pub(super) use omissions::{GapKind, PartialReason};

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
    Mixed(Option<usize>),
    GoTargetLimit(usize),
    UnsupportedCall,
}

impl Skipped {
    pub(super) fn record(self, stats: &mut ReturnFlowStats) -> Option<GapKind> {
        match self {
            Self::NameOnly => stats.return_flow_skipped_nameonly += 1,
            Self::Multi => stats.return_flow_skipped_multi += 1,
            Self::Mixed(count) => {
                stats.return_flow_skipped_mixed += 1;
                return count.map(GapKind::Mixed);
            }
            Self::GoTargetLimit(count) => {
                stats.return_flow_skipped_go_target_limit += 1;
                return Some(GapKind::TargetLimit(count));
            }
            Self::UnsupportedCall => {
                stats.return_flow_skipped_multi += 1;
                return Some(GapKind::UnsupportedCall);
            }
        }
        None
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
                return Self::Skipped(Skipped::Mixed(Some(targets.len())));
            }
            match targets.len() {
                2..=MAX_GO_INTERFACE_RETURN_TARGETS => return Self::Interface(targets),
                count if count > MAX_GO_INTERFACE_RETURN_TARGETS => {
                    return Self::Skipped(Skipped::GoTargetLimit(count))
                }
                _ => {}
            }
        }
        Self::Skipped(if mixed {
            Skipped::Mixed(None)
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

/// Working facts for one admitted call. Both assemblers file these after emitting the edges.
#[derive(Default)]
pub(super) struct Coverage<'a> {
    pub(super) results: BTreeSet<NodeIndex>,
    missing: Option<(&'a FunctionId, PartialReason)>,
}

impl<'a> Coverage<'a> {
    pub(super) fn miss(&mut self, target: &'a FunctionId, reason: PartialReason) {
        self.missing.get_or_insert((target, reason));
    }

    pub(super) fn record(
        self,
        ledger: &mut GoReturnSites,
        site: &CallSite,
        targets: impl IntoIterator<Item = &'a ResolvedCallee<'a>>,
        graph: &CallGraph,
        stats: &mut ReturnFlowStats,
    ) {
        let targets: Vec<_> = targets.into_iter().map(|entry| entry.target).collect();
        let call = GoCall::from(site);
        if let Some((target, reason)) = self.missing {
            stats.return_flow_go_partial += 1;
            ledger.record_gap(
                site,
                GapKind::Partial(method_name(graph, target), reason),
                targets.iter().copied(),
            );
        }
        if !self.results.is_empty() {
            for result in self.results {
                ledger.results.insert(result.index(), call.clone());
            }
            ledger
                .bindings
                .insert(call, targets.into_iter().cloned().collect());
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoReturnSites {
    results: BTreeMap<usize, GoCall>,
    bindings: BTreeMap<GoCall, Vec<FunctionId>>,
    gaps: Vec<GoReturnGap>,
    /// Reverse index from the build's candidate set, including for calls with no return edges.
    by_callee: BTreeMap<Owner, Vec<usize>>,
}

impl GoReturnSites {
    pub(crate) fn is_result(&self, node: NodeIndex) -> bool {
        self.results.contains_key(&node.index())
    }

    pub(super) fn result_call(&self, node: NodeIndex) -> Option<&GoCall> {
        self.results.get(&node.index())
    }

    pub(super) fn result_binding(&self, node: NodeIndex) -> Option<(&GoCall, &[FunctionId])> {
        let call = self.result_call(node)?;
        Some((call, &self.bindings.get(call)?[..]))
    }

    pub(super) fn record_gap<'a>(
        &mut self,
        site: &CallSite,
        kind: GapKind,
        targets: impl IntoIterator<Item = &'a FunctionId>,
    ) {
        let index = self.gaps.len();
        self.gaps.push(GoReturnGap::new(site.into(), kind));
        for target in targets {
            let indices = self
                .by_callee
                .entry((target.file.clone(), target.name.clone(), target.start_line))
                .or_default();
            if indices.last() != Some(&index) {
                indices.push(index);
            }
        }
    }

    pub(super) fn record_site_gap(
        &mut self,
        site: Option<&CallSite>,
        kind: GapKind,
        candidates: &[ResolvedCallee<'_>],
    ) {
        if let Some(site) = site {
            self.record_gap(site, kind, candidates.iter().map(|entry| entry.target));
        }
    }

    pub(super) fn observe_gaps(
        &self,
        cpg: &CodePropertyGraph,
        view: Option<&dyn SameLineOrderView>,
        node: NodeIndex,
        observed: &mut BTreeSet<Owner>,
        gaps: &mut BTreeSet<GoReturnGap>,
    ) {
        if self.by_callee.is_empty() || !cpg.node(node).file().ends_with(".go") {
            return;
        }
        let Some(owner) = cpg.node_file_fn(node) else {
            return;
        };
        let Some(indices) = self.by_callee.get(&owner) else {
            return;
        };
        if !observed.contains(&owner) && visits_operand(cpg.node(node), view, &owner) {
            observed.insert(owner);
            gaps.extend(indices.iter().map(|&index| self.gaps[index].clone()));
        }
    }
}

fn visits_operand(node: &CpgNode, view: Option<&dyn SameLineOrderView>, owner: &Owner) -> bool {
    let (start, end) = match node {
        CpgNode::ReturnValue { .. } => return true,
        CpgNode::Variable {
            access: VarAccess::Use,
            start_byte,
            end_byte,
            ..
        } => (*start_byte, *end_byte),
        _ => return false,
    };
    let Some(parsed) = view.and_then(|view| view.ledger_file(&owner.0)) else {
        return false;
    };
    if parsed.language != Language::Go || start >= end || !parsed.is_semantic_value_use(start, end)
    {
        return false;
    }
    let mut syntax = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end);
    let mut is_return = false;
    while let Some(node) = syntax {
        match node.kind() {
            "return_statement" => is_return = true,
            "func_literal" => return false,
            "method_declaration" | "function_declaration" => {
                return is_return
                    && super::build::callee_returns::function_key(parsed, &node)
                        .is_some_and(|(line, name)| line == owner.2 && name == owner.1);
            }
            _ => {}
        }
        syntax = node.parent();
    }
    false
}
