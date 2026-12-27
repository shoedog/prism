//! Tier-2 `taint_reaches` query.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use crate::cpg::react_state::{StateHops, MAX_STATES};
use crate::cpg::{BoundaryEdge, OrderingWarning, Relation, ReturnFlowMode, Trace};
use crate::data_flow::VarLocation;
use crate::navigation::types::{
    Evidence, EvidenceItem, GraphEdge, GraphNode, GraphPayload, Location, QueryError, Reason,
    Source, SymbolRef, Warning, WarningKind,
};
use crate::navigation::NavigationSession;
use crate::reasoning::boundary_warnings::boundary_warnings;
use crate::reasoning::order::AstOrderView;
use crate::reasoning::sanitizer_walk::{sanitized_hits_on_chain, SanitizerHit, SanitizerHops};
use crate::reasoning::scope_honesty;
use crate::reasoning::seeds::{resolve, ResolvedSeed, SeedRole, SeedSpec};
use crate::reasoning::shape::{
    node_to_graph_node, reachability_and_boundary, window_relations, witness_chain_for,
    witness_graph_for_chain,
};
use crate::reasoning::types::{
    Reachability, ReasoningReason, ReasoningSummary, ReasoningWarning, SanitizerSite, SinkResult,
    SinkSourceResult, SourceWarningKey,
};
use crate::sanitizers::matching::cleansed_categories_for_source;

#[derive(Clone)]
struct ConcreteSeed {
    node: NodeIndex,
    loc: VarLocation,
    symbol: SymbolRef,
}

pub fn taint_reaches(
    session: &NavigationSession,
    sources: &[SeedSpec],
    sinks: Option<&[SeedSpec]>,
) -> Result<Evidence, QueryError> {
    let source_set = resolve(session, sources, SeedRole::Source)?;
    let source_roots = concrete_seeds(&source_set.seeds);
    if source_roots.is_empty() {
        return Err(QueryError::SymbolNotFound {
            seed: "sources".into(),
        });
    }

    let order = AstOrderView::new(&session.index.cpg, &session.repo.files);
    let mut trace = session.index.cpg.taint_trace_nodes_with_mode(
        &source_roots
            .iter()
            .map(|seed| seed.node)
            .collect::<Vec<_>>(),
        Some(&order),
        ReturnFlowMode::On,
    );
    // A value that a closure reads is found at that read; the walk does not go on from there.
    let captures = session
        .index
        .cpg
        .add_closure_reads(&mut trace, Some(&order), &|_, _, _| false);
    let mut states = StateHops::new(&session.index.cpg, Some(&order));

    match sinks {
        Some(sinks) => {
            let sink_set = resolve(session, sinks, SeedRole::Sink)?;
            let sink_nodes = concrete_seeds(&sink_set.seeds);
            witness_mode(
                session,
                &source_set.warnings,
                &source_roots,
                &sink_nodes,
                &mut trace,
                &captures,
                &mut states,
            )
        }
        None => {
            states.add_state_reach(&mut trace, None, &|_, _, _| false, false);
            Ok(frontier_mode(
                session,
                &source_set.warnings,
                &source_roots,
                &trace,
                &states,
            ))
        }
    }
}

