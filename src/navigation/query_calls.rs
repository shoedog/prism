use super::*;

fn direct_callers<'a>(
    s: &'a NavigationSession,
    target: &FunctionId,
) -> &'a [crate::navigation::IndexedIncomingCall] {
    s.index.direct_callers(target)
}

/// How `caller` reaches `target` at these bytes; for a registration, the field it names.
fn resolution_reason(
    s: &NavigationSession,
    kind: crate::resolution::ResolutionKind,
    caller: &FunctionId,
    target: &FunctionId,
    span: (usize, usize),
) -> Reason {
    let registration = kind == crate::resolution::ResolutionKind::CallbackRegistration;
    let graph = registration.then(|| s.index.call_graph());
    let field = graph.and_then(|graph| graph.go_registered_field(caller, target, span));
    Reason::Resolution {
        kind: kind.as_str().to_string(),
        field: field.map(str::to_string),
    }
}

/// The other endpoint and byte span of a call, in Evidence item order.
#[derive(Debug, Clone)]
pub struct CallSiteContext {
    pub peer: FunctionId,
    pub start_byte: usize,
    pub end_byte: usize,
}

struct SortableEvidenceItem {
    peer: FunctionId,
    item: EvidenceItem,
    call_site_line: usize,
    call_site_start_byte: usize,
    call_site_end_byte: usize,
    resolution_kind: &'static str,
    name: String,
    qualifier: Option<String>,
}

fn sort_evidence_items(items: &mut [SortableEvidenceItem]) {
    items.sort_by(|a, b| {
        b.item
            .score
            .partial_cmp(&a.item.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.item.location.file.cmp(&b.item.location.file))
            .then(a.item.location.start_line.cmp(&b.item.location.start_line))
            .then(a.call_site_line.cmp(&b.call_site_line))
            .then(a.call_site_start_byte.cmp(&b.call_site_start_byte))
            .then(a.call_site_end_byte.cmp(&b.call_site_end_byte))
            .then(a.resolution_kind.cmp(&b.resolution_kind))
            .then(a.name.cmp(&b.name))
            .then(a.qualifier.cmp(&b.qualifier))
    });
}

pub fn callers(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
) -> Result<Evidence, QueryError> {
    callers_with_confidence(s, symbol, file, location, depth, false)
}

pub fn callers_with_confidence(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
    exact_only: bool,
) -> Result<Evidence, QueryError> {
    callers_with_sites(s, symbol, file, location, depth, exact_only)
        .map(|(evidence, _, _)| evidence)
}

#[doc(hidden)]
pub fn callers_with_sites(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
    exact_only: bool,
) -> Result<(Evidence, Vec<CallSiteContext>, bool), QueryError> {
    let resolved = seed::resolve_fn(s, symbol, file, location)?;
    let target = fid_of(&resolved.symbol);
    let target_for_warning = target.clone();
    let query = format!("callers:{}@{}", target.name, target.file); // @file identity (R3-M4)
    let mut items = Vec::new();
    let mut filtered = false;
    let mut visited: std::collections::BTreeSet<FunctionId> = std::collections::BTreeSet::new();
    visited.insert(target.clone());
    let mut frontier = vec![target];
    for hop in 0..depth {
        // hop 0 = direct hit → score 1.0 (R3-M2); depth=2 → hops 0,1
        let mut next = Vec::new();
        for fid in &frontier {
            for edge in direct_callers(s, fid) {
                if exact_only && edge.confidence != ResolutionConfidence::Exact {
                    filtered = true;
                    continue;
                }
                let caller = &edge.caller;
                let (start_byte, end_byte) = function_bytes(s, caller);
                let (symbol, location) = crate::navigation::module_owner::caller_evidence(
                    caller,
                    edge,
                    (start_byte, end_byte),
                );
                // One item PER CALL SITE (m7 symmetry with callees); `visited` only gates BFS recursion.
                items.push(SortableEvidenceItem {
                    peer: fid.clone(),
                    item: EvidenceItem {
                        symbol: Some(symbol),
                        location,
                        score: confidence_score(edge.confidence) / (1.0 + hop as f32),
                        source: Source::PrismCpg,
                        fallback: false,
                        why: vec![Reason::CalledBy {
                            caller: if crate::anon_owner::is_module_owner_name(&caller.name) {
                                "module-level".into()
                            } else {
                                caller.name.clone()
                            },
                            call_site_line: edge.call_site_line,
                        }]
                        .into_iter()
                        .chain(std::iter::once(resolution_reason(
                            s,
                            edge.kind,
                            caller,
                            fid,
                            (edge.start_byte, edge.end_byte),
                        )))
                        .collect(),
                        snippet: None,
                        resolution_confidence: Some(edge.confidence),
                    },
                    call_site_line: edge.call_site_line,
                    call_site_start_byte: edge.start_byte,
                    call_site_end_byte: edge.end_byte,
                    resolution_kind: edge.kind.as_str(),
                    name: edge.callee_name.clone(),
                    qualifier: edge.qualifier.clone(),
                });
                if visited.insert((*caller).clone()) {
                    next.push((*caller).clone());
                }
            }
        }
        frontier = next;
    }
    sort_evidence_items(&mut items);
    let (items, sites) = items
        .into_iter()
        .map(|row| {
            (
                row.item,
                CallSiteContext {
                    peer: row.peer,
                    start_byte: row.call_site_start_byte,
                    end_byte: row.call_site_end_byte,
                },
            )
        })
        .unzip();
    let dropped_sites = s
        .index
        .collision_dropped_site_locations(&target_for_warning.name);
    let warnings = if !dropped_sites.is_empty() {
        vec![collision_warning(dropped_sites.len(), &dropped_sites)]
    } else {
        vec![]
    };
    Ok((
        Evidence {
            query,
            items,
            truncated: false,
            warnings,
            graph: None,
            reasoning: None,
        },
        sites,
        filtered,
    ))
}

