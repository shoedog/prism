//! Per-file extraction. Body moved from the baseline Rayon closure.
use super::{FileRefs, Producer};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::c::macro_census::CMacroCensus;
use crate::call_graph::rust::macro_args::RustMacroCensus;
use crate::cpg::{
    reaching_definitions_with_exact, ElementFinal, ElementTrace, FileCfgEdgeIndex, FlowConfidence,
    FlowDoubt, JsCfgTrace, RdFileStats, RdOutcome,
};
use crate::data_flow::s1_evidence::{CapKind, FileEvidence, Refusal};
use crate::data_flow::{ExactFlowEdge, FlowEdge, VarAccessKind, VarLocation};
use std::collections::{BTreeMap, BTreeSet};

#[path = "file_compact.rs"]
mod compact;
#[cfg(test)]
pub(in crate::data_flow) use compact::FILE_RESULTS;

impl Producer {
    // Preserve the extracted closure's line breaks for the indentation-only byte control.
    #[cfg(test)]
    pub(super) fn file_refs(file_path: &String, parsed: &ParsedFile) -> FileRefs {
        // The one-file census is the same-file verdict: the seam for callers with no repository.
        let census = RustMacroCensus::of_file(parsed);
        let c_census = CMacroCensus::of_file(parsed);
        Self::file_refs_with_census(file_path, parsed, &census, &c_census)
    }

    #[rustfmt::skip]
    pub(super) fn file_refs_with_census(
        file_path: &String,
        parsed: &ParsedFile,
        census: &RustMacroCensus,
        c_census: &CMacroCensus,
    ) -> FileRefs {
        Self::file_refs_impl(file_path, parsed, Some(super::fallback_cap::FALLBACK_EDGE_CAP), census, c_census, None)
    }

    #[cfg(test)]
    pub(super) fn file_refs_with_cap(
        file_path: &String,
        parsed: &ParsedFile,
        cap: Option<usize>,
    ) -> FileRefs {
        let census = RustMacroCensus::of_file(parsed);
        let c_census = CMacroCensus::of_file(parsed);
        Self::file_refs_impl(file_path, parsed, cap, &census, &c_census, None)
    }

    pub(super) fn file_s1_evidence(
        file: &String,
        parsed: &ParsedFile,
        census: &RustMacroCensus,
        c_census: &CMacroCensus,
        cap: usize,
    ) -> FileEvidence {
        let mut evidence = FileEvidence::new(parsed);
        Self::file_refs_impl(
            file,
            parsed,
            Some(cap),
            census,
            c_census,
            Some(&mut evidence),
        );
        evidence.finish();
        evidence
    }