fn frontier_mode(
    session: &NavigationSession,
    seed_warnings: &[Warning],
    sources: &[ConcreteSeed],
    trace: &Trace,
    states: &StateHops<'_>,
) -> Evidence {
    let mut warnings = seed_warnings.to_vec();
    warnings.extend(trace_warnings(trace));
    warnings.extend(boundary_warnings(&session.index.cpg, trace));
    warnings.extend(scope_honesty::warnings_for_trace(
        &session.repo.files,
        &session.index.cpg,
        trace,
    ));

    let mut marked_lines = BTreeSet::new();
    let mut notes = BTreeSet::new();
    let mut items = Vec::new();
    let mut any_through_state = false;
    for node in trace.frontier() {
        let Some(FrontierSource {
            source,
            depth,
            go_return,
            through_state,
        }) = visible_frontier_source(&session.index.cpg, trace, sources, node)
        else {
            continue;
        };
        any_through_state |= through_state;
        let graph_node = node_to_graph_node(&session.index.cpg, node);
        if let Some(hop) = go_return {
            notes.insert(&trace.go_return_hops[&hop]);
            marked_lines.insert((
                graph_node.location.file.clone(),
                graph_node.location.start_line,
            ));
        }
        items.push((
            through_state,
            EvidenceItem {
                symbol: graph_node.symbol,
                location: graph_node.location,
                score: 1.0 / (1.0 + depth as f32),
                source: Source::PrismCpg,
                fallback: false,
                why: vec![Reason::Reasoning(ReasoningReason::TaintedBy {
                    source: source.symbol.clone(),
                    sanitizers_present_in_source_fn: sanitizers_for_source(session, &source.loc),
                    path_proven: false,
                    through_state,
                })],
                snippet: None,
                resolution_confidence: None,
            },
        ));
    }
    items.sort_by(|(a_state, a), (b_state, b)| {
        a_state
            .cmp(b_state)
            .then_with(|| {
                b.score
                    .partial_cmp(&a.score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.location.file.cmp(&b.location.file))
            .then_with(|| a.location.start_line.cmp(&b.location.start_line))
    });

    let frontier_count = items.len();
    warnings.extend(
        notes
            .into_iter()
            .map(|note| go_return_warning(note.clone())),
    );
    warnings.extend(go_return_lines(&marked_lines));
    warnings.extend(state_warnings(any_through_state, states));
    Evidence {
        query: "taint_reaches".into(),
        items: items.into_iter().map(|(_, item)| item).collect(),
        truncated: false,
        warnings: dedup_warnings(warnings),
        graph: None,
        reasoning: Some(ReasoningSummary {
            reachability: None,
            per_sink: Vec::new(),
            source_count: sources.len(),
            frontier_count,
            sinks_omitted: 0,
        }),
    }
}

fn witness_mode(
    session: &NavigationSession,
    seed_warnings: &[Warning],
    sources: &[ConcreteSeed],
    sinks: &[ConcreteSeed],
    trace: &mut Trace,
    captures: &BTreeSet<(NodeIndex, NodeIndex)>,
    states: &mut StateHops<'_>,
) -> Result<Evidence, QueryError> {
    let order = states.view();
    let ordinary_added_boundaries = trace.added.boundary.clone();
    states.add_state_reach(trace, None, &|_, _, _| false, false);
    let mut warnings = seed_warnings.to_vec();
    warnings.extend(trace_warnings(trace));
    warnings.extend(boundary_warnings(&session.index.cpg, trace));
    warnings.extend(scope_honesty::warnings_for_trace(
        &session.repo.files,
        &session.index.cpg,
        trace,
    ));

    let mut union = GraphPayload {
        nodes: Vec::new(),
        edges: Vec::new(),
    };
    let mut node_map = BTreeMap::new();
    let mut per_sink = Vec::new();
    let mut marked_lines = BTreeSet::new();
    let sanitizers = SanitizerHops::new(&session.repo.files, &session.index.cpg);
    let mut warn_through_state = false;

    for sink in sinks {
        let mut source_results = Vec::new();
        for source in sources {
            let mut ordering_warnings = Vec::new();
            let (raw_reachability, boundary) = reachability_and_boundary(
                &session.index.cpg,
                trace,
                source.node,
                sink.node,
                order,
                &mut ordering_warnings,
            );
            warnings.extend(ordering_warnings.iter().map(ordering_warning));
            warn_through_state |= is_state_boundary(trace, &ordinary_added_boundaries, boundary);

            // P10: derive the ordered chain first, run the sanitizer-window check and settle the
            // FINAL verdict BEFORE the witness-graph gate below — the graph (for Reached|Sanitized)
            // then carries the sanitizer step for whichever verdict actually won.
            let mut reachability = raw_reachability;
            let mut reason = boundary.map(|edge| edge.reason);
            let mut graph_node = None;
            let mut sanitized_by: Vec<SanitizerSite> = Vec::new();
            let mut descent_depth: usize = 0;
            let mut through_state = false;
            if raw_reachability == Reachability::Reached {
                if let Some(chain) = witness_chain_for(trace, source.node, sink.node) {
                    // P14 S4: recover each window's `Relation` the SAME way the witness-graph
                    // edge-kind labeling does (`shape::window_relations`) so a `CallDescent` window
                    // is never evaluated as an `x = sanitizer(y)` transition.
                    let relations = window_relations(trace, Some(source.node), &chain);
                    let hits = sanitized_hits_on_chain(
                        &session.repo.files,
                        &session.index.cpg,
                        &chain,
                        &relations,
                    );

                    // A proven sanitizer transition on THIS chain alone does not prove every
                    // source->sink route is cut — first-enqueue-wins dedup can hide an unsanitized
                    // sibling branch at a confluence node (a shared callee parameter under descent,
                    // or an intra-function fan-in target, T-F4) invisible on any one witness chain.
                    // Bypass-prove the downgrade: cut EVERY genuinely-proven sanitizer hop reachable
                    // from this root (`SanitizerHops` judges every candidate hop of the re-walk, not
                    // just this chain's window or the hops some published entry happens to hold)
                    // and re-walk, classified with the SAME three-valued helper the raw verdict uses
                    // (`reachability_for_node_from_ordered`), not raw frontier membership: a residual
                    // that only reaches a callee BOUNDARY (e.g. an unsanitized NameOnly-backed hop
                    // into the same sink, which the descent gate refuses to cross) is not proof every
                    // route is cut either — `BoundaryExited` outranks `Sanitized`, so misreporting it
                    // would hide a route that may still reach the sink. Only a `NotReached` residual
                    // makes `Sanitized` sound.
                    let mut rewalk_trace: Option<Trace> = None;
                    let mut skip_graph = false;
                    if !hits.is_empty() {
                        let captured = captures.contains(&(source.node, sink.node));
                        let cut = |from, to, relation| sanitizers.cuts(from, to, relation);
                        let mut rewalk = session.index.cpg.taint_trace_nodes_excluding_where(
                            &[source.node],
                            order,
                            &cut,
                            ReturnFlowMode::On,
                        );
                        if captured {
                            session
                                .index
                                .cpg
                                .add_closure_reads(&mut rewalk, order, &cut);
                        }
                        // The way around takes states too. They are looked for on a copy with
                        // the closure step, and only the routes through a state are added.
                        let with_closures = (!captured).then(|| {
                            let mut copy = rewalk.clone();
                            session.index.cpg.add_closure_reads(&mut copy, order, &cut);
                            copy
                        });
                        let ordinary_added_boundaries = rewalk.added.boundary.clone();
                        let complete =
                            states.add_state_reach(&mut rewalk, with_closures.as_ref(), &cut, true);
                        let mut bypass_ordering_warnings = Vec::new();
                        let (bypass_reachability, bypass_boundary) = reachability_and_boundary(
                            &session.index.cpg,
                            &rewalk,
                            source.node,
                            sink.node,
                            order,
                            &mut bypass_ordering_warnings,
                        );
                        warnings.extend(bypass_ordering_warnings.iter().map(ordering_warning));
                        match bypass_reachability {
                            // Bypass exists: verdict stays `Reached`, `sanitized_by` stays empty
                            // below; the graph re-renders along the bypass chain and `descent_depth`
                            // (W2) is recomputed from THAT chain below.
                            Reachability::Reached => rewalk_trace = Some(rewalk),
                            // W1: no witness chain reaches the sink for a boundary residual — take
                            // the same output shape as a raw (non-`Reached`) `BoundaryExited` verdict:
                            // no graph, no `sanitized_by`, `descent_depth` 0.
                            Reachability::BoundaryExited => {
                                reachability = Reachability::BoundaryExited;
                                reason = bypass_boundary.map(|edge| edge.reason);
                                warn_through_state |= is_state_boundary(
                                    &rewalk,
                                    &ordinary_added_boundaries,
                                    bypass_boundary,
                                );
                                descent_depth = 0;
                                skip_graph = true;
                            }
                            // A state the limit left out could hold the way around: the raw
                            // verdict stands.
                            Reachability::NotReached if !complete => {}
                            Reachability::NotReached if captured || has_state_update(&relations) => {
                                // A terminal capture, or one state hop, cannot account for
                                // paths that run beyond it to bypass this sanitizer.
                                reachability = Reachability::NotReached;
                                skip_graph = true;
                            }
                            Reachability::NotReached => {
                                reachability = Reachability::Sanitized;
                                sanitized_by = hits.iter().map(|hit| hit.site.clone()).collect();
                            }
                            Reachability::Sanitized => unreachable!(
                                "reachability_for_node_from_ordered never produces the Sanitized downgrade"
                            ),
                        }
                    }

                    if !skip_graph {
                        // Render the bypass chain (if found) in place of the sanitized one —
                        // showing a path through a sanitizer call while reporting empty
                        // `sanitized_by` misleads.
                        let (display_trace, display_chain): (&Trace, Vec<NodeIndex>) =
                            match &rewalk_trace {
                                Some(rewalk) => {
                                    let bypass_chain =
                                        witness_chain_for(rewalk, source.node, sink.node)
                                            .unwrap_or_else(|| chain.clone());
                                    (rewalk, bypass_chain)
                                }
                                None => (trace, chain.clone()),
                            };
                        let display_hits: &[SanitizerHit] =
                            if rewalk_trace.is_some() { &[] } else { &hits };

                        // P14 fix-wave 2 (W2): `descent_depth` must describe the DISPLAYED chain —
                        // when the witness swaps to the bypass chain, a depth carried over from the
                        // original (sanitized) chain can contradict the rendered graph.
                        let shown =
                            window_relations(display_trace, Some(source.node), &display_chain);
                        descent_depth = shown
                            .iter()
                            .filter(|relation| matches!(relation, Some(Relation::CallDescent)))
                            .count();
                        through_state = has_state_update(&shown);
                        warn_through_state |= through_state;

                        let (mut witness, idx_of) = witness_graph_for_chain(
                            &session.index.cpg,
                            display_trace,
                            source.node,
                            &display_chain,
                        );
                        if !display_hits.is_empty() {
                            attach_sanitizer_steps(&mut witness, &idx_of, display_hits);
                        }
                        let hops = display_trace.witness_hops(source.node, sink.node);
                        let mut through_return = false;
                        for &(from, to, relation) in hops.iter().rev() {
                            if relation == Relation::ReturnFlow {
                                if let Some(note) = display_trace.go_return_hops.get(&(from, to)) {
                                    through_return = true;
                                    warnings.push(go_return_warning(note.clone()));
                                }
                            }
                            if through_return && idx_of.contains_key(&to) {
                                let node = session.index.cpg.node(to);
                                marked_lines.insert((node.file().to_owned(), node.line()));
                            }
                        }
                        let sink_key =
                            graph_node_key(&node_to_graph_node(&session.index.cpg, sink.node));
                        graph_node = merge_witness(&mut union, &mut node_map, witness, &sink_key);
                    }
                }
            }
            let sanitizers = sanitizers_for_source(session, &source.loc);
            if !sanitizers.is_empty() {
                let source_key = SourceWarningKey::from_var_location(&source.loc);
                // Path-proven cases name the site (the discriminant stays `Cleansed` — pinned by
                // eval fixtures); function-body-presence-only cases keep the original message.
                let message = match sanitized_by.first() {
                    Some(site) => format!(
                        "{} sanitizes this path via {} at {}:{}",
                        source_key.function, site.callee_text, site.file, site.line
                    ),
                    None => format!(
                        "{} contains sanitizer categories: {}",
                        source_key.function,
                        sanitizers.join(", ")
                    ),
                };
                warnings.push(Warning {
                    kind: WarningKind::Reasoning(ReasoningWarning::Cleansed {
                        source_function: source_key.function.clone(),
                    }),
                    message,
                    location: Some(source_key.location()),
                });
            }
            source_results.push(SinkSourceResult {
                source: source.symbol.clone(),
                reachability,
                reason,
                graph_node,
                sanitizers_present_in_source_fn: sanitizers,
                sanitized_by,
                descent_depth,
                through_state,
            });
        }
        let reachability =
            Reachability::aggregate(source_results.iter().map(|source| source.reachability))
                .unwrap_or(Reachability::NotReached);
        per_sink.push(SinkResult {
            sink: sink.symbol.clone(),
            reachability,
            sources: source_results,
            sources_omitted: 0,
        });
    }

    warnings.extend(go_return_lines(&marked_lines));
    warnings.extend(state_warnings(warn_through_state, states));
    let reachability = ReasoningSummary::aggregate(&per_sink, 0);
    Ok(Evidence {
        query: "taint_reaches".into(),
        items: Vec::new(),
        truncated: false,
        warnings: dedup_warnings(warnings),
        graph: (!union.nodes.is_empty()).then_some(union),
        reasoning: Some(ReasoningSummary {
            reachability,
            per_sink,
            source_count: sources.len(),
            frontier_count: trace
                .frontier()
                .into_iter()
                .filter(|&node| {
                    visible_frontier_source(&session.index.cpg, trace, sources, node).is_some()
                })
                .count(),
            sinks_omitted: 0,
        }),
    })
}

/// A refusal published by the state step can decide a verdict without a shown route.
fn is_state_boundary(
    trace: &Trace,
    ordinary_added_boundaries: &BTreeSet<BoundaryEdge>,
    boundary: Option<&BoundaryEdge>,
) -> bool {
    boundary.is_some_and(|edge| {
        trace.added.boundary.contains(edge) && !ordinary_added_boundaries.contains(edge)
    })
}

fn concrete_seeds(seeds: &[ResolvedSeed]) -> Vec<ConcreteSeed> {
    let mut out = Vec::new();
    for seed in seeds {
        for (&node, loc) in seed.nodes.iter().zip(seed.locations.iter()) {
            let symbol = symbol_for_var_location(loc);
            out.push(ConcreteSeed {
                node,
                loc: loc.clone(),
                symbol,
            });
        }
    }
    out
}

fn go_return_warning(message: String) -> Warning {
    Warning {
        kind: WarningKind::Reasoning(ReasoningWarning::GoInterfaceReturn),
        message,
        location: None,
    }
}

fn go_return_lines(lines: &BTreeSet<(String, usize)>) -> Option<Warning> {
    if lines.is_empty() {
        return None;
    }
    let shown: Vec<_> = lines
        .iter()
        .take(5)
        .map(|(file, line)| format!("{file}:{line}"))
        .collect();
    let mut locations = shown.join(", ");
    if lines.len() > shown.len() {
        locations.push_str(&format!(" and {} more", lines.len() - shown.len()));
    }
    Some(Warning {
        kind: WarningKind::Reasoning(ReasoningWarning::GoInterfaceReturn),
        message: format!("Go interface return on the recorded paths to {locations}"),
        location: None,
    })
}

/// The root whose way to a frontier node is shown.
struct FrontierSource<'a> {
    source: &'a ConcreteSeed,
    depth: usize,
    go_return: Option<(NodeIndex, NodeIndex)>,
    through_state: bool,
}

fn visible_frontier_source<'a>(
    cpg: &crate::cpg::CodePropertyGraph,
    trace: &Trace,
    sources: &'a [ConcreteSeed],
    node: NodeIndex,
) -> Option<FrontierSource<'a>> {
    if cpg.is_later_argument_read(node) {
        return None;
    }
    sources
        .iter()
        .filter(|source| {
            trace
                .frontier_by_root
                .get(&source.node)
                .is_some_and(|frontier| frontier.contains(&node))
        })
        .filter_map(|source| {
            let hops = trace.witness_hops(source.node, node);
            if source.node != node && !hops.last().is_some_and(|hop| hop.0 == source.node) {
                return None;
            }
            Some(FrontierSource {
                source,
                depth: hops.len(),
                go_return: trace.added.go_return(source.node, node),
                through_state: hops.iter().any(|hop| hop.2 == Relation::StateUpdate),
            })
        })
        .min_by_key(|found| {
            let source = found.source.node;
            let added = trace.added.contains(source, node);
            let constructor = trace.added.constructor(source, node);
            // An ordinary way always wins, also across roots.
            (
                found.through_state,
                constructor,
                found.go_return.is_some(),
                added,
                found.depth,
            )
        })
}

