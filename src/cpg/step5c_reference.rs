//! Serial return-flow reference, retaining both full-graph scans.
use super::*;
use crate::cpg::go_returns::{
    tracked_site, Coverage, GapKind, GoReturnSites, PartialReason, ReturnPool,
};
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
        func_index: &BTreeMap<(String, String, usize), NodeIndex>,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        location_index: &mut BTreeMap<(String, usize), Vec<NodeIndex>>,
        files: &BTreeMap<String, ParsedFile>,
    ) -> (ReturnFlowStats, GoReturnSites) {
        let shared_returns = callee_returns::ReturnCache::new(files);
        let mut stats = ReturnFlowStats::default();
        let mut go_sites = GoReturnSites::default();
        let mut return_value_index: BTreeMap<
            (String, String, usize, usize, usize, usize),
            NodeIndex,
        > = BTreeMap::new();

        for (caller_id, sites) in &cg.calls {
            let Some(caller_parsed) = files.get(&caller_id.file) else {
                continue;
            };
            for site in sites {
                let assignment =
                    caller_parsed.assignment_for_exact_call(site.start_byte, site.end_byte);
                if assignment.is_none()
                    && (caller_parsed.language != crate::languages::Language::Go
                        || site.origin != crate::call_graph::CallSiteOrigin::Source)
                {
                    continue;
                }

                let outcome = cg.resolve_call_site_binding(site);
                let interface_site = tracked_site(caller_parsed, site, &outcome.resolved);
                let mut record_gap =
                    |gap| go_sites.record_site_gap(interface_site, gap, &outcome.resolved);
                let Some(assignment) = assignment else {
                    if interface_site.is_some() {
                        stats.return_flow_skipped_multi += 1;
                        record_gap(GapKind::UnsupportedAssignment);
                    }
                    continue;
                };
                let (callees, multi) =
                    match ReturnPool::classify(caller_parsed, interface_site, &outcome.resolved) {
                        ReturnPool::Single(target) => (vec![target], false),
                        ReturnPool::Interface(targets) => (targets, true),
                        ReturnPool::Skipped(reason) => {
                            if let Some(gap) = reason.record(&mut stats) {
                                record_gap(gap);
                            }
                            continue;
                        }
                    };

                if assignment.lvalues.is_empty()
                    || assignment
                        .lvalues
                        .iter()
                        .any(|lhs| !lhs.path.fields.is_empty())
                {
                    stats.return_flow_skipped_non_simple_lhs += 1;
                    record_gap(GapKind::UnsupportedDestination);
                    continue;
                }

                let mut coverage = Coverage::default();
                for &resolved in &callees {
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

                    let go_blank = |lhs: &crate::ast::PathSpan| {
                        files
                            .get(&caller_id.file)
                            .is_some_and(|f| f.language == crate::languages::Language::Go)
                            && lhs.path.base == "_"
                    };
                    let mut missing = false;
                    let targets: Vec<Option<NodeIndex>> = assignment
                    .lvalues
                    .iter()
                    .map(|lhs| {
                        if go_blank(lhs) {
                            return None;
                        }
                        let found = var_index
                            .get_ref(
                                graph,
                                VarKeyRef {
                                    file: &caller_id.file,
                                    function: &caller_id.name,
                                    function_start_line: caller_id.start_line,
                                    line: lhs.line,
                                    path: &lhs.path,
                                    access: VarAccess::Def,
                                },
                            )
                            .filter(|&idx| {
                                matches!(
                                    &graph[idx],
                                    CpgNode::Variable { start_byte, end_byte, .. }
                                        if *start_byte == lhs.start_byte && *end_byte == lhs.end_byte
                                )
                            });
                        missing |= found.is_none();
                        found
                    })
                    .collect();
                    if missing {
                        stats.return_flow_skipped_non_simple_lhs += 1;
                        record_gap(GapKind::UnsupportedDestination);
                        break;
                    }
                    if targets.iter().all(|slot| slot.is_none()) {
                        stats.return_flow_skipped_blank_lhs += 1;
                        record_gap(GapKind::DiscardedResults);
                        break;
                    }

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

                        for (value, target) in ret.values.iter().zip(&targets) {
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

                                    step5c::tests::record_work(graph.node_count());
                                    let mut inputs: Vec<NodeIndex> = graph
                                    .node_indices()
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
                            modeled.push((endpoint, target));
                        }
                    }

                    step5c::tests::record_work(graph.node_count());
                    let rhs_uses: Vec<NodeIndex> = graph
                    .node_indices()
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
                if multi {
                    coverage.record(&mut go_sites, site, callees.iter().copied(), cg, &mut stats);
                }
            }
        }
        (stats, go_sites)
    }
}
