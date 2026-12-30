//! Return flow: owner-local read selection, with the original serial mutations.
use super::*;
use crate::cpg::go_returns::{GoReturnSites, ReturnPool};

#[cfg(test)]
#[path = "step5c_blank_tests.rs"]
mod blank_tests;
#[path = "step5c_facts.rs"]
mod facts;
#[path = "step5c_field_return.rs"]
pub(super) mod field_return;
#[cfg(test)]
#[path = "step5c_tests.rs"]
pub(super) mod tests;
#[path = "step5c_uses.rs"]
mod uses;

impl CodePropertyGraph {
    pub(super) fn assemble_step5c_return_flow(
        go_satisfiers: &crate::resolution::go::satisfiers::GoSatisfierMemo<'_>,
        var_index: &VarIndex,
        hidden: &BTreeSet<NodeIndex>,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> (ReturnFlowStats, GoReturnSites) {
        #[cfg(test)]
        go_satisfiers.set_phase(2);
        #[cfg(test)]
        if step5c_reference::enabled() {
            return Self::assemble_step5c_return_flow_reference(
                go_satisfiers.graph(),
                var_index,
                hidden,
                func_index,
                graph,
                location_index,
                files,
            );
        }
        // Step 5c adds only ReturnValue nodes: Variable Use identities stay fixed.
        let uses = uses::UseIndex::without(graph, hidden);
        let callers = facts::collect(go_satisfiers, files, &uses);
        #[cfg(test)]
        crate::cpg::s1_trace::capture::run_after_collect(files);
        let shared_returns = callee_returns::ReturnCache::new(files);
        let mut stats = ReturnFlowStats::default();
        let mut go_sites = GoReturnSites::default();
        let mut singleton_inputs = BTreeSet::new();
        let mut base_reads = field_return::BaseReads::new();
        let mut uncertifying_defs = BTreeMap::new();
        let mut return_value_index: BTreeMap<
            (String, String, usize, usize, usize, usize),
            NodeIndex,
        > = BTreeMap::new();

        let sites = callers.iter().flat_map(|(caller, facts, metadata)| {
            facts
                .iter()
                .enumerate()
                .map(move |(index, facts)| (*caller, index, facts, metadata))
        });
        for (caller_id, index, facts, metadata) in sites {
            let facts::SiteFacts {
                lvalues,
                resolved: candidates,
                rhs_uses,
            } = facts;
            let caller = &files[&caller_id.file];
            let none = Default::default();
            let interface = metadata.interface.get(&index);
            let interface_site = interface.map(|(site, _)| *site);
            let preserved = interface.map_or(&none, |(_, preserved)| preserved);
            let pool = ReturnPool::classify(
                go_satisfiers.graph(),
                caller,
                interface_site,
                candidates,
                preserved,
            );
            if let (Some(_), ReturnPool::Skipped(reason)) = (interface_site, &pool) {
                reason.record(&mut stats);
                continue;
            }
            let invalid_lhs =
                lvalues.is_empty() || lvalues.iter().any(|lhs| !lhs.path.fields.is_empty());
            if invalid_lhs && (interface_site.is_some() || matches!(pool, ReturnPool::Single(_))) {
                stats.return_flow_skipped_non_simple_lhs += 1;
                continue;
            }

            // Count destination refusals once for a Go interface site.
            let mut destinations = None;
            if interface_site.is_some() {
                destinations = destination_slots(
                    graph,
                    var_index,
                    caller_id,
                    caller.language,
                    lvalues,
                    &mut stats,
                );
                if destinations.is_none() {
                    continue;
                }
            }

            let singleton;
            let interface;
            let (callees, ordinary, tracked) = match pool {
                ReturnPool::Single(target) => {
                    singleton = [target];
                    (singleton.as_slice(), Some(target), false)
                }
                ReturnPool::Interface {
                    targets,
                    ordinary,
                    capped,
                } => {
                    stats.return_flow_skipped_go_target_limit += usize::from(capped);
                    interface = targets;
                    (interface.as_slice(), ordinary, true)
                }
                ReturnPool::Skipped(reason) => {
                    reason.record(&mut stats);
                    continue;
                }
            };

            let mut partial = false;
            for &resolved in callees {
                let additive = Some(resolved) != ordinary;
                let Some(callee_parsed) = files.get(&resolved.target.file) else {
                    partial |= additive;
                    continue;
                };
                let cell = shared_returns.get(resolved.target);
                let Some(returns) = cell.get().expect("initialized return facts").as_ref() else {
                    partial |= additive;
                    continue;
                };

                if destinations.is_none() {
                    destinations = destination_slots(
                        graph,
                        var_index,
                        caller_id,
                        caller.language,
                        lvalues,
                        &mut stats,
                    );
                }
                let Some(targets) = &destinations else {
                    break;
                };

                let mut modeled: Vec<(NodeIndex, NodeIndex)> = Vec::new();
                let mut complete_returns = !returns.is_empty();
                for ret in returns {
                    if ret.values.is_empty() {
                        stats.return_flow_skipped_named_return += 1;
                        complete_returns = false;
                        continue;
                    }
                    if targets.len() > 1
                        && ret.values.len() == 1
                        && callee_parsed
                            .language
                            .is_call_node(ret.values[0].kind.as_str())
                    {
                        stats.return_flow_skipped_forwarded_return += 1;
                        complete_returns = false;
                        continue;
                    }
                    if ret.values.len() != targets.len() {
                        stats.return_flow_skipped_arity_mismatch += 1;
                        complete_returns = false;
                        continue;
                    }

                    for (value, target) in ret.values.iter().zip(targets) {
                        let Some(target) = *target else {
                            continue;
                        };
                        let simple_path = matches!(
                            value.kind.as_str(),
                            "identifier"
                                | "field_expression"
                                | "member_expression"
                                | "selector_expression"
                                | "attribute"
                                | "field_access"
                                | "dot_index_expression"
                                | "method_index_expression"
                        ) && !callee_parsed
                            .field_access_below_a_call(value.start_byte, value.end_byte);
                        let simple_path = simple_path.then(|| {
                            callee_parsed
                                .bounded_member_path_at(value.start_byte, value.end_byte)
                                .unwrap_or_else(|| AccessPath::from_expr(&value.text))
                        });

                        let endpoint = simple_path.and_then(|path| {
                            var_index
                                .get_ref(
                                    graph,
                                    VarKeyRef {
                                        file: &resolved.target.file,
                                        function: &resolved.target.name,
                                        function_start_line: resolved.target.start_line,
                                        line: value.line,
                                        path: &path,
                                        access: VarAccess::Use,
                                    },
                                )
                                .filter(|&idx| {
                                    matches!(
                                        &graph[idx],
                                        CpgNode::Variable { start_byte, end_byte, .. }
                                            if value.start_byte <= *start_byte
                                                && *end_byte <= value.end_byte
                                    )
                                })
                        });

                        let endpoint = if let Some(endpoint) = endpoint {
                            endpoint
                        } else {
                            let identity = (
                                resolved.target.file.clone(),
                                resolved.target.name.clone(),
                                resolved.target.start_line,
                                ret.start_byte,
                                ret.end_byte,
                                value.slot,
                            );
                            if let Some(&synthetic) = return_value_index.get(&identity) {
                                synthetic
                            } else {
                                let synthetic = graph.add_node(CpgNode::ReturnValue {
                                    file: resolved.target.file.clone(),
                                    function: resolved.target.name.clone(),
                                    function_start_line: resolved.target.start_line,
                                    line: value.line,
                                    return_start_byte: ret.start_byte,
                                    return_end_byte: ret.end_byte,
                                    child_slot: value.slot,
                                    start_byte: value.start_byte,
                                    end_byte: value.end_byte,
                                });
                                return_value_index.insert(identity, synthetic);
                                location_index
                                    .entry((resolved.target.file.clone(), value.line))
                                    .or_default()
                                    .push(synthetic);
                                if let Some(&function) = func_index.get(&(
                                    resolved.target.file.clone(),
                                    resolved.target.name.clone(),
                                    resolved.target.start_line,
                                )) {
                                    graph.add_edge(function, synthetic, CpgEdge::Contains);
                                }

                                let mut inputs = uses.within(
                                    resolved.target,
                                    value.start_byte,
                                    value.end_byte,
                                    callee_parsed,
                                );
                                inputs.sort_by_key(|idx| idx.index());
                                for input in inputs {
                                    graph.add_edge(input, synthetic, CpgEdge::ReturnInput);
                                    stats.return_input_edges += 1;
                                    if metadata.traced.is_some() {
                                        crate::cpg::s1_trace::return_input(graph, input, synthetic);
                                    }
                                }
                                synthetic
                            }
                        };
                        if matches!(graph[endpoint], CpgNode::ReturnValue { .. }) {
                            if additive {
                                go_sites.extra_inputs.insert(endpoint.index());
                            } else {
                                singleton_inputs.insert(endpoint.index());
                            }
                        }
                        modeled.push((endpoint, target));
                        field_return::add_whole_base(
                            field_return::Assembly {
                                graph,
                                var_index,
                                func_index,
                                location_index,
                                return_value_index: &mut return_value_index,
                                singleton_inputs: &mut singleton_inputs,
                                stats: &mut stats,
                                base_reads: &mut base_reads,
                            },
                            field_return::Operand {
                                callee: resolved.target,
                                parsed: callee_parsed,
                                ret,
                                value,
                                rhs_uses,
                                tracked: tracked && (additive || !preserved.was_single()),
                                traced: metadata.traced.is_some(),
                            },
                            endpoint,
                            target,
                            &mut modeled,
                        );
                    }
                }

                let all_rhs_uses_bound = rhs_uses.iter().all(|&use_idx| {
                    graph.edges(use_idx).any(|edge| {
                        matches!(edge.weight(), CpgEdge::DataFlow(_))
                            && matches!(
                                &graph[edge.target()],
                                CpgNode::Variable {
                                    file,
                                    function,
                                    function_start_line,
                                    access: VarAccess::Def,
                                    path,
                                    start_byte,
                                    end_byte,
                                    ..
                                } if file == &resolved.target.file
                                    && function == &resolved.target.name
                                    && *function_start_line == resolved.target.start_line
                                    && (path.has_fields() || !*uncertifying_defs.entry(edge.target())
                                        .or_insert_with(|| uncertifying_def(
                                            callee_parsed, &path.base, *start_byte..*end_byte,
                                        )))
                            )
                    })
                });
                let certified = complete_returns && all_rhs_uses_bound && !modeled.is_empty();
                partial |= additive && !complete_returns;
                if let Some(traced) = metadata.traced.as_ref().filter(|_| !additive) {
                    crate::cpg::s1_trace::suppression(
                        traced[index],
                        resolved.target,
                        certified,
                        complete_returns,
                        all_rhs_uses_bound,
                    );
                }
                if certified && !additive {
                    stats.return_flow_suppression_certified += 1;
                } else if !additive {
                    if !complete_returns {
                        stats.return_flow_suppression_void_incomplete_returns += 1;
                    }
                    if !all_rhs_uses_bound {
                        stats.return_flow_suppression_void_unbound_uses += 1;
                    }
                }
                if tracked && !modeled.is_empty() {
                    go_sites.record(
                        interface_site.expect("interface call"),
                        callees,
                        resolved.target,
                        additive,
                        certified,
                        modeled.iter().map(|&(_, to)| to),
                    );
                }
                for (from, to) in modeled {
                    graph.add_edge(
                        from,
                        to,
                        CpgEdge::ReturnFlow {
                            suppress_shortcut: certified && !additive,
                        },
                    );
                    stats.return_flow_edges += 1;
                }
            }
            if partial {
                stats.return_flow_go_partial += 1;
            }
        }
        go_sites
            .extra_inputs
            .retain(|node| !singleton_inputs.contains(node));
        (stats, go_sites)
    }
}

/// Whether an edge into this definition of a formal leaves a call uncertified, as it was before
/// the edge existed: the formal is read bare only in the arguments of a chain, or (Go) only
/// through its fields, where the definition reaches no whole read (#1259).
pub(super) fn uncertifying_def(
    callee: &ParsedFile,
    name: &str,
    span: std::ops::Range<usize>,
) -> bool {
    callee.go_field_only_at(span.clone()) || callee.formal_def_requires_chain_arguments(name, span)
}

pub(super) fn destination_slots(
    graph: &DiGraph<CpgNode, CpgEdge>,
    var_index: &VarIndex,
    caller: &FunctionId,
    language: crate::languages::Language,
    lvalues: &[crate::ast::PathSpan],
    stats: &mut ReturnFlowStats,
) -> Option<Vec<Option<NodeIndex>>> {
    let mut slots = Vec::with_capacity(lvalues.len());
    for lhs in lvalues {
        if language == crate::languages::Language::Go && lhs.path.base == "_" {
            slots.push(None);
            continue;
        }
        let found = var_index
            .get_ref(
                graph,
                VarKeyRef {
                    file: &caller.file,
                    function: &caller.name,
                    function_start_line: caller.start_line,
                    line: lhs.line,
                    path: &lhs.path,
                    access: VarAccess::Def,
                },
            )
            .filter(|&idx| {
                matches!(
                    &graph[idx],
                    CpgNode::Variable { start_byte, end_byte, .. }
                        if (*start_byte, *end_byte) == (lhs.start_byte, lhs.end_byte)
                )
            });
        let Some(node) = found else {
            stats.return_flow_skipped_non_simple_lhs += 1;
            return None;
        };
        slots.push(Some(node));
    }
    if slots.iter().all(Option::is_none) {
        stats.return_flow_skipped_blank_lhs += 1;
        return None;
    }
    Some(slots)
}