    #[rustfmt::skip]
    fn file_refs_impl(file_path: &String, parsed: &ParsedFile, cap: Option<usize>, census: &RustMacroCensus, c_census: &CMacroCensus, mut evidence: Option<&mut FileEvidence>) -> FileRefs {
        let _profile_file = crate::profile::Phase::file("dfg.file_extract", file_path);
        let mut defs: BTreeMap<(String, String, usize, AccessPath), Vec<VarLocation>> =
            BTreeMap::new();
        let mut uses: BTreeMap<(String, String, usize, AccessPath), Vec<VarLocation>> =
            BTreeMap::new();
        let mut edges = Vec::new();
        let mut labels = BTreeMap::new();
        let mut exact_labels = BTreeMap::new();
        let mut rd_function_stats = RdFileStats::default();
        let mut js_cfg_trace = JsCfgTrace::new(parsed);
        if parsed.language.is_js_family() && !crate::cfg::js_loops::main_loop_cfg() {
            rd_function_stats.loop_plan = parsed.js_loop_plan().counters();
        }
        // Go's blank identifier has no stored value. Keep raw syntax for aliases
        // and U/D proofs; admit only nonblank paths into DFG and RD collections.
        let keep_path = |path: &AccessPath| {
            parsed.language != crate::languages::Language::Go || path.base != "_"
        };

        let function_nodes = parsed.all_functions();
        let member_refs = crate::ast::member_reference_index::MemberReferenceSearch::new(parsed);
        // PR-B perf: one file-level CFG edge build shared by every pass.
        let file_cfg_edges = std::cell::OnceCell::new();
        // Borrows only this file's immutable CFG; drops before its backing cell.
        let file_cfg_edge_index = std::cell::OnceCell::new();
        // Type names the file declares, read once per file by the Go callback gate.
        let declared_types = std::cell::OnceCell::new();
        // The exposed-owner test of the C/C++ rules (#829 G10), read once per file.
        let c_file_parens = std::cell::OnceCell::new();
        let js_role_file = std::cell::OnceCell::new();
        let mut js_order = super::js_order::FileFacts::default();
        let python_order = super::python_order::FileFacts::default();
        // Lane 10 element recall: Some for a Python file with an indexed-store candidate.
        let mut element_trace = ElementTrace::begin(file_path, parsed);
        let mut owner_counts = BTreeMap::new();
        for func_node in &function_nodes {
            // js-param-defs PR-B: anonymous JS/TS/TSX callables own a
            // synthetic, non-referenceable `<anon@L:C>` DFG identity.
            if let Some(name) = parsed.dfg_owner_name(func_node) {
                let key = (name, parsed.node_line_range(func_node).0);
                *owner_counts.entry(key).or_insert(0usize) += 1;
            }
        }
        // The write-census tables load once per process. The JS U/D owner switch reads
        // them, so load them before the first owner's profile interval opens; otherwise
        // that owner is charged for the load.
        if parsed.language.is_js_family() {
            let _ = crate::js_write_census::tables::Tables::shared();
        }
        'functions: for func_node in function_nodes {
            let func_name = match parsed.dfg_owner_name(&func_node) {
                Some(n) => n,
                None => continue,
            };
            // PR-B: a synthetic pass owns only its own scope (bytes inside
            // the callable, outside nested callables). Legacy named passes
            // keep their line-based coverage byte-identically.
            let synthetic = crate::ast::is_synthetic_owner(&func_name);
            let (start, end) = parsed.node_line_range(&func_node);
            let mut profile_owner = crate::profile::Owner::begin(file_path, parsed, func_node, &func_name);
            let owner_is_unique = owner_counts
                .get(&(func_name.clone(), start))
                .is_some_and(|count| *count == 1);
            let all_lines: BTreeSet<usize> = (start..=end).collect();
            let param_occurrences = parsed.function_parameter_occurrences(&func_node);
            super::param_alias_trace::trace(
                parsed,
                &func_node,
                &func_name,
                &all_lines,
                param_occurrences.iter().map(|(name, _, _)| name.as_str()),
            );
            let refused_formals: BTreeSet<_> = parsed
                .js_ts_parameter_refusals(&func_node)
                .into_iter()
                .filter(|(_, seam, eval, args)| synthetic && (*seam || *eval || *args))
                .map(|(name, _, _, _)| name)
                .collect();
            let refused_occurrence = |path: &AccessPath, byte| {
                refused_formals.contains(path.base.as_str())
                    && parsed.js_ts_occurrence_binds_formal(&func_node, &path.base, byte)
            };

            // Phase 3: Build local alias map for this function.
            // Tracks `ptr = dev` so that `ptr->field` resolves to `dev->field`.
            // Also tracks destructuring: `const { name } = obj` → name resolves to obj.name.
            let mut lvalue_spans =
                parsed.assignment_lvalue_spans_with_census(&func_node, &all_lines, c_census);
            let mut nested_write_spans = Vec::new();
            if synthetic {
                lvalue_spans.retain(|span| {
                    // W4: object-backed writes are not proved lexical
                    // Defs, and cannot contribute even kill-only input.
                    if parsed.js_ts_span_in_with_body(span.start_byte, span.end_byte)
                        || refused_occurrence(&span.path, span.start_byte)
                        // #761: an alias of a refused formal (`d = f`, `f` a seam binding) reads it.
                        || parsed
                            .js_ts_param_default_alias_target_at(span.start_byte, span.end_byte)
                            .is_some_and(|target| refused_formals.contains(target.as_str()))
                        || span.path.base == "this"
                            && parsed.js_ts_span_this_rebound_between(
                                span.start_byte,
                                span.end_byte,
                                &func_node,
                            )
                    {
                        return false;
                    }
                    // An uninitialised body var supplies no value after
                    // the refused seam copy. Keep actual assignments.
                    if parsed.js_ts_seam_binding(&func_node, &span.path.base)
                        && parsed
                            .tree
                            .root_node()
                            .descendant_for_byte_range(span.start_byte, span.end_byte)
                            .and_then(|n| n.parent())
                            .is_some_and(|n| {
                                n.kind() == "variable_declarator"
                                    && n.child_by_field_name("value").is_none()
                            })
                    {
                        return false;
                    }
                    let own = parsed.js_ts_span_in_own_scope(
                        &func_node,
                        span.start_byte,
                        span.end_byte,
                    );
                    if !own
                        && func_node.start_byte() <= span.start_byte
                        && span.end_byte <= func_node.end_byte()
                    {
                        nested_write_spans.push(span.clone());
                    }
                    own
                });
            }
            let header_targets = parsed.go_header_target_bytes(func_node);
            let mut alias_targets_by_byte = BTreeMap::new();
            let (alias_map, raw_aliases) = if synthetic {
                // PR-B D11: a synthetic pass derives its aliases from its own
                // own-scope lvalue identifiers only (plain `=`, declarators,
                // flat object destructuring); outer/nested/augmented
                // assignments never mint an alias here (fail closed).
                let raw: Vec<_> = lvalue_spans
                    .iter()
                    .filter(|span| span.path.is_simple())
                    .filter_map(|span| {
                        parsed
                            .js_ts_own_alias_target(span.start_byte, span.end_byte)
                            .map(|target| {
                                alias_targets_by_byte
                                    .insert(span.start_byte, target.clone());
                                (span.path.base.clone(), target, span.line)
                            })
                    })
                    .collect();
                (Self::resolve_alias_chain(&raw), raw)
            } else {
                Self::build_alias_map(parsed, &func_node, &all_lines)
            };
            // Alias-twin lane: one occurrence-qualified decision, read at registration, at the
            // fallback anchors and at edge emission below (empty for every language not enabled).
            let twin_policy = super::alias_occurrence::TwinPolicy::for_owner(parsed, &func_node, &lvalue_spans, &alias_map, &raw_aliases);
            let occurrence_byte = |byte| if synthetic { byte } else { 0 };
            let mut def_locs_by_occurrence: BTreeMap<
                (AccessPath, usize, usize),
                VarLocation,
            > = BTreeMap::new();
            let mut resolved_def_locs_by_occurrence: BTreeMap<
                (AccessPath, usize, usize),
                VarLocation,
            > = BTreeMap::new();
            let mut param_ref_jobs = Vec::new();
            let mut member_only_params: Vec<(AccessPath, VarLocation)> = Vec::new();
            let mut rd_defs = Vec::new();
            let function_edge_start = edges.len();

            // Register function parameters as Defs at the function start line.
            // Parameters are variable definitions that receive values from callers.
            // Without this, interprocedural data flow edges have no target.
            //
            // Skip parameters that are only used via field access (e.g. `dev.name`)
            // to preserve field isolation — a base-only Def would let taint on
            // `dev.name` leak to unrelated fields like `dev.id`.
            for (param_name, param_start_byte, param_end_byte) in &param_occurrences {
                let path = AccessPath::simple(param_name.clone());
                if !keep_path(&path) || refused_formals.contains(param_name.as_str()) {
                    continue;
                }
                // Skip parameters only used via field access (e.g. `dev.name`)
                // to preserve field isolation.
                let use_kind = parsed.classify_parameter_use(&func_node, param_name);
                if use_kind == crate::ast::ParameterUse::Unused {
                    continue;
                }
                let member_only = use_kind == crate::ast::ParameterUse::MemberOnly;
                let refs = if member_only {
                    BTreeMap::new()
                } else {
                    crate::profile::search_refs(parsed, &member_refs,
                        &func_node,
                        &path,
                        start,
                        *param_start_byte,
                        None,
                        synthetic,
                    )
                };
                let param_decl_line = parsed.line_for_byte(*param_start_byte);

                // Parameter Defs are pinned to the function's `start` line for stable lookup.
                // `cpg/trace.rs` treats the arg→param DataFlow edge itself as the boundary for
                // recursive/self calls, so body locals on the signature line are not classified
                // as parameters.
                let loc = VarLocation {
                    file: file_path.clone(),
                    function: func_name.clone(),
                    function_start_line: start,
                    line: start,
                    path: path.clone(),
                    start_byte: *param_start_byte,
                    end_byte: *param_end_byte,
                    kind: VarAccessKind::Def,
                };
                Self::push_rd_def(&mut rd_defs, &loc, false);
                defs.entry((file_path.clone(), func_name.clone(), start, path.clone()))
                    .or_default()
                    .push(loc.clone());
                if member_only {
                    member_only_params.push((path.clone(), loc.clone()));
                }
                param_ref_jobs.push((path, loc, refs, param_decl_line));
            }

            let pattern_formals = super::pattern_formals::PatternFormal::collect(
                parsed, func_node, file_path, &func_name, start, &refused_formals, &lvalue_spans,
            );
            let pattern_seams: BTreeSet<_> = pattern_formals.iter().filter(|_| !synthetic)
                .map(|formal| formal.def.var_name())
                .filter(|name| parsed.js_ts_seam_binding(&func_node, name))
                .collect();
            let body_bytes = func_node.child_by_field_name("body").map(|body| body.byte_range());
            let body_seam = |path: &AccessPath, at: usize| {
                body_bytes.as_ref().filter(|body| body.contains(&at) && pattern_seams.contains(path.base.as_str()))
                    .map(|body| (body.start, body.end))
            };
            let mut pattern_increment = super::pattern_caps::Increment::default();
            for formal in pattern_formals.iter().filter(|formal| formal.produces_def()) {
                pattern_increment.add_entry(&formal.def, &mut rd_defs, &defs);
            }

            // Find all definitions (L-values) with structured access paths
            for span in &lvalue_spans {
                let loc = VarLocation {
                    file: file_path.clone(),
                    function: func_name.clone(),
                    function_start_line: start,
                    line: span.line,
                    path: span.path.clone(),
                    start_byte: span.start_byte,
                    end_byte: span.end_byte,
                    kind: VarAccessKind::Def,
                };
                if keep_path(&span.path) {
                    Self::push_rd_def(&mut rd_defs, &loc, false);
                    defs.entry((
                        file_path.clone(),
                        func_name.clone(),
                        start,
                        span.path.clone(),
                    ))
                    .or_default()
                    .push(loc.clone());
                    def_locs_by_occurrence
                        .entry((
                            span.path.clone(),
                            span.line,
                            occurrence_byte(span.start_byte),
                        ))
                        .or_insert(loc.clone());
                }

                // Phase 3: If this path's base is aliased, also register a def under
                // the resolved path so edges connect through aliases.
                // For field paths (ptr->field → dev->field): resolves base through alias.
                // For simple paths from destructuring (name → device.name): creates
                // a field-qualified def so taint connects through destructured variables.
                // PR-B D11: in a synthetic pass an alias twin exists only on the
                // line that establishes the alias, to that line's target;
                // re-assigning the alias name elsewhere breaks the alias, it does
                // not write the target (flow-insensitive twins: legacy E11).
                let twin = if header_targets.contains(&span.start_byte) || twin_policy.suppresses_span(span.start_byte) {
                    None
                } else if synthetic {
                    Self::resolve_on_alias_span(
                        &alias_targets_by_byte,
                        &span.path,
                        span.start_byte,
                    )
                } else {
                    Self::resolve_path(&alias_map, &span.path)
                };
                if let Some(resolved) = twin {
                    if resolved != span.path.clone() && keep_path(&span.path) && keep_path(&resolved) {
                        let resolved_loc = VarLocation {
                            file: file_path.clone(),
                            function: func_name.clone(),
                            function_start_line: start,
                            line: span.line,
                            path: resolved.clone(),
                            start_byte: span.start_byte,
                            end_byte: span.end_byte,
                            kind: VarAccessKind::Def,
                        };
                        Self::push_rd_def(&mut rd_defs, &resolved_loc, true);
                        defs.entry((
                            file_path.clone(),
                            func_name.clone(),
                            start,
                            resolved.clone(),
                        ))
                        .or_default()
                        .push(resolved_loc.clone());
                        resolved_def_locs_by_occurrence
                            .entry((resolved, span.line, occurrence_byte(span.start_byte)))
                            .or_insert(resolved_loc);
                    }
                }
            }

            // Register defs for alias-resolved paths that did not surface
            // through lvalue spans. When they do surface, the lvalue loop
            // above already registered the resolved def with the raw span.
            for (alias, _target, alias_line) in &raw_aliases {
                if twin_policy.suppresses_anchor(alias, *alias_line) {
                    continue;
                }
                if lvalue_spans.iter().any(|span| {
                    span.line == *alias_line
                        && span.path.is_simple()
                        && span.path.base == *alias
                }) {
                    continue;
                }
                if let Some(resolved_str) = alias_map.get(alias) {
                    let resolved_ap = AccessPath::from_expr(resolved_str);
                    if resolved_ap.has_fields() && keep_path(&resolved_ap) {
                        let anchor = parsed.line_start_byte(*alias_line);
                        let loc = VarLocation {
                            file: file_path.clone(),
                            function: func_name.clone(),
                            function_start_line: start,
                            line: *alias_line,
                            path: resolved_ap.clone(),
                            start_byte: anchor,
                            end_byte: anchor,
                            kind: VarAccessKind::Def,
                        };
                        debug_assert_eq!(loc.start_byte, loc.end_byte);
                        Self::push_rd_def(&mut rd_defs, &loc, true);
                        defs.entry((
                            file_path.clone(),
                            func_name.clone(),
                            start,
                            resolved_ap.clone(),
                        ))
                        .or_default()
                        .push(loc.clone());
                        resolved_def_locs_by_occurrence
                            .entry((resolved_ap, *alias_line, 0))
                            .or_insert(loc);
                    }
                }
            }

            // R-values: insert real-span occurrences before any line
            // anchors so CPG var-node dedup keeps the real span.
            let mut rvalue_spans =
                parsed.rvalue_identifier_spans_on_lines(&func_node, &all_lines);
            let header_uses = parsed.cpp_template_header_uses(func_node, &mut rvalue_spans);
            rvalue_spans.retain(|span| keep_path(&span.path));
            if synthetic {
                // PR-B D9: new passes never count non-reference
                // positions (keys, attribute/property names) as Uses.
                rvalue_spans.retain(|span| {
                    !parsed.js_ts_span_is_non_reference(span.start_byte, span.end_byte)
                        && !parsed.js_ts_span_is_not_a_read(span.start_byte, span.end_byte)
                        && !parsed.js_ts_span_in_with_body(span.start_byte, span.end_byte)
                        && !refused_occurrence(&span.path, span.start_byte)
                });
            }
            if let Some(trace) = element_trace.as_mut() {
                trace.owner(&func_name, start, &lvalue_spans, &rvalue_spans);
            }
            let mut preferred_use_locs: BTreeMap<(AccessPath, usize), VarLocation> =
                BTreeMap::new();
            for (span, in_definition) in rvalue_spans.iter().map(|span| (span, true))
                .chain(header_uses.iter().map(|span| (span, false))) {
                let use_loc = VarLocation {
                    file: file_path.clone(),
                    function: func_name.clone(),
                    function_start_line: start,
                    line: span.line,
                    path: span.path.clone(),
                    start_byte: span.start_byte,
                    end_byte: span.end_byte,
                    kind: VarAccessKind::Use,
                };
                if in_definition {
                    preferred_use_locs
                        .entry((span.path.clone(), span.line))
                        .or_insert(use_loc.clone());
                }
                uses.entry((
                    file_path.clone(),
                    func_name.clone(),
                    start,
                    span.path.clone(),
                ))
                .or_default()
                .push(use_loc);
            }

            // Reuse the selected endpoint across count, replay and interning.
            let pattern_values = super::pattern_values::Values::new(parsed, func_node);
            if !pattern_formals.is_empty() {
                if let Some(evidence) = evidence.as_deref_mut() {
                    for site in pattern_values.unresolved_sites() {
                        evidence.signature_write_sites.push(([func_node.start_byte(), func_node.end_byte()], site));
                    }
                }
            }
            let pattern_endpoints: Vec<_> = pattern_formals.iter().flat_map(|formal| {
                formal.endpoints(parsed, &func_node, &preferred_use_locs, &pattern_values, synthetic, owner_is_unique)
                    .into_iter().map(move |endpoint| (formal, endpoint))
            }).collect();

            // F1: captured writes inside nested callables contribute to
            // RD kills, but never become emitted Defs or edge sources.
            for span in &nested_write_spans {
                let Some(node) = parsed
                    .tree
                    .root_node()
                    .descendant_for_byte_range(span.start_byte, span.end_byte)
                else {
                    continue;
                };
                let mut matching = rd_defs.iter().enumerate().filter(|(_, d)| {
                    d.path == span.path
                        && !crate::profile::gates::admission_fence(
                            parsed, &node, &func_node, &span.path.base, d.start_byte,
                        )
                });
                let Some((first, _)) = matching.next() else { continue; };
                if span.path.base == "this" && parsed.js_ts_this_rebound_between(&node, &func_node) {
                    continue;
                }
                if pattern_increment.added_rd(first)
                    && matching.all(|(index, _)| pattern_increment.added_rd(index))
                {
                    pattern_increment.add_rd_only(rd_defs.len());
                }
                Self::push_rd_def(
                    &mut rd_defs,
                    &VarLocation {
                        file: file_path.clone(),
                        function: func_name.clone(),
                        function_start_line: start,
                        line: span.line,
                        path: span.path.clone(),
                        start_byte: span.start_byte,
                        end_byte: span.end_byte,
                        kind: VarAccessKind::Def,
                    },
                    false,
                );
            }
            let cfg_index = file_cfg_edge_index.get_or_init(|| {
                crate::profile::file_cfg(&mut profile_owner, file_path, || {
                    let cfg = file_cfg_edges.get_or_init(|| crate::cfg::build_cfg_edges_with_arms(parsed));
                    FileCfgEdgeIndex::new(cfg)
                })
            });
            let mut augmented = (cap.is_some() || !pattern_increment.is_empty()).then(|| {
                crate::cpg::unavailable_before_edges(parsed, &func_node, &rd_defs, cfg_index)
            }).flatten();
            let one_node = augmented.is_none() && !pattern_increment.is_empty()
                && crate::cpg::pattern_one_node_refusal(parsed, &func_node, &rd_defs, cfg_index);
            let census_cap = pattern_increment.census_overflow(parsed, &func_node, &rd_defs, augmented.is_none() && !one_node);
            let legacy_defs = (!pattern_increment.is_empty()).then(|| pattern_increment.legacy_rd(&rd_defs));
            let legacy = legacy_defs.as_ref().filter(|_| augmented.is_some() || one_node || census_cap).and_then(|defs| {
                crate::cpg::unavailable_before_edges(parsed, &func_node, defs, cfg_index)
            });
            let p35_relabel = one_node && legacy_defs.as_ref().is_some_and(|defs| {
                !crate::cpg::pattern_one_node_refusal(parsed, &func_node, defs, cfg_index)
            });
            if p35_relabel {
                augmented = Some(crate::cpg::RdUnavailable::NoCfgEdges);
            }
            let lexical = super::lexical_prune::LexicalFacts::new(parsed, func_node, &lvalue_spans, &rvalue_spans, census, c_census, &c_file_parens);
            let roles = super::js_roles::JsRoles::new(parsed, func_node, synthetic, &js_role_file);
            let signature = super::go_signature_names::GoSignatureNames::new(parsed, func_node);
            let (mut withheld, mut cap_pairs) = (None, Vec::new());
            let census_only = census_cap && legacy.is_none() && !pattern_increment.census_overflow(parsed, &func_node, legacy_defs.as_deref().unwrap_or(&[]), true);
            if !pattern_increment.is_empty() && (census_only || augmented.is_some_and(|reason| reason.is_def_cap())
                && !legacy.is_some_and(|reason| reason.is_def_cap()))
            {
                withheld = Some(CapKind::Definitions);
                if evidence.is_some() {
                    let mut discarded = RdFileStats::default();
                    cap_pairs.extend(pattern_endpoints.iter().enumerate().filter_map(|(index, (formal, selection))| {
                        let path = &selection.loc.path;
                        let line = selection.loc.line;
                        (path.has_fields() || (!lexical.drop_write_only(path, line, &mut discarded)
                            && lexical.keep_def(path, formal.def.start_byte, formal.def.end_byte, line, &mut discarded)))
                            .then_some(index)
                    }));
                }
            }
            let mut use_pattern = withheld.is_none();
            let (mut owner_capped, mut emitted_patterns) = (false, Vec::new());
            let mut relocations = BTreeMap::new();
            let mut legacy_edge_end = edges.len();
            'select_owner: loop {
                let selected_rd = if use_pattern { rd_defs.as_slice() } else { legacy_defs.as_deref().expect("cap comparison prepared legacy definitions") };
                let unavailable = if cap.is_none() { None } else if use_pattern { augmented } else { legacy };
                let comparing = use_pattern && legacy_defs.is_some() && unavailable.is_some();
                let scope = super::scope_prune::ScopeFacts::new(parsed, func_node, selected_rd, &declared_types);
                let order = super::order_prune::OrderFacts::new(parsed, func_node, selected_rd);
                let header = super::go_header_init::HeaderInit::new(parsed, func_node, &order);
                let original_preferred = unavailable.map(|_| preferred_use_locs.clone());
                // Count with the same endpoint and pruning rules. Defer mutations for
                // a prospective augmented owner until its count is accepted.
                for pass in 0..2 {
                    let counting = pass == 0;
                    if counting && unavailable.is_none() { continue; }
                    let register_uses = if comparing { !counting } else { counting || unavailable.is_none() };
                    let mut prune_stats = RdFileStats::default();
                    header.trace_raw(register_uses);
                    if !counting {
                        if let Some(original) = &original_preferred {
                            preferred_use_locs = original.clone();
                        }
                    }
                    let mut candidates = Vec::new();
                    let mut emission = super::fallback_cap::Emission::new(&mut edges, counting);
                    let mut get_use =
                        |path: &AccessPath, ref_line: usize, allow: bool, admitted: (usize, usize), withhold: bool| {
                            if !keep_path(path) {
                                return None;
                            }
                            let preferred = preferred_use_locs.get(&(path.clone(), ref_line));
                            if synthetic {
                                if refused_occurrence(path, admitted.0) {
                                    return None;
                                }
                                // The reference walk has already proved this occurrence's
                                // binding and read role for the current Def.
                                let use_loc = VarLocation {
                                    file: file_path.clone(),
                                    function: func_name.clone(),
                                    function_start_line: start,
                                    line: ref_line,
                                    path: path.clone(),
                                    start_byte: admitted.0,
                                    end_byte: admitted.1,
                                    kind: VarAccessKind::Use,
                                };
                                if register_uses {
                                    uses.entry((file_path.clone(), func_name.clone(), start, path.clone()))
                                        .or_default()
                                        .push(use_loc.clone());
                                }
                                return Some((use_loc, true));
                            }
                            if let Some(existing) = preferred {
                                return Some((existing.clone(), !withhold || existing.start_byte < existing.end_byte));
                            }
                            if !allow {
                                return None;
                            }
                            let anchor = parsed.line_start_byte(ref_line);
                            let use_loc = VarLocation {
                                file: file_path.clone(),
                                function: func_name.clone(),
                                function_start_line: start,
                                line: ref_line,
                                path: path.clone(),
                                start_byte: anchor,
                                end_byte: anchor,
                                kind: VarAccessKind::Use,
                            };
                            debug_assert_eq!(use_loc.start_byte, use_loc.end_byte);
                            // #1310: only a Go declaration is here. The pair is still counted, never published.
                            if withhold { return Some((use_loc, false)); }
                            if register_uses {
                                uses.entry((file_path.clone(), func_name.clone(), start, path.clone()))
                                    .or_default()
                                    .push(use_loc.clone());
                            }
                            preferred_use_locs.insert((path.clone(), ref_line), use_loc.clone());
                            Some((use_loc, true))
                        };

                    // Create edges from param def to all uses in the function body.
                    for (path, loc, refs, param_decl_line) in &param_ref_jobs {
                        for (ref_line, admitted) in refs {
                            let in_signature_line = *ref_line >= start && *ref_line <= *param_decl_line;
                            if lexical.drop_write_only(path, *ref_line, &mut prune_stats) { continue; }
                            if let Some((use_loc, _)) = get_use(path, *ref_line, !in_signature_line, *admitted, false) {
                                if !scope.keep_pair(path, loc.start_byte, loc.end_byte, loc.line, *ref_line, &mut prune_stats) { continue; }
                                if !order.keep_pair(path, loc.start_byte, loc.end_byte, loc.line, *ref_line, &mut prune_stats) { continue; }
                                if !lexical.keep_def_at(path, loc.start_byte, loc.end_byte, *ref_line, &mut prune_stats, Some(&header)) { continue; }
                                emission.admit(roles.keep(path, *ref_line), || FlowEdge {
                                    from: loc.clone(),
                                    to: use_loc,
                                });
                            }
                        }
                    }

                    // Find all uses of each defined variable/path.
                    // Cross-line references remain line-anchored unless a real
                    // rvalue span already exists for the same identity key.
                    for span in &lvalue_spans {
                        let path = &span.path;
                        let def_line = span.line;
                        // R1: every JS/TS Def, including writes, stays in its
                        // binding environment; body vars cannot reach defaults.
                        let def_scope =
                            crate::profile::gates::def_scope(parsed, &func_node, &path.base, span.start_byte);
                        // #761: a parameter-list alias binding's own identifier is no read of it, whatever
                        // row the def is placed on (the def sits on the owner's first line).
                        let refs = crate::profile::search_refs(
                            parsed,
                            &member_refs,
                            &func_node,
                            path,
                            def_line,
                            span.start_byte,
                            def_scope,
                            synthetic
                                || parsed.js_ts_is_param_alias_binding_at(span.start_byte, span.end_byte),
                        );
                        for (ref_line, admitted) in &refs {
                            if *ref_line == def_line
                                || (synthetic
                                    && parsed.js_ts_seam_binding(&func_node, &path.base)
                                    && admitted.0 < span.start_byte)
                            {
                                continue; // Skip self-reference
                            }
                            if lexical.drop_write_only(path, *ref_line, &mut prune_stats) { continue; }
                            let withhold = signature.only_declares(path, span.start_byte, *ref_line);
                            let Some((use_loc, publish)) = get_use(path, *ref_line, true, *admitted, withhold) else {
                                continue;
                            };
                            if scope.raw_signature_outside_scope(path, span.start_byte, *ref_line, &mut prune_stats) { continue; }
                            let (def_start, def_end) = def_locs_by_occurrence
                                .get(&(path.clone(), def_line, occurrence_byte(span.start_byte)))
                                .map_or((span.start_byte, span.end_byte), |loc| (loc.start_byte, loc.end_byte));
                            if !scope.keep_pair(path, def_start, def_end, def_line, *ref_line, &mut prune_stats) { continue; }
                            if !order.keep_pair(path, def_start, def_end, def_line, *ref_line, &mut prune_stats) { continue; }
                            if !lexical.keep_def_at(path, span.start_byte, span.end_byte, *ref_line, &mut prune_stats, Some(&header)) { continue; }
                            prune_stats.dfg_pruned_write_only += usize::from(!publish);
                            emission.admit(roles.keep(path, *ref_line) && publish, || {
                                let def_loc = def_locs_by_occurrence
                                    .get(&(path.clone(), def_line, occurrence_byte(span.start_byte)))
                                    .cloned()
                                    .unwrap_or_else(|| VarLocation {
                                        file: file_path.clone(),
                                        function: func_name.clone(),
                                        function_start_line: start,
                                        line: def_line,
                                        path: path.clone(),
                                        start_byte: span.start_byte,
                                        end_byte: span.end_byte,
                                        kind: VarAccessKind::Def,
                                    });
                                if use_pattern {
                                    super::pattern_seam::record_relocation(
                                        parsed, func_node, &member_refs, &def_loc, &use_loc, span.start_byte,
                                        body_seam(path, span.start_byte), &refused_occurrence, &mut relocations,
                                    );
                                }
                                FlowEdge { from: def_loc, to: use_loc }
                            });
                        }

                        // Phase 3: Also create edges for the alias-resolved path.
                        let twin = if header_targets.contains(&span.start_byte) || twin_policy.suppresses_span(span.start_byte) {
                            None
                        } else if synthetic {
                            Self::resolve_on_alias_span(&alias_targets_by_byte, path, span.start_byte)
                        } else {
                            Self::resolve_path(&alias_map, path)
                        };
                        if let Some(resolved) = twin {
                            if resolved != *path {
                                let resolved_refs = crate::profile::search_refs(
                                    parsed,
                                    &member_refs,
                                    &func_node,
                                    &resolved,
                                    def_line,
                                    span.start_byte,
                                    crate::profile::gates::def_scope(
                                        parsed,
                                        &func_node,
                                        &resolved.base,
                                        span.start_byte,
                                    ),
                                    synthetic,
                                );
                                for (ref_line, admitted) in &resolved_refs {
                                    if *ref_line == def_line {
                                        continue;
                                    }
                                    if lexical.drop_write_only(&resolved, *ref_line, &mut prune_stats) { continue; }
                                    let withhold = signature.only_declares(&resolved, span.start_byte, *ref_line);
                                    let Some((use_loc, publish)) = get_use(&resolved, *ref_line, true, *admitted, withhold) else {
                                        continue;
                                    };
                                    // Keep RHS reads and their legacy anchors, but a Go
                                    // blank write cannot define its alias target.
                                    if !keep_path(path) { continue; }
                                    if !lexical.keep_def_at(&resolved, span.start_byte, span.end_byte, *ref_line, &mut prune_stats, Some(&header)) { continue; }
                                    prune_stats.dfg_pruned_write_only += usize::from(!publish);
                                    emission.admit(roles.keep(&resolved, *ref_line) && publish, || {
                                        let def_loc = resolved_def_locs_by_occurrence
                                            .get(&(resolved.clone(), def_line, occurrence_byte(span.start_byte)))
                                            .cloned()
                                            .unwrap_or_else(|| VarLocation {
                                                file: file_path.clone(),
                                                function: func_name.clone(),
                                                function_start_line: start,
                                                line: def_line,
                                                path: resolved.clone(),
                                                start_byte: span.start_byte,
                                                end_byte: span.end_byte,
                                                kind: VarAccessKind::Def,
                                            });
                                        if use_pattern {
                                            super::pattern_seam::record_relocation(
                                                parsed, func_node, &member_refs, &def_loc, &use_loc, span.start_byte,
                                                body_seam(&resolved, span.start_byte), &refused_occurrence, &mut relocations,
                                            );
                                        }
                                        FlowEdge { from: def_loc, to: use_loc }
                                    });
                                }
                            }
                        }
                    }

                    drop(get_use);
                    // PR-C: projection edges Def(p) -> Use(p.<path>) for
                    // member-only formals. Never between two different field
                    // paths. One body walk per formal collects the admitted read
                    // occurrences and the binding-proved member writes; a write to
                    // a prefix of a path, to the path, or below it suppresses it
                    // (narrow choice, flow-insensitive). Every Use is built at the
                    // exact admitted span, for named and synthetic owners alike.
                    for (base_path, base_loc) in &member_only_params {
                        let facts = parsed.formal_member_facts(&func_node, &base_path.base, base_loc.start_byte);
                        for field_path in &facts.outermost {
                            if facts.is_killed(field_path) {
                                continue;
                            }
                            let Some(occurrences) = facts.reads.get(field_path) else {
                                continue;
                            };
                            for (ref_line, (start_byte, end_byte)) in occurrences {
                                let use_loc = VarLocation {
                                    file: file_path.clone(),
                                    function: func_name.clone(),
                                    function_start_line: start,
                                    line: *ref_line,
                                    path: field_path.clone(),
                                    start_byte: *start_byte,
                                    end_byte: *end_byte,
                                    kind: VarAccessKind::Use,
                                };
                                if register_uses {
                                    uses.entry((
                                        file_path.clone(),
                                        func_name.clone(),
                                        start,
                                        field_path.clone(),
                                    ))
                                    .or_default()
                                    .push(use_loc.clone());
                                }
                                emission.push(|| FlowEdge {
                                    from: base_loc.clone(),
                                    to: use_loc,
                                });
                            }
                        }
                    }

                    if !counting {
                        legacy_edge_end = emission.end();
                    }
                    // Preserve the Uses already chosen for legacy edges before adding exact
                    // pattern endpoints of the same owner, line and path.
                    let active_patterns = if use_pattern { pattern_endpoints.as_slice() } else { &[] };
                    for (index, (formal, selected)) in active_patterns.iter().enumerate() {
                        let def = &formal.def;
                        let endpoint = &selected.loc;
                        let path = &endpoint.path;
                        let line = endpoint.line;
                        if !path.has_fields() && lexical.drop_write_only(path, line, &mut prune_stats) {
                            continue;
                        }
                        if register_uses {
                            uses.entry((file_path.clone(), func_name.clone(), start, path.clone()))
                                .or_default().push(endpoint.clone());
                        }
                        if !path.has_fields() && !lexical.keep_def(path, def.start_byte, def.end_byte, line, &mut prune_stats) {
                            selected.refuse(Refusal::Replaced);
                            continue;
                        }
                        emission.push(|| FlowEdge { from: def.clone(), to: endpoint.clone() });
                        if !counting {
                            emitted_patterns.push(index);
                        } else if evidence.is_some() {
                            candidates.push(index);
                        }
                    }

                    if register_uses {
                        rd_function_stats.merge(prune_stats);
                    }
                    if counting && emission.exceeds_cap(cap.unwrap()) {
                        if comparing {
                            withheld = Some(CapKind::Pairs);
                            cap_pairs = candidates;
                            use_pattern = false;
                            preferred_use_locs = original_preferred.expect("fallback count snapshots preferred Uses");
                            continue 'select_owner;
                        }
                        let reason = unavailable.unwrap();
                        if reason.is_def_cap() || reason.is_line_cap() {
                            rd_function_stats.record_over_cap(func_name.clone(), start);
                        } else {
                            rd_function_stats.record_without_cfg(func_name.clone(), start);
                        }
                        rd_function_stats.record_fallback_capped(func_name.clone(), start, func_node.start_byte(), emission.count());
                        crate::cpg::record_go_recall_skip(parsed, func_node, selected_rd, reason, &mut rd_function_stats);
                        if let Some(t) = element_trace.as_mut() { t.rd(parsed, &func_node, selected_rd, &[], Some((reason, true))); }
                        owner_capped = true;
                        break 'select_owner;
                    }
                }
                break;
            }
            if use_pattern {
                pattern_increment.commit(&mut defs);
            }
            if let Some(evidence) = evidence.as_deref_mut() {
                if let Some(kind) = withheld {
                    pattern_increment.report_withheld(func_node, kind, &pattern_endpoints, &cap_pairs, owner_capped, evidence);
                }
                if owner_capped {
                    super::pattern_formals::finish_owner_evidence(&pattern_formals, func_node, evidence);
                }
            }
            if owner_capped {
                continue 'functions;
            }
            let rd_defs = if use_pattern { rd_defs.as_slice() } else { legacy_defs.as_deref().expect("cap comparison prepared legacy definitions") };
            // Classify the legacy edges with their original definitions and endpoints. A new
            // definition must not enroll old edges in a different census or alias analysis.
            // The one-node admission exception (p35) still takes the augmented owner's label.
            let legacy_edges = &edges[function_edge_start..legacy_edge_end];
            let preserve_legacy = use_pattern && legacy_defs.is_some() && !p35_relabel;
            let signature_pairs: BTreeSet<_> = emitted_patterns.iter().filter_map(|&index| {
                let (formal, selected) = &pattern_endpoints[index];
                selected.signature.then(|| ExactFlowEdge::from_refs(&formal.def, &selected.loc))
            }).collect();
            let mut body_pairs = Vec::new();
            let function_edges = if preserve_legacy {
                legacy_edges
            } else if signature_pairs.is_empty() {
                &edges[function_edge_start..]
            } else {
                body_pairs.extend(edges[function_edge_start..].iter().filter(|edge| {
                    !signature_pairs.contains(&ExactFlowEdge::from_legacy(edge))
                }).cloned());
                &body_pairs
            };
            let exact_candidates = Self::exact_read_candidates(
                parsed,
                &func_node,
                owner_is_unique,
                &param_occurrences,
                &raw_aliases,
                &lvalue_spans,
                &rvalue_spans,
                function_edges,
            );
            crate::profile::Owner::reaching(&mut profile_owner, rd_defs.len(), lvalue_spans.len());
            let pattern_body_labels = if preserve_legacy {
                super::pattern_labels::body_labels(
                    parsed, &func_node, rd_defs, cfg_index, &pattern_endpoints, &emitted_patterns, js_cfg_trace.as_mut(),
                )
            } else {
                BTreeMap::new()
            };
            let label_defs = if preserve_legacy {
                legacy_defs.as_deref().expect("legacy classification prepared definitions")
            } else {
                rd_defs
            };
            let outcome = reaching_definitions_with_exact(
                parsed, &func_node, label_defs, function_edges, &exact_candidates, cfg_index,
            );
            if let Some(trace) = &mut js_cfg_trace {
                trace.capture(parsed, func_node, function_edges, &exact_candidates, &outcome);
            }
            match outcome {
                RdOutcome::Available(result) => {
                    if let Some(t) = element_trace.as_mut() { t.rd(parsed, &func_node, &rd_defs, function_edges, None); }
                    if super::owner_labels::reference_paths() {
                        #[cfg(test)]
                        Self::store_supplemental_exact_frozen(
                            &mut exact_labels,
                            function_edges,
                            &result.labels,
                            result.exact_labels,
                        );
                        for (key, label) in result.labels {
                            Self::insert_label(&mut labels, key, label);
                        }
                    } else {
                        Self::store_supplemental_exact(
                            &mut exact_labels,
                            function_edges,
                            &result.labels,
                            result.exact_labels,
                        );
                        Self::merge_owner_labels(&mut labels, result.labels, owner_is_unique);
                    }
                    // Task 5 owns loop-carried telemetry. Consume the
                    // classified set here without changing edge shape.
                    drop(result.loop_carried_edges);
                    if let Some(recall) = result.recall {
                        recall.emit(&mut uses, &mut edges, &mut labels, &mut rd_function_stats, func_node, &func_name);
                    }
                }
                RdOutcome::Unavailable(reason) => {
                    if let Some(t) = element_trace.as_mut() { t.rd(parsed, &func_node, &rd_defs, function_edges, Some((reason, false))); }
                    Self::record_unavailable_owner(
                        parsed, func_node, &func_name, start, label_defs, function_edges,
                        &exact_candidates, reason, owner_is_unique, &mut labels, &mut exact_labels,
                        &mut rd_function_stats,
                    )
                }
            }
            super::pattern_seam::apply_relocations(
                &mut edges[function_edge_start..legacy_edge_end], &mut uses, relocations,
            );
            super::pattern_labels::store_body_labels(
                &mut edges, legacy_edge_end, &mut labels, &mut exact_labels, &pattern_body_labels,
            );
            let signature_label = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
            for &index in &emitted_patterns {
                let (formal, selected) = &pattern_endpoints[index];
                if selected.signature {
                    labels.entry((formal.def.clone(), selected.loc.clone())).or_insert(signature_label);
                    let pair = ExactFlowEdge::from_refs(&formal.def, &selected.loc);
                    exact_labels.insert(pair, signature_label);
                }
            }
            if let Some(evidence) = evidence.as_deref_mut() {
                for index in emitted_patterns {
                    let (formal, selected) = &pattern_endpoints[index];
                    let pair = (formal.def.clone(), selected.loc.clone());
                    let label = if selected.signature { signature_label } else {
                        pattern_body_labels.get(&pair).or_else(|| labels.get(&pair)).copied().unwrap_or(signature_label)
                    };
                    selected.credit(formal, func_node, evidence, label);
                }
                super::pattern_formals::finish_owner_evidence(&pattern_formals, func_node, evidence);
            }
            if parsed.language == crate::languages::Language::Python && owner_is_unique {
                rd_function_stats.dfg_pruned_order += python_order.prune(
                    parsed, func_node, &mut edges, function_edge_start, &defs, &mut labels,
                );
            }
            if parsed.language.is_js_family() && owner_is_unique {
                rd_function_stats.dfg_pruned_order += js_order.prune(
                    parsed, func_node, &mut edges, function_edge_start, &defs, &mut labels,
                );
            }
        }

        if let Some(trace) = element_trace {
            trace.finish(file_path, parsed, ElementFinal { defs: &defs, uses: &uses, edges: &mut edges, labels: &mut labels, exact: &exact_labels, stats: &mut rd_function_stats });
        }
        if let Some(trace) = js_cfg_trace {
            trace.finish(parsed, &edges, &labels, &exact_labels);
        }
        FileRefs {
            file_path: file_path.clone(),
            defs,
            uses,
            edges,
            labels,
            exact_labels,
            rd_function_stats,
        }
    }
}
