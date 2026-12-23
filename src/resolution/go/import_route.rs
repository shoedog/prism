//! The Go route of `q.F()` calls (go-calls slice 1, PR 1c; issue #1088): the edges of a site
//! come from the import-identity class (`import_identity.rs`), never from the file stem or
//! the directory name of a candidate.
//!
//! | reading | edges |
//! |---|---|
//! | `Exact` | the one declaration, Exact |
//! | `Pool` | every declaration: a member the ladder below already binds keeps its grade there, a new one is NameOnly |
//! | `NameOnly` | every candidate, NameOnly |
//! | a function outside a review's graph | none: `ImportOutsideGraph` |
//! | any other drop | none: `ImportExternal` or `UnknownName` (the latter whenever the repository has no function named F) |
//! | an unproved premise, or a qualifier a dot import may declare | the candidates and whatever the ladder binds, all NameOnly |
//! | shadowed | the ladder's, without an edge of its import filter |
//! | no import | the ladder's |
//!
//! "The ladder" is the shared one of `resolution.rs`, whose import rung (R3) matches a file
//! stem or a directory's base name; a site this route decides never consults it for a new
//! target. An edge is Exact, or removed, only on a definitive class.

use super::{GoImportDrop, GoImportOutcome};
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::go::satisfiers::GoSatisfierMemo;
use crate::resolution::{
    DropReason, ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee,
};

impl CallGraph {
    /// The outcome of a site after the pre-resolved routes: the identity route for a Go
    /// `q.F(..)`, the shared ladder for every other site.
    pub(crate) fn resolve_after_routes<'a>(
        &'a self,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> ResolutionOutcome<'a> {
        let ladder = || self.resolve_call_site_ladder(site, memo);
        let Some(reading) = self.go_import_reading(site) else {
            return ladder();
        };
        // These rest on a declaration that was read and claim nothing else. A qualifier with
        // neither a declaration nor a binding import is not known to be a receiver.
        match reading.class.outcome {
            GoImportOutcome::NotImport("no_binder") => return doubted(ladder(), &[]),
            GoImportOutcome::NotImport(_) => return ladder(),
            GoImportOutcome::Shadowed(_) => {
                let outcome = ladder();
                let filtered = |r: &ResolvedCallee| r.kind == ResolutionKind::ImportQualified;
                return if outcome.resolved.iter().any(filtered) {
                    ResolutionOutcome::dropped(DropReason::UnknownName)
                } else {
                    outcome
                };
            }
            _ => {}
        }
        let targets = self.go_route_targets(site, &reading.class.targets);
        if self.go_unproved_premise(&reading).is_some() {
            return doubted(ladder(), &targets);
        }
        let grade = |target, confidence| ResolvedCallee {
            target,
            confidence,
            kind: ResolutionKind::ImportQualified,
        };
        let (exact, name_only) = (ResolutionConfidence::Exact, ResolutionConfidence::NameOnly);
        let resolved = match reading.class.outcome {
            GoImportOutcome::Exact => targets.iter().map(|t| grade(*t, exact)).collect(),
            GoImportOutcome::Pool => {
                let known = ladder().resolved;
                let confidence = |target: &FunctionId| {
                    let mut known = known.iter().filter(|r| r.target == target);
                    known.next().map_or(name_only, |r| r.confidence)
                };
                targets.iter().map(|t| grade(*t, confidence(t))).collect()
            }
            GoImportOutcome::Drop(GoImportDrop::OutsideGraph) => {
                return ResolutionOutcome::dropped(DropReason::ImportOutsideGraph);
            }
            GoImportOutcome::Drop(drop) => {
                let external = matches!(
                    drop,
                    GoImportDrop::External | GoImportDrop::NoBinder | GoImportDrop::PseudoC
                );
                let named = self.functions.contains_key(&site.callee_name);
                return ResolutionOutcome::dropped(if external && named {
                    DropReason::ImportExternal
                } else {
                    DropReason::UnknownName
                });
            }
            _ => targets.iter().map(|t| grade(*t, name_only)).collect(),
        };
        ResolutionOutcome::hit(resolved)
    }

    /// The graph's own ids of the class's targets.
    fn go_route_targets<'a>(&'a self, site: &CallSite, ids: &[FunctionId]) -> Vec<&'a FunctionId> {
        let named = self.functions.get(&site.callee_name);
        named
            .into_iter()
            .flatten()
            .filter(|id| ids.contains(id))
            .collect()
    }
}

/// An unproved premise: every edge of the ladder stays and the identity candidates join it,
/// all NameOnly. Without either, the ladder's drop stands.
fn doubted<'a>(
    mut ladder: ResolutionOutcome<'a>,
    targets: &[&'a FunctionId],
) -> ResolutionOutcome<'a> {
    let mut resolved = std::mem::take(&mut ladder.resolved);
    for edge in &mut resolved {
        edge.confidence = ResolutionConfidence::NameOnly;
    }
    for target in targets {
        if !resolved.iter().any(|r| r.target == *target) {
            resolved.push(ResolvedCallee {
                target,
                confidence: ResolutionConfidence::NameOnly,
                kind: ResolutionKind::ImportQualified,
            });
        }
    }
    if !resolved.is_empty() {
        ladder.drop = None;
    }
    ladder.resolved = resolved;
    ladder
}
