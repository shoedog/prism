//! Serial return-flow reference, retaining both full-graph scans.
use super::step5c::{destination_slots, field_return, uncertifying_def};
use super::*;
use crate::cpg::go_returns::{tracked_site, GoReturnSites, ReturnPool};
use std::cell::Cell;

thread_local! { static REFERENCE: Cell<bool> = const { Cell::new(false) }; }
pub(super) fn enabled() -> bool {
    REFERENCE.with(Cell::get)
}
pub(super) fn with_reference<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            REFERENCE.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(REFERENCE.with(|c| c.replace(true)));
    f()
}

impl CodePropertyGraph {
    pub(super) fn assemble_step5c_return_flow_reference(
        cg: &CallGraph,
        var_index: &VarIndex,
        hidden: &BTreeSet<NodeIndex>,
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> (ReturnFlowStats, GoReturnSites) {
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

        let sites = cg
            .calls
            .iter()
            .flat_map(|(caller, sites)| sites.iter().map(move |site| (caller, site)));
        for (caller_id, site) in sites {
            if cg.js_ts_super_constructor_target(site).is_some() {
                continue;
            }
            let Some(caller_parsed) = files.get(&caller_id.file) else {
                continue;
            };
            let Some(assignment) =
                caller_parsed.assignment_for_exact_call(site.start_byte, site.end_byte)
            else {
                continue;
            };
            let lvalues = assignment.lvalues;
            let outcome = cg.resolve_call_site_binding(site);
            let candidates = outcome.resolved;
            let caller = caller_parsed;
            let interface_site =
                tracked_site(caller, site, &candidates, &outcome.preserved_returns);

            let pool = ReturnPool::classify(
                cg,
                caller,
                interface_site,
                &candidates,
                &outcome.preserved_returns,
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
                    &lvalues,
                    &mut stats,
                );
                if destinations.is_none() {
                    continue;
                }
            }

            let (callees, ordinary, tracked) = match pool {
                ReturnPool::Single(target) => (vec![target], Some(target), false),
                ReturnPool::Interface {
                    targets,
                    ordinary,
                    capped,
                } => {
                    stats.return_flow_skipped_go_target_limit += usize::from(capped);
                    (targets, ordinary, true)
                }
                ReturnPool::Skipped(reason) => {
                    reason.record(&mut stats);
                    continue;
                }
            };

            let mut partial = false;
            for &resolved in &callees {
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
                        &lvalues,
                        &mut stats,
                    );
                }
                let Some(targets) = &destinations else {
                    break;
                };

                step5c::tests::record_work(graph.node_count());
                let rhs_uses: Vec<NodeIndex> = graph
                    .node_indices()
                    .filter(|idx| !hidden.contains(idx))
                    .filter(|&idx| {
                        matches!(
                            &graph[idx],
                            CpgNode::Variable {
                                file,
                                function,
                                function_start_line,
                                access: VarAccess::Use,
                                start_byte,
                                end_byte,
                                ..
                            } if file == &caller_id.file
                                && function == &caller_id.name
                                && *function_start_line == caller_id.start_line
                                && site.start_byte <= *start_byte
                                && *end_byte <= site.end_byte
                                && caller_parsed.is_certificate_value_use(*start_byte, *end_byte)
                        )
                    })
                    .collect();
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

                                step5c::tests::record_work(graph.node_count());
                                let mut inputs: Vec<NodeIndex> = graph
                                .node_indices()
                                .filter(|idx| !hidden.contains(idx))
                                .filter(|&idx| {
                                    matches!(
                                        &graph[idx],
                                        CpgNode::Variable {
                                            file,
                                            function,
                                            function_start_line,
                                            access: VarAccess::Use,
                                            start_byte,
                                            end_byte,
                                            ..
                                        } if file == &resolved.target.file
                                            && function == &resolved.target.name
                                            && *function_start_line == resolved.target.start_line
                                            && value.start_byte <= *start_byte
                                            && *end_byte <= value.end_byte
                                            && callee_parsed
                                                .is_semantic_value_use(*start_byte, *end_byte)
                                    )
                                })
                                .collect();
                                inputs.sort_by_key(|idx| idx.index());
                                for input in inputs {
                                    graph.add_edge(input, synthetic, CpgEdge::ReturnInput);
                                    stats.return_input_edges += 1;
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
                                rhs_uses: &rhs_uses,
                                tracked: tracked
                                    && (additive || !outcome.preserved_returns.was_single()),
                                traced: false,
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
                        site,
                        &callees,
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
