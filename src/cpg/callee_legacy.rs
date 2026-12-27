//! Frozen pre-C1 caller-local path, used only for complete-assembly identity.
use super::*;
use std::cell::Cell;
thread_local! { static LEGACY: Cell<bool> = const { Cell::new(false) }; }
pub(super) fn enabled() -> bool {
    LEGACY.with(Cell::get)
}
pub(super) fn with_legacy<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            LEGACY.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LEGACY.with(|c| c.replace(true)));
    f()
}
pub(super) fn collect(
    cg: &CallGraph,
    index: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
    files: &BTreeMap<String, ParsedFile>,
    later: &crate::cpg::later_reads::Candidates<'_>,
) -> props_binding::Step5bOutput {
    cg.calls.iter().fold(
        props_binding::Step5bOutput::default(),
        |mut output, (caller, sites)| {
            output.merge(CodePropertyGraph::step5b_caller_legacy(
                caller, sites, cg, index, exact, graph, files, later,
            ));
            output
        },
    )
}
impl CodePropertyGraph {
    pub(super) fn step5b_caller_legacy(
        caller_id: &FunctionId,
        sites: &BTreeSet<CallSite>,
        cg: &CallGraph,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
        files: &BTreeMap<String, ParsedFile>,
        later: &crate::cpg::later_reads::Candidates<'_>,
    ) -> props_binding::Step5bOutput {
        let mut output = props_binding::Step5bOutput::default();
        let Some(caller_parsed) = files.get(&caller_id.file) else {
            return output;
        };
        let mut param_cache = BTreeMap::new();
        let mut rest_cache = BTreeMap::new();
        let mut pattern_cache = BTreeMap::new();
        let trace_builtin = builtin_callbacks::diagnostic::enabled();
        let jsx = jsx_props::Collector::new(cg, caller_parsed, graph, var_index, exact_var_index);
        for site in sites {
            if let Some(parsed) = files.get(&caller_id.file) {
                builtin_callbacks::collect(
                    &mut output.flows,
                    site,
                    caller_id,
                    parsed,
                    var_index,
                    exact_var_index,
                    graph,
                    trace_builtin,
                );
            }
            let Some(resolved_site) = jsx.resolve_site(
                site,
                &mut output,
                jsx_props::Patterns::Direct(files, &mut pattern_cache),
            ) else {
                continue;
            };
            let exact_singleton = object_literal_args::exact_singleton(&resolved_site);
            let mut call_args = None;
            let literals = object_literal_args::inventory(
                caller_parsed,
                site,
                &mut call_args,
                spread_args::for_call,
                &resolved_site,
                files,
                &mut output.props,
            );
            for resolved in resolved_site {
                // P3 (F1): R6MultiOwnerCandidate is an unverified, capped NameOnly
                // maybe-edge (nav-only). DataFlow carries no confidence/kind and
                // taint consumes it directly, so wiring an arg->param edge here
                // would leak taint into an unconfirmed owner. The Call/Return CPG
                // edges (Step 5) are untouched — nav still sees the candidate.
                if resolved.kind == ResolutionKind::R6MultiOwnerCandidate {
                    continue;
                }
                let callee_id = resolved.target;
                let cross_file_free_single_exact = resolved.kind == ResolutionKind::FreeSingle
                    && resolved.confidence == ResolutionConfidence::Exact
                    && callee_id.file != caller_id.file;
                let (args, offsets) =
                    call_args.get_or_insert_with(|| spread_args::for_call(caller_parsed, site));
                if args.is_empty() {
                    continue;
                }
                let callee_parsed = match files.get(&callee_id.file) {
                    Some(p) => p,
                    None => continue,
                };
                let receiver = cg.python_class_method_offset(site, callee_id);
                let param_nodes = callee_params::admit_anonymous_slots(
                    callee_id,
                    resolved.kind,
                    param_cache
                        .entry((callee_id.clone(), receiver))
                        .or_insert_with(|| {
                            callee_params::param_def_nodes(
                                callee_parsed,
                                callee_id,
                                var_index,
                                graph,
                                receiver,
                            )
                        })
                        .as_deref()
                        .unwrap_or_default(),
                    |target| target.bare.is_some(),
                );
                let inputs = object_literal_args::SiteInputs {
                    #[cfg(test)]
                    call_bytes: (site.start_byte, site.end_byte),
                    caller_id,
                    caller_parsed,
                    callee_parsed,
                    args,
                    var_index,
                    exact_var_index: exact_var_index,
                    graph,
                    cross_file_free_single_exact,
                };
                let bare = param_nodes
                    .first()
                    .and_then(Option::as_ref)
                    .and_then(|t| t.bare);
                let admission = bare_param_admission::Admission::new(
                    bare,
                    site,
                    cg,
                    &resolved,
                    exact_singleton,
                    cross_file_free_single_exact,
                );
                let patterns = &mut pattern_cache;
                object_literal_args::collect(
                    &mut output,
                    &literals,
                    &inputs,
                    site,
                    cg,
                    callee_id,
                    param_nodes,
                    &admission,
                    |target| target.bare,
                    |target| Some(target.node),
                    move || {
                        patterns.entry(callee_id.clone()).or_insert_with(|| {
                            callee_params::compute_pattern_formal_nodes(
                                callee_parsed,
                                callee_id,
                                exact_var_index,
                                graph,
                            )
                        })
                    },
                    |facts| facts.as_ref(),
                    |node| Some(*node),
                );
                for ((arg_text, arg_span), slot) in args.iter().zip(&offsets.slot) {
                    let Some(param) = slot
                        .and_then(|slot| param_nodes.get(slot))
                        .and_then(Option::as_ref)
                        .filter(|target| admission.ordinary(target.bare))
                    else {
                        continue;
                    };
                    // Field-sensitive arg binding (from PR #113): prefer the full access path
                    // (e.g. `o.data`) so interproc taint flows from the specific field, falling
                    // back to the base (`o`) — the pre-change behavior — when no field-path var
                    // node exists (recall-preserving).
                    let full_arg_path = caller_parsed
                        .bounded_argument_member_path_at(arg_span.start, arg_span.end)
                        .unwrap_or_else(|| AccessPath::from_expr(arg_text));
                    let mut arg_paths = vec![full_arg_path.clone()];
                    let base_arg_path = AccessPath::simple(&full_arg_path.base);
                    if base_arg_path != full_arg_path {
                        arg_paths.push(base_arg_path);
                    }
                    // Supplement, not replace: emit an edge from EACH resolved arg node (the
                    // field path AND the base) so both field-rooted and whole-object taint cross
                    // the boundary. prism's DFG does not propagate base taint into field nodes, so
                    // binding only the field would drop object-level taint the base edge carries.
                    let mut arg_idxs: Vec<NodeIndex> = arg_paths
                        .into_iter()
                        .filter_map(|arg_path| {
                            Self::argument_var_node_in_span_with_exact(
                                caller_id,
                                caller_parsed,
                                &arg_path,
                                arg_span,
                                var_index,
                                exact_var_index,
                                graph,
                            )
                        })
                        .collect();
                    if arg_idxs.is_empty() {
                        arg_idxs.extend(later.lookup(site, arg_span));
                    }
                    if param.field_only {
                        go_field_only::admit(
                            &mut arg_idxs,
                            &inputs,
                            exact_singleton,
                            arg_span,
                            later,
                        );
                    }
                    for from in arg_idxs {
                        output.flows.push(PendingArgumentFlow {
                            edge: (
                                from,
                                param.node,
                                CpgEdge::DataFlow(FlowConfidence::from(resolved.confidence)),
                            ),
                            cross_file_free_single_exact,
                            bare_literal: false,
                        });
                    }
                }
                go_argument_forms::collect(
                    &mut output.converted,
                    &inputs,
                    site,
                    &offsets.slot,
                    FlowConfidence::from(resolved.confidence),
                    exact_singleton,
                    |slot| {
                        let target = param_nodes.get(slot)?.as_ref()?;
                        Some((target.node, target.field_only))
                    },
                    || {
                        rest_params::compute_rest_def_node(
                            callee_parsed,
                            callee_id,
                            var_index,
                            graph,
                        )
                    },
                    later,
                );
                if !rest_params::admitted(&inputs, site, cg, &resolved, exact_singleton) {
                    continue;
                }
                let Some(target) = *rest_cache.entry(callee_id.clone()).or_insert_with(|| {
                    rest_params::compute_rest_def_node(callee_parsed, callee_id, var_index, graph)
                }) else {
                    continue;
                };
                rest_params::collect(
                    &mut output.flows,
                    &inputs,
                    target,
                    offsets,
                    resolved.confidence.into(),
                );
            }
        }
        output
    }
}

/// Frozen pre-C2 first-match lookup and syntax walk. No candidate lookup table.
pub(super) fn returns(
    parsed: &ParsedFile,
    callee: &FunctionId,
) -> Option<Vec<crate::ast::ReturnInfo>> {
    let node = parsed.all_functions().into_iter().find(|node| {
        parsed.node_line_range(node).0 == callee.start_line
            && parsed
                .language
                .function_name(node)
                .is_some_and(|name| parsed.node_text(&name) == callee.name.as_str())
    })?;
    Some(parsed.return_value_nodes(&node))
}