fn has_state_update(relations: &[Option<Relation>]) -> bool {
    relations.contains(&Some(Relation::StateUpdate))
}

/// One warning for state reach and one for the states the limit left out.
fn state_warnings(through_state: bool, states: &StateHops<'_>) -> Vec<Warning> {
    let mut warnings = Vec::new();
    if through_state {
        warnings.push(Warning {
            kind: WarningKind::Reasoning(ReasoningWarning::ReactStateUpdate),
            message: "Through React state: the value can be in the state in a later render of \
                      the same mounted component. It is not proven that the setter runs, that \
                      React commits the update, that no later update replaces it, that the \
                      reader runs or that the caller has the same instance; a handler keeps the \
                      values of the render that made it. Reads of other fields of the same \
                      state are included."
                .into(),
            location: None,
        });
    }
    let left_out = states.left_out();
    if left_out > 0 {
        warnings.push(Warning {
            kind: WarningKind::Reasoning(ReasoningWarning::ReactStatesLeftOut { states: left_out }),
            message: format!(
                "{left_out} React state(s) not followed: at most {MAX_STATES} states per query, \
                 so ways through them are missing"
            ),
            location: None,
        });
    }
    warnings
}

/// P10: append a `"SanitizedBy"` witness step for each proven sanitizer hit — a new `GraphNode` for
/// the sanitizer call site, wired from the chain node whose value flows into it. Attached to the
/// per-source witness graph BEFORE `merge_witness` folds it into the union (so the union's node/edge
/// dedup handles the synthetic node identically to any other witness node).
fn attach_sanitizer_steps(
    witness: &mut GraphPayload,
    idx_of: &BTreeMap<NodeIndex, usize>,
    hits: &[SanitizerHit],
) {
    for hit in hits {
        let Some(&from_idx) = idx_of.get(&hit.use_node) else {
            continue;
        };
        let new_idx = witness.nodes.len();
        witness.nodes.push(sanitizer_graph_node(hit));
        witness.edges.push(GraphEdge {
            from: from_idx,
            to: new_idx,
            kind: "SanitizedBy".to_string(),
        });
    }
}

