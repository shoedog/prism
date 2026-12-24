//! Shared admission and the incomplete-site evidence a walk cannot get from return edges.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::{CodePropertyGraph, ReturnFlowStats};
use crate::ast::{AssignmentCallInfo, ParsedFile};
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolvedCallee};

pub(super) const MAX_GO_INTERFACE_RETURN_TARGETS: usize = 5;

pub(super) fn source_call<'a>(
    parsed: &'a ParsedFile,
    site: &CallSite,
) -> Option<tree_sitter::Node<'a>> {
    let call = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    (call.byte_range() == (site.start_byte..site.end_byte)
        && parsed.language.is_call_node(call.kind())
        && !call.has_error()
        && site.origin == CallSiteOrigin::Source)
        .then_some(call)
}

pub(super) fn whole_rhs(site: &CallSite, assignment: &AssignmentCallInfo) -> bool {
    (assignment.rhs_start_byte, assignment.rhs_end_byte) == (site.start_byte, site.end_byte)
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
        if candidates.len() > 1
            && parsed.language == Language::Go
            && candidates
                .iter()
                .any(|entry| entry.kind == ResolutionKind::InterfaceDispatch)
            && interface_site
                .and_then(|site| source_call(parsed, site))
                .is_some()
        {
            let mut seen = BTreeSet::new();
            let targets: Vec<_> = candidates
                .iter()
                .filter(|entry| seen.insert(entry.target))
                .collect();
            let dispatch_only = candidates
                .iter()
                .all(|entry| entry.kind == ResolutionKind::InterfaceDispatch);
            if mixed || !dispatch_only {
                return Self::Skipped(Skipped::Mixed(Some(targets.len())));
            }
            if has_exact {
                match targets.len() {
                    2..=MAX_GO_INTERFACE_RETURN_TARGETS => return Self::Interface(targets),
                    count if count > MAX_GO_INTERFACE_RETURN_TARGETS => {
                        return Self::Skipped(Skipped::GoTargetLimit(count))
                    }
                    _ => {}
                }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum GapKind {
    TargetLimit(usize),
    Mixed(usize),
    Partial(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Gap {
    assignment: (usize, usize),
    line: usize,
    kind: GapKind,
}

impl Gap {
    fn note(&self, file: &str) -> String {
        let site = format!("{file}:{}", self.line);
        match self.kind {
            GapKind::TargetLimit(count) => format!("Go interface return at {site} omitted ({count} possible targets, limit {MAX_GO_INTERFACE_RETURN_TARGETS})"),
            GapKind::Mixed(count) => format!("Go interface return at {site} omitted ({count} possible targets, mixed grades or dispatch kinds)"),
            GapKind::Partial(count) => format!("Go interface return at {site} has partial coverage ({count} possible targets)"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoReturnSites {
    /// Result Defs belonging to this feature. A graph-only or node-keyed walk needs to
    /// distinguish these from legacy edges even when it cannot certify the assignment.
    results: BTreeSet<usize>,
    /// An omitted return has no edge to inspect. Retain only affected assignments; the
    /// walk re-resolves them when it needs to prove membership of a visited callee.
    gaps: BTreeMap<Owner, BTreeMap<(usize, usize), Gap>>,
}

impl GoReturnSites {
    pub(super) fn record_result(&mut self, node: NodeIndex) {
        self.results.insert(node.index());
    }

    pub(super) fn is_result(&self, node: NodeIndex) -> bool {
        self.results.contains(&node.index())
    }

    pub(super) fn record(&mut self, site: &CallSite, assignment: (usize, usize), kind: GapKind) {
        let owner = (&site.caller.file, &site.caller.name, site.caller.start_line);
        self.gaps
            .entry((owner.0.clone(), owner.1.clone(), owner.2))
            .or_default()
            .insert(
                (site.start_byte, site.end_byte),
                Gap {
                    assignment,
                    line: site.line,
                    kind,
                },
            );
    }

    pub(super) fn has_gaps(&self) -> bool {
        !self.gaps.is_empty()
    }

    pub(super) fn at_node(
        &self,
        owner: &Owner,
        (start, end): (usize, usize),
    ) -> impl Iterator<Item = String> + '_ {
        let file = owner.0.clone();
        self.gaps
            .get(owner)
            .into_iter()
            .flat_map(|sites| sites.values())
            .filter(move |gap| start < end && gap.assignment.0 <= start && end <= gap.assignment.1)
            .map(move |gap| gap.note(&file))
    }

    pub(super) fn gaps_for_callee(
        &self,
        cpg: &CodePropertyGraph,
        owner: &Owner,
    ) -> BTreeSet<String> {
        cpg.call_graph
            .callers
            .get(&owner.1)
            .into_iter()
            .flatten()
            .filter_map(|site| {
                let caller = (&site.caller.file, &site.caller.name, site.caller.start_line);
                let gap = self
                    .gaps
                    .get(&(caller.0.clone(), caller.1.clone(), caller.2))?
                    .get(&(site.start_byte, site.end_byte))?;
                let outcome = cpg.call_graph.resolve_call_site_binding(site);
                outcome
                    .resolved
                    .iter()
                    .any(|entry| matches_owner(entry.target, owner))
                    .then(|| gap.note(caller.0))
            })
            .collect()
    }
}