fn direct_callees<'a>(
    s: &'a NavigationSession,
    caller: &FunctionId,
) -> &'a [crate::navigation::IndexedOutgoingCallSite] {
    s.index.direct_callees(caller)
}

pub fn callees(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
) -> Result<Evidence, QueryError> {
    callees_with_confidence(s, symbol, file, location, depth, false)
}

pub fn callees_with_confidence(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
    exact_only: bool,
) -> Result<Evidence, QueryError> {
    callees_with_sites(s, symbol, file, location, depth, exact_only)
        .map(|(evidence, _, _)| evidence)
}

#[doc(hidden)]
pub fn callees_with_sites(
    s: &NavigationSession,
    symbol: Option<&str>,
    file: Option<&str>,
    location: Option<&str>,
    depth: usize,
    exact_only: bool,
) -> Result<(Evidence, Vec<CallSiteContext>, bool), QueryError> {
    let resolved = seed::resolve_fn(s, symbol, file, location)?;
    let seed_fid = fid_of(&resolved.symbol);
    let query = format!("callees:{}@{}", seed_fid.name, seed_fid.file); // @file identity (R3-M4)
    let mut items = Vec::new();
    let mut filtered = false;
    let mut visited: std::collections::BTreeSet<FunctionId> = std::collections::BTreeSet::new();
    visited.insert(seed_fid.clone());
    let mut frontier = vec![seed_fid];
    for hop in 0..depth {
        // hop 0 = direct hit → score 1.0 (R3-M2); depth=2 → hops 0,1
        let mut next = Vec::new();
        for fid in &frontier {
            for site in direct_callees(s, fid) {
                if site.resolved.is_empty() {
                    if exact_only {
                        filtered = true;
                        continue;
                    }
                    items.push(SortableEvidenceItem {
                        peer: fid.clone(),
                        item: EvidenceItem {
                            symbol: None,
                            location: Location {
                                file: fid.file.clone(),
                                start_line: site.call_site_line,
                                end_line: site.call_site_line,
                                start_byte: 0,
                                end_byte: 0,
                            },
                            score: 1.0 / (1.0 + hop as f32),
                            source: Source::PrismCpg,
                            fallback: false,
                            why: vec![Reason::Calls {
                                callee: site.callee_name.clone(),
                                call_site_line: site.call_site_line,
                                qualifier: site.qualifier.clone(),
                            }],
                            snippet: None,
                            resolution_confidence: None,
                        },
                        call_site_line: site.call_site_line,
                        call_site_start_byte: site.start_byte,
                        call_site_end_byte: site.end_byte,
                        resolution_kind: "",
                        name: site.callee_name.clone(),
                        qualifier: site.qualifier.clone(),
                    });
                    continue;
                }

                for edge in &site.resolved {
                    if exact_only && edge.confidence != ResolutionConfidence::Exact {
                        filtered = true;
                        continue;
                    }
                    let d = &edge.target;
                    let (start_byte, end_byte) = function_bytes(s, d);
                    let sym = Some(SymbolRef::Function {
                        file: d.file.clone(),
                        name: d.name.clone(),
                        start_line: d.start_line,
                        end_line: d.end_line,
                        start_byte,
                        end_byte,
                        ordinal: 0,
                    });
                    let loc = Location {
                        file: d.file.clone(),
                        start_line: d.start_line,
                        end_line: d.end_line,
                        start_byte,
                        end_byte,
                    };
                    items.push(SortableEvidenceItem {
                        peer: fid.clone(),
                        item: EvidenceItem {
                            symbol: sym,
                            location: loc,
                            score: confidence_score(edge.confidence) / (1.0 + hop as f32),
                            source: Source::PrismCpg,
                            fallback: false,
                            why: vec![
                                Reason::Calls {
                                    callee: site.callee_name.clone(),
                                    call_site_line: site.call_site_line,
                                    qualifier: site.qualifier.clone(),
                                },
                                resolution_reason(
                                    s,
                                    edge.kind,
                                    fid,
                                    d,
                                    (site.start_byte, site.end_byte),
                                ),
                            ],
                            snippet: None,
                            resolution_confidence: Some(edge.confidence),
                        },
                        call_site_line: site.call_site_line,
                        call_site_start_byte: site.start_byte,
                        call_site_end_byte: site.end_byte,
                        resolution_kind: edge.kind.as_str(),
                        name: d.name.clone(),
                        qualifier: site.qualifier.clone(),
                    });
                    if visited.insert(d.clone()) {
                        next.push(d.clone());
                    }
                }
            }
        }
        frontier = next;
    }
    sort_evidence_items(&mut items);
    let (items, sites) = items
        .into_iter()
        .map(|row| {
            (
                row.item,
                CallSiteContext {
                    peer: row.peer,
                    start_byte: row.call_site_start_byte,
                    end_byte: row.call_site_end_byte,
                },
            )
        })
        .unzip();
    Ok((
        Evidence {
            query,
            items,
            truncated: false,
            warnings: vec![],
            graph: None,
            reasoning: None,
        },
        sites,
        filtered,
    ))
}