fn sanitizer_graph_node(hit: &SanitizerHit) -> GraphNode {
    GraphNode {
        symbol: Some(SymbolRef::Statement {
            file: hit.site.file.clone(),
            line: hit.site.line,
            kind: "SanitizerCall".into(),
            start_byte: hit.call_start_byte,
            end_byte: hit.call_end_byte,
            ordinal: 0,
        }),
        location: Location {
            file: hit.site.file.clone(),
            start_line: hit.site.line,
            end_line: hit.site.line,
            start_byte: hit.call_start_byte,
            end_byte: hit.call_end_byte,
        },
    }
}

fn merge_witness(
    union: &mut GraphPayload,
    node_map: &mut BTreeMap<String, usize>,
    witness: GraphPayload,
    sink_key: &str,
) -> Option<usize> {
    let mut remap = Vec::new();
    let mut sink_node = None;
    for node in witness.nodes {
        let key = graph_node_key(&node);
        let is_sink = key == sink_key;
        let idx = *node_map.entry(key).or_insert_with(|| {
            union.nodes.push(node);
            union.nodes.len() - 1
        });
        if is_sink {
            sink_node = Some(idx);
        }
        remap.push(idx);
    }
    for edge in witness.edges {
        let Some(&from) = remap.get(edge.from) else {
            continue;
        };
        let Some(&to) = remap.get(edge.to) else {
            continue;
        };
        if from == to {
            continue;
        }
        let merged = GraphEdge {
            from,
            to,
            kind: edge.kind,
        };
        if !union.edges.contains(&merged) {
            union.edges.push(merged);
        }
    }
    debug_assert!(
        sink_node.is_some(),
        "witness graph omitted its requested sink endpoint"
    );
    sink_node
}

