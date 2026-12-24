//! Return flow: owner-local read selection, with the original serial mutations.
use super::*;
use crate::cpg::go_returns::{Coverage, GoReturnSites, PartialReason, ReturnPool};

#[cfg(test)]
#[path = "step5c_blank_tests.rs"]
mod blank_tests;
#[path = "step5c_facts.rs"]
mod facts;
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
        let mut return_value_index: BTreeMap<
            (String, String, usize, usize, usize, usize),
            NodeIndex,
        > = BTreeMap::new();

        for (caller_id, facts, metadata) in callers {
            for (index, facts) in facts.into_iter().enumerate() {
                let facts::SiteFacts {
                    lvalues,
                    resolved: candidates,
                    rhs_uses,
                } = facts;
                let caller = &files[&caller_id.file];
                let interface_site = metadata.interface.get(&index).copied();

                let pool = ReturnPool::classify(caller, interface_site, &candidates);
                let invalid_lhs =
                    lvalues.is_empty() || lvalues.iter().any(|lhs| !lhs.path.fields.is_empty());
                if invalid_lhs
                    && (interface_site.is_some() || matches!(pool, ReturnPool::Single(_)))
                {
                    stats.return_flow_skipped_non_simple_lhs += 1;
                    continue;
                }

                // Resolve the destination before filing any omission for a Go interface call.
                // The singleton keeps its existing body check before looking up definition nodes.
                let mut destinations = None;
                if interface_site.is_some() {
                    destinations = destination_slots(
                        graph,
                        var_index,
                        caller_id,
                        caller.language,
                        &lvalues,
                        &mut stats,
                    );
                    if destinations.is_none() {
                        continue;
                    }
                }

                let singleton;
                let interface;
                let (targets, multi) = match pool {
                    ReturnPool::Single(target) => {
                        singleton = [target];
                        (singleton.as_slice(), false)
                    }
                    ReturnPool::Interface(targets) => {
                        interface = targets;
                        (interface.as_slice(), true)
                    }
                    ReturnPool::Skipped(reason) => {
                        if let Some(gap) = reason.record(&mut stats) {
                            go_sites.record_site_gap(interface_site, gap, &candidates);
                        }
                        continue;
                    }
                };

                let mut coverage = Coverage::default();
                for &resolved in targets {
                    let Some(callee_parsed) = files.get(&resolved.target.file) else {
                        coverage.miss(resolved.target, PartialReason::MissingBody);
                        continue;
                    };
                    let cell = shared_returns.get(resolved.target);
                    let Some(returns) = cell.get().expect("initialized return facts").as_ref()
                    else {
                        coverage.miss(resolved.target, PartialReason::MissingBody);
                        continue;
                    };

                    if destinations.is_none() {
                        destinations = destination_slots(
                            graph,
                            var_index,
                            caller_id,
                            caller.language,
                            &lvalues,
                            &mut stats,
                        );
                    }
                    let Some(targets) = &destinations else {
                        break;
                    };

                    let mut modeled: Vec<(NodeIndex, NodeIndex)> = Vec::new();
                    let mut incomplete = returns.is_empty().then_some(PartialReason::NoReturn);
                    for ret in returns {
                        if ret.values.is_empty() {
                            stats.return_flow_skipped_named_return += 1;
                            incomplete.get_or_insert(PartialReason::NamedResult);
                            continue;
                        }
                        if targets.len() > 1
                            && ret.values.len() == 1
                            && callee_parsed
                                .language
                                .is_call_node(ret.values[0].kind.as_str())
                        {
                            stats.return_flow_skipped_forwarded_return += 1;
                            incomplete.get_or_insert(PartialReason::Forwarded);
                            continue;
                        }
                        if ret.values.len() != targets.len() {
                            stats.return_flow_skipped_arity_mismatch += 1;
                            incomplete.get_or_insert(PartialReason::Arity);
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
                            )
                            .then(|| {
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
                                                    && (!multi || (value.start_byte, value.end_byte) == (*start_byte, *end_byte))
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
                                            crate::cpg::s1_trace::return_input(
                                                graph, input, synthetic,
                                            );
                                        }
                                    }
                                    synthetic
                                }
                            };
                            modeled.push((endpoint, target));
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
                                        ..
                                    } if file == &resolved.target.file
                                        && function == &resolved.target.name
                                        && *function_start_line == resolved.target.start_line
                                )
                        })
                    });
                    let complete_returns = incomplete.is_none();
                    let certified =
                        !multi && complete_returns && all_rhs_uses_bound && !modeled.is_empty();
                    if let Some(reason) = incomplete {
                        coverage.miss(resolved.target, reason);
                    }
                    if let Some(traced) = metadata.traced.as_ref().filter(|_| !multi) {
                        crate::cpg::s1_trace::suppression(
                            traced[index],
                            resolved.target,
                            certified,
                            complete_returns,
                            all_rhs_uses_bound,
                        );
                    }
                    if certified {
                        stats.return_flow_suppression_certified += 1;
                    } else if !multi {
                        if !complete_returns {
                            stats.return_flow_suppression_void_incomplete_returns += 1;
                        }
                        if !all_rhs_uses_bound {
                            stats.return_flow_suppression_void_unbound_uses += 1;
                        }
                    }
                    for (from, to) in modeled {
                        if multi {
                            coverage.results.insert(to);
                        }
                        graph.add_edge(
                            from,
                            to,
                            CpgEdge::ReturnFlow {
                                suppress_shortcut: certified,
                            },
                        );
                        stats.return_flow_edges += 1;
                    }
                }
                if let Some(site) = interface_site.filter(|_| multi) {
                    coverage.record(
                        &mut go_sites,
                        site,
                        targets.iter().copied(),
                        go_satisfiers.graph(),
                        &mut stats,
                    );
                }
            }
        }
        (stats, go_sites)
    }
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
