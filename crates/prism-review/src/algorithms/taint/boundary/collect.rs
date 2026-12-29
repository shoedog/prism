use super::records::*;
use super::recovery::RecoveryContext;
use crate::algorithms::taint::frontier::CallProvenance;
use crate::algorithms::taint::TaintTrace;
use prism::{
    api::{ReviewBoundaryHints, ReviewImportHint, ReviewInputs},
    call_graph::{CallSite, CallSiteOrigin},
    cpg::CpgContext,
    data_flow::VarLocation,
    languages::Language,
    resolution::{ResolutionConfidence, ResolutionKind},
};
use std::collections::BTreeMap;

/// Inputs, context and trace must belong to the same completed review run.
pub(crate) fn collect(
    inputs: &ReviewInputs,
    ctx: &CpgContext<'_>,
    trace: &TaintTrace,
) -> BoundaryCollection {
    // The current factory's sole error is the captured source-listing failure.
    let lookup = ReviewBoundaryHints::new(inputs)
        .map(|mut hints| move |site: &CallSite| hints.hint_for_call(site))
        .map_err(|error| error.to_string());
    collect_with(ctx, trace, lookup)
}
/// The hints and eligible loading trace belong to the same completed round as the graph.
pub(crate) fn collect_round(
    hints: &mut ReviewBoundaryHints<'_>,
    ctx: &CpgContext<'_>,
    trace: &TaintTrace,
) -> BoundaryCollection {
    collect_with(ctx, trace, Ok(|site: &CallSite| hints.hint_for_call(site)))
}

pub(crate) fn collect_expanded_round(
    hints: &mut ReviewBoundaryHints<'_>,
    ctx: &CpgContext<'_>,
    trace: &TaintTrace,
    prior: &[CallProvenance],
) -> BoundaryCollection {
    collect_with(
        ctx,
        trace,
        Ok(|call: &CallSite| {
            hints.hint_for_call(call).or_else(|| {
                // Import hints leave out loaded files. The previous round's hint
                // still locates this boundary when just its initializer has loaded.
                if !loaded_constructor(ctx, call) {
                    return None;
                }
                prior
                    .iter()
                    .find(|record| same_site(&record.site, call))
                    .map(|record| record.hint.clone())
            })
        }),
    )
}