fn graph_node_key(node: &GraphNode) -> String {
    format!(
        "{:?}:{}:{}:{}:{}",
        node.symbol,
        node.location.file,
        node.location.start_line,
        node.location.start_byte,
        node.location.end_byte
    )
}

fn trace_warnings(trace: &Trace) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for message in &trace.warnings {
        warnings.push(Warning {
            kind: WarningKind::SkippedPath,
            message: message.clone(),
            location: None,
        });
    }
    let added = &trace.added.ordering_warnings;
    for warning in trace.ordering_warnings.iter().chain(added) {
        warnings.push(ordering_warning(warning));
    }
    warnings
}

fn ordering_warning(warning: &OrderingWarning) -> Warning {
    Warning {
        kind: WarningKind::Reasoning(ReasoningWarning::OrderingUnavailable {
            file: warning.file.clone(),
            line: warning.line,
            path: warning.path.clone(),
            reason: warning.reason,
        }),
        message: format!(
            "{}:{}:{} has ambiguous same-line ordering; witness edge was admitted conservatively",
            warning.file, warning.line, warning.path
        ),
        location: Some(Location {
            file: warning.file.clone(),
            start_line: warning.line,
            end_line: warning.line,
            start_byte: 0,
            end_byte: 0,
        }),
    }
}

