//! The Go route of `q.F()` calls (go-calls slice 1, PR 1c; issue #1088): the edges of a site
//! come from the import-identity class (`import_identity.rs`), never from the file stem or
//! the directory name of a candidate.
//!
//! | reading | edges |
//! |---|---|
//! | `Exact` | the one declaration, Exact |
//! | `Pool` | every declaration, NameOnly, of kind `build_alternative`: each build compiles one |
//! | `NameOnly` | every candidate, NameOnly (several of one proved directory: `build_alternative`) |
//! | a function outside a review's graph | none: `ImportOutsideGraph` |
//! | any other drop | none: `ImportExternal` or `UnknownName` (the latter whenever the repository has no function named F) |
//! | an unproved premise | the candidates, those of other builds too, and whatever the ladder binds, all NameOnly |
//! | a qualifier a dot import may declare | whatever the ladder binds, NameOnly; without its import filter when every premise is proved |
//! | shadowed, no import | the ladder's, without an edge of its import filter |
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
        let Some(reading) = self
            .go_resolution_binding(site, memo)
            .and_then(|binding| self.go_import_reading(site, binding))
        else {
            return ladder();
        };
        // These rest on a declaration that was read and claim nothing else. A qualifier with
        // neither a declaration nor a binding import is not known to be a receiver.
        match reading.class.outcome {
            GoImportOutcome::NotImport("no_binder") => {
                let proved = self.go_unproved_premise(&reading).is_none();
                return doubted(
                    if proved {
                        unfiltered(ladder())
                    } else {
                        ladder()
                    },
                    &[],
                );
            }
            GoImportOutcome::NotImport(_) | GoImportOutcome::Shadowed(_) => {
                return unfiltered(ladder());
            }
            _ => {}
        }
        if self.go_unproved_premise(&reading).is_some() {
            let ids = [&reading.class.targets[..], &reading.excluded].concat();
            return doubted(ladder(), &self.go_route_targets(site, &ids));
        }
        let targets = self.go_route_targets(site, &reading.class.targets);
        let confidence = match reading.class.outcome {
            GoImportOutcome::Exact => ResolutionConfidence::Exact,
            GoImportOutcome::Drop(GoImportDrop::OutsideGraph) => {
                return ResolutionOutcome::dropped(DropReason::ImportOutsideGraph);
            }
            GoImportOutcome::Drop(drop) => {
                let external = matches!(
                    drop,
                    GoImportDrop::External | GoImportDrop::NoBinder | GoImportDrop::PseudoC
                );
                let named = self
                    .functions_for(&site.caller, &site.callee_name)
                    .is_some();
                return ResolutionOutcome::dropped(if external && named {
                    DropReason::ImportExternal
                } else {
                    DropReason::UnknownName
                });
            }
            _ => ResolutionConfidence::NameOnly,
        };
        let kind = if reading.class.is_build_alternatives() {
            ResolutionKind::BuildAlternative
        } else {
            ResolutionKind::ImportQualified
        };
        let edge = |target| ResolvedCallee {
            target,
            confidence,
            kind,
        };
        ResolutionOutcome::hit(targets.into_iter().map(edge).collect())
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

/// The ladder's outcome for a qualifier that is no import: an edge its import filter drew, by
/// the spelling of a path, binds nothing.
fn unfiltered(ladder: ResolutionOutcome<'_>) -> ResolutionOutcome<'_> {
    let filtered = |r: &ResolvedCallee| r.kind == ResolutionKind::ImportQualified;
    if ladder.resolved.iter().any(filtered) {
        ResolutionOutcome::dropped(DropReason::UnknownName)
    } else {
        ladder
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