/// Only graph resolution against the loaded map establishes callable presence.
pub(crate) fn site_has_loaded_callable(ctx: &CpgContext<'_>, site: &PhysicalSite) -> bool {
    ctx.cpg.call_graph.calls.values().flatten().any(|call| {
        same_site(site, call) && (loaded_callable(ctx, call) || loaded_constructor(ctx, call))
    })
}
fn same_site(site: &PhysicalSite, call: &CallSite) -> bool {
    call.caller == site.caller
        && call.start_byte == site.start_byte
        && call.end_byte == site.end_byte
}
fn collect_with<F: FnMut(&CallSite) -> Option<ReviewImportHint>>(
    ctx: &CpgContext<'_>,
    trace: &TaintTrace,
    lookup: Result<F, String>,
) -> BoundaryCollection {
    let mut lookup = match lookup {
        Ok(lookup) => lookup,
        Err(message) => {
            return BoundaryCollection {
                availability: Availability::ListingUnavailable(message),
                records: vec![],
            }
        }
    };
    let contexts: BTreeMap<_, _> = ctx
        .files
        .iter()
        .map(|(file, parsed)| (file.as_str(), RecoveryContext::new(parsed)))
        .collect();
    let prepared: Vec<_> = trace
        .roots
        .iter()
        .map(|root| {
            contexts
                .get(root.location.file.as_str())
                .map(|context| context.prepare(root))
        })
        .collect();
    // Most roots of a file reach the same places. Each place counts once, by its bytes too, with
    // whether a root reaches it before the final stage (Python class calls and Go element stores).
    let mut values: BTreeMap<&str, BTreeMap<(usize, usize, &VarLocation), bool>> = BTreeMap::new();
    for (root, prepared) in trace.roots.iter().zip(&prepared) {
        let reached = root
            .reached
            .iter()
            .enumerate()
            .filter_map(|(index, reached)| {
                prepared
                    .as_ref()
                    .map_or_else(
                        || {
                            (reached.location.start_byte < reached.location.end_byte)
                                .then_some(&*reached.location)
                        },
                        |prepared| prepared.value(index),
                    )
                    .map(|location| (location, reached.evidence.constructor()))
            });
        for (value, constructor) in std::iter::once((&root.location, false)).chain(reached) {
            *values
                .entry(value.file.as_str())
                .or_default()
                .entry((value.start_byte, value.end_byte, value))
                .or_default() |= !constructor;
        }
    }
    let mut groups: BTreeMap<PhysicalSite, Vec<&CallSite>> = BTreeMap::new();
    for call in ctx.cpg.call_graph.calls.values().flatten() {
        groups
            .entry(PhysicalSite {
                caller: call.caller.clone(),
                start_byte: call.start_byte,
                end_byte: call.end_byte,
            })
            .or_default()
            .push(call);
    }
    let mut records = Vec::new();
    for (site, group) in groups {
        let Some(context) = contexts.get(site.caller.file.as_str()) else {
            continue;
        };
        let Some(values) = values.get(site.caller.file.as_str()) else {
            continue;
        };
        let matches = |call: &CallSite, value: &VarLocation| {
            context.matches_argument(call, value)
                && !ctx.cpg.python_constructor_argument_bound(call, value)
        };
        let qualifies = |call: &CallSite| values.keys().any(|&(_, _, value)| matches(call, value));
        if !group.iter().any(|call| qualifies(call))
            || group.iter().any(|call| loaded_callable(ctx, call))
        {
            continue;
        }
        let ordinary = group.iter().copied().filter(|call| ordinary_source(call));
        let Some(first) = ordinary.clone().next() else {
            continue;
        };
        if !ordinary
            .clone()
            .all(|call| source_tuple(call) == source_tuple(first))
        {
            continue;
        }
        let Some(representative) = ordinary.into_iter().find(|call| qualifies(call)) else {
            continue;
        };
        // Each physical group is visited once, including a silent None lookup.
        let Some(hint) = lookup(representative) else {
            continue;
        };
        let language = ctx.files[&site.caller.file].language;
        let kind = match &hint {
            ReviewImportHint::InRepo { .. } | ReviewImportHint::Unresolvable { .. }
                if loaded_constructor(ctx, representative) =>
            {
                BoundaryKind::ConstructorArgumentUnbound
            }
            ReviewImportHint::InRepo { declaring, .. }
                if language == Language::Go && declaring.is_empty() =>
            {
                BoundaryKind::GoDeclarationUnknown
            }
            ReviewImportHint::InRepo { .. } => BoundaryKind::InRepo,
            ReviewImportHint::Unresolvable { .. } => BoundaryKind::Unresolved,
            _ => continue,
        };
        let constructor_only = !values
            .iter()
            .any(|(&(_, _, value), &ordinary)| ordinary && matches(representative, value));
        // A value that only a Go element store brings here asks for no file: it would spend the
        // limits that the flows without it need.
        if constructor_only && language == Language::Go {
            continue;
        }
        records.push(BoundaryRecord {
            site,
            line: representative.line,
            callee: representative.effective_source_callee_name().into(),
            language,
            hint,
            kind,
            constructor_only,
        });
    }
    BoundaryCollection {
        availability: Availability::Available,
        records,
    }
}
fn loaded_callable(ctx: &CpgContext<'_>, call: &CallSite) -> bool {
    ctx.cpg
        .call_graph
        .resolve_call_site_binding(call)
        .resolved
        .iter()
        .any(|resolved| ctx.files.contains_key(&resolved.target.file))
}
fn loaded_constructor(ctx: &CpgContext<'_>, call: &CallSite) -> bool {
    ctx.files
        .get(&call.caller.file)
        .is_some_and(|file| file.language == Language::Python)
        && ctx
            .cpg
            .call_graph
            .resolve_call_site(call)
            .iter()
            .any(|resolved| {
                resolved.kind == ResolutionKind::PythonConstructorCall
                    && resolved.confidence == ResolutionConfidence::Exact
                    && ctx.files.contains_key(&resolved.target.file)
            })
}
fn ordinary_source(site: &CallSite) -> bool {
    site.origin == CallSiteOrigin::Source && site.source_callee_name.is_none()
}
fn source_tuple(site: &CallSite) -> (usize, &str, Option<&str>) {
    (site.line, &site.callee_name, site.qualifier.as_deref())
}
#[cfg(test)]
#[path = "collect_tests.rs"]
mod tests;