fn sanitizers_for_source(session: &NavigationSession, source: &VarLocation) -> Vec<String> {
    cleansed_categories_for_source(&session.repo.files, source)
}

fn symbol_for_var_location(loc: &VarLocation) -> SymbolRef {
    SymbolRef::Variable {
        file: loc.file.clone(),
        function: loc.function.clone(),
        line: loc.line,
        path: loc.path.to_string(),
        access: match loc.kind {
            crate::data_flow::VarAccessKind::Def => "def",
            crate::data_flow::VarAccessKind::Use => "use",
        }
        .into(),
        start_byte: loc.start_byte,
        end_byte: loc.end_byte,
        ordinal: 0,
    }
}

pub(super) fn location_for_var(loc: &VarLocation) -> Location {
    Location {
        file: loc.file.clone(),
        start_line: loc.line,
        end_line: loc.line,
        start_byte: loc.start_byte,
        end_byte: loc.end_byte,
    }
}

fn dedup_warnings(warnings: Vec<Warning>) -> Vec<Warning> {
    let mut by_key = BTreeMap::new();
    for warning in warnings {
        let kind = match &warning.kind {
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { sink, .. }) => {
                format!("Reasoning(InterproceduralBoundary {{ sink: {sink:?} }})")
            }
            kind => format!("{kind:?}"),
        };
        by_key
            .entry(format!(
                "{kind}:{}:{}:{}:{}",
                warning.message,
                warning
                    .location
                    .as_ref()
                    .map(|location| location.file.clone())
                    .unwrap_or_default(),
                warning
                    .location
                    .as_ref()
                    .map(|location| location.start_byte)
                    .unwrap_or_default(),
                warning
                    .location
                    .as_ref()
                    .map(|location| location.end_byte)
                    .unwrap_or_default()
            ))
            .or_insert(warning);
    }
    by_key.into_values().collect()
}
