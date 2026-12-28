//! The taint slice entry point.

use crate::algorithms::taint::attribution::{EmissionAttribution, LicenseRoute, Recorder};
use crate::algorithms::taint::cleansing::{
    apply_cleansers, cleansed_structured_sink_call_ranges, flow_path_cleansed_for_sink,
    node_in_ranges, source_line_cleansed_for_sink, structured_sink_line_cleansed_for_path,
    SinkWalk,
};
use crate::algorithms::taint::diff_dependence::{self, DiffTouch};
use crate::algorithms::taint::exit_paths::ExitPaths;
use crate::algorithms::taint::flat::{
    detect_format_string_wrappers, detect_ipc_sources, detect_unquoted_expansions, SINK_PATTERNS,
};
use crate::algorithms::taint::go::sinks::{
    find_sink_with_inline_framework_source, go_sink_outcome,
};
use crate::algorithms::taint::js_ts::sink_index::JsSinkIndex;
use crate::algorithms::taint::js_ts::sinks::js_ts_flat_sink_identifier_has_tainted_request_source;
use crate::algorithms::taint::js_ts::source_access::{
    js_ts_framework_source_access_ranges_by_line, js_ts_request_source_identifier,
};
use crate::algorithms::taint::js_ts::source_ranges::js_ts_framework_source_target_ranges_by_line;
use crate::algorithms::taint::python::sinks::python_sink_with_inline_flask_source;
use crate::algorithms::taint::report::{
    build_taint_chain_diagram, keep_best_evidence, source_line_text,
};
use crate::algorithms::taint::seeds::{
    detect_framework_sources, synthesize_exit_seed_paths, synthesize_target_seed_paths,
};
use crate::algorithms::taint::sink_match::{structured_sink_outcome, SinkMatchOutcome};
#[cfg(test)]
use crate::algorithms::taint::sink_rules::old_visits;
use crate::algorithms::taint::sink_rules::NameSinks;
use crate::algorithms::taint::source_scope::admission::RunScope;
use crate::algorithms::taint::stages::{self, Stage, TargetSeedHops};
use crate::algorithms::taint::{matches_sink, TaintConfig, TaintSeed};
use crate::algorithms::taint_sinks;
use anyhow::Result;
use prism::ast::tree_helpers::is_js_ts_language;
use prism::cpg::{CpgContext, ExitWalk};
use prism::data_flow::FlowPath;
use prism::diff::{DiffBlock, DiffInput, ModifyType};
use prism::finding_confidence::EvidencePath;
use prism::languages::Language;
use prism::slice::{SliceFinding, SliceResult, SlicingAlgorithm};
use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod cache_tests;
mod js_path_line;

use js_path_line::JsPathLine;

pub fn slice(
    ctx: &CpgContext,
    diff: &DiffInput,
    taint_config: &TaintConfig,
) -> Result<SliceResult> {
    slice_scoped_impl(ctx, diff, taint_config, None, RunScope::default())
}

/// The taint run under a source scope (#602 S3a.1s). With `RunScope::default()` every
/// loaded file may start roots, which is the legacy behavior byte for byte.
pub(super) fn slice_scoped_impl(
    ctx: &CpgContext,
    diff: &DiffInput,
    taint_config: &TaintConfig,
    trace: Option<&mut super::trace::TaintTrace>,
    scope: RunScope<'_>,
) -> Result<SliceResult> {
    slice_attributed_impl(ctx, diff, taint_config, trace, scope, None)
}

/// The scoped run with an optional review-private emission sidecar (#602 S4d1). The sidecar
/// records decisions the run makes anyway; it never changes a result. `None` records nothing.
pub(super) fn slice_attributed_impl(
    ctx: &CpgContext,
    diff: &DiffInput,
    taint_config: &TaintConfig,
    trace: Option<&mut super::trace::TaintTrace>,
    scope: RunScope<'_>,
    emission: Option<&mut EmissionAttribution>,
) -> Result<SliceResult> {
    let mut rec = Recorder::new(emission);
    let mut result = SliceResult::new(SlicingAlgorithm::Taint);

    // Collect taint sources. Line-scoped seeds preserve existing behavior;
    // target-scoped seeds are used by framework handler parameters.
    let mut taint_seeds: Vec<TaintSeed> = taint_config
        .sources
        .iter()
        .filter(|(file, _)| scope.admits_source_file(ctx.files, file))
        .map(|(file, line)| TaintSeed::line(file.clone(), *line))
        .collect();

    if taint_config.taint_from_diff {
        for diff_info in &diff.files {
            // Files prism cannot parse (e.g. Cargo.toml, .md) are never keys
            // of `ctx.files`, so they can never be traced; seeding them only
            // produces an untraceable `taint_source` finding (P1 Change 1).
            if !ctx.files.contains_key(&diff_info.file_path) {
                continue;
            }
            if !scope.admits_source_file(ctx.files, &diff_info.file_path) {
                continue;
            }
            for &line in &diff_info.diff_lines {
                taint_seeds.push(TaintSeed::line(diff_info.file_path.clone(), line));
            }
        }
    }

    // Add GLib/D-Bus IPC accessor lines as explicit taint sources.
    // This enables tracing confused-deputy paths where user-controlled IPC data
    // (e.g. from `g_hash_table_lookup(settings->data, "usercert")`) flows into
    // a privileged sink (e.g. `BUILD_FROM_FILE`) that runs as root.
    // These are additional sources that extend (not replace) diff-line sources.
    // The scope filters the discovered lines before BOTH the seeds and the fallback set.
    let ipc_sources: Vec<(String, usize)> = detect_ipc_sources(ctx, diff)
        .into_iter()
        .filter(|(file, _)| scope.admits_source_file(ctx.files, file))
        .collect();
    for ipc_src in &ipc_sources {
        taint_seeds.push(TaintSeed::line(ipc_src.0.clone(), ipc_src.1));
    }
    let ipc_source_set: BTreeSet<(String, usize)> = ipc_sources.into_iter().collect();

    // Add framework-aware taint sources (Phase 1 Go: net/http, gin, gorilla/mux).
    // For each Go file with a detected framework, every call to a framework
    // SourcePattern (`c.Query`, `r.URL.Query`, `mux.Vars`, …) is a taint source.
    // These extend (not replace) diff-line and IPC sources.
    // `framework_sources` stays the FULL fact list: a context file keeps its source
    // recognition (suppression sets and range maps below read it), and only the
    // admitted subset in `framework_seeds` starts roots.
    let framework_sources: Vec<TaintSeed> = detect_framework_sources(ctx);
    let framework_seeds: Vec<TaintSeed> = framework_sources
        .iter()
        .filter(|seed| scope.admits_source_file(ctx.files, &seed.file))
        .cloned()
        .collect();
    for fw_src in &framework_seeds {
        taint_seeds.push(fw_src.clone());
    }
    taint_seeds.sort();
    taint_seeds.dedup();
    let taint_sources: Vec<(String, usize)> = taint_seeds
        .iter()
        .filter(|s| s.target.is_none())
        .map(|s| (s.file.clone(), s.line))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    // Lines whose identifiers are recognized framework SOURCE calls or JS/TS
    // request-data accesses (e.g. `r.URL.Query()`, `c.Query()`,
    // `req.query.term`). These overlap textually with the cross-language flat
    // sink registry — `Query` is in SINK_PATTERNS as a generic `sql.Query`
    // substring matcher — so without this set, a tainted source line would
    // double-fire as a sink. Used during sink evaluation to suppress flat
    // substring matches on lines positively identified as sources; structured
    // sink checks still run for true source==sink lines.
    let framework_source_set: BTreeSet<(String, usize)> = framework_sources
        .iter()
        .filter(|s| {
            s.target.is_none()
                || ctx
                    .files
                    .get(&s.file)
                    .is_some_and(|parsed| is_js_ts_language(parsed.language))
        })
        .map(|s| (s.file.clone(), s.line))
        .collect();
    let framework_source_target_ranges =
        js_ts_framework_source_target_ranges_by_line(ctx.files, &framework_sources);
    let framework_source_access_ranges =
        js_ts_framework_source_access_ranges_by_line(ctx.files, &framework_source_set);

    // Forward propagation from each source (CFG-constrained when available).
    // An optional crossing ceiling applies the context-entry policy (#602 S3b-R).
    let policy = scope.crossing();
    // Beside it the walks with the steps that the graph lacks (#1131, #1137).
    let mut exits = ExitPaths::default();
    let (mut paths, flow_evidence) = if taint_config.return_flow {
        ctx.taint_forward_cfg_with_return_flow_labeled(&taint_sources, policy)
    } else {
        ctx.taint_forward_cfg_labeled_adding(&taint_sources, policy, exits.taken_in(scope))
    };
    let walked = paths.len();
    let mut added = TargetSeedHops::default();
    if let Some(trace) = trace {
        let sources = super::trace::CaptureSources {
            ipc: &ipc_source_set,
            framework: &framework_seeds,
            scope,
            added: &mut added,
        };
        *trace =
            super::trace::capture(ctx, diff, taint_config, sources, &mut paths, &flow_evidence);
    } else {
        synthesize_target_seed_paths(&framework_seeds, ctx, &mut paths, &mut added, scope);
    }
    let mut constructors = Vec::new();
    synthesize_exit_seed_paths(
        &framework_seeds,
        ctx,
        exits.taken_in(scope),
        &mut constructors,
        scope,
    );
    exits.leave_inline(&taint_sources, ctx.files);
    #[cfg(test)]
    super::exit_paths::tests::without_a_walk(&mut exits);

    // Sanitizer propagation hook (spec §3.6): for each path, walk the function
    // body containing its source and mark `cleansed_for` for any cleanser whose
    // call_path occurs there (with paired_check satisfied if required). This
    // happens after path construction but before sink evaluation so the
    // suppression check below can consult the cleansed-for set.
    for path in paths
        .iter_mut()
        .chain(exits.paths.iter_mut().flatten())
        .chain(&mut constructors)
    {
        apply_cleansers(path, ctx.files);
    }

    // Detect variadic wrapper functions and add them as dynamic sinks
    let wrapper_sinks = detect_format_string_wrappers(ctx.files);

    // Collect all tainted lines and identify sinks
    #[cfg(test)]
    old_visits::replace_fixture_paths(&mut paths);
    // `paths[..added_from]` are the paths without the cross-line hops of wrapped assignments.
    let mut go_returns = stages::take_go_returns(&mut paths, walked, &flow_evidence);
    let walked = walked - go_returns.len();
    let walked_end = walked.min(paths.len());
    let (walked_paths, seed_paths) = paths.split_at_mut(walked_end);
    if flow_evidence.values().any(|path| path.constructor) {
        constructors.extend(stages::take_constructors(walked_paths, |edge| {
            flow_evidence
                .get(&(edge.from.clone(), edge.to.clone()))
                .is_some_and(|path| path.constructor)
        }));
    }
    if !added.constructors.is_empty() {
        constructors.extend(stages::take_constructors(seed_paths, |edge| {
            added
                .constructors
                .contains(&(edge.from.clone(), edge.to.clone()))
        }));
    }
    let added_from = stages::split(&mut paths, walked, &flow_evidence, &added.wrapped);
    // Behind them stand those of each walk with more steps, a stage each.
    let mut starts = vec![0, added_from];
    for more in &mut exits.paths {
        starts.push(paths.len());
        paths.append(more);
    }
    let go_return_stage = starts.len();
    starts.push(paths.len());
    paths.append(&mut go_returns);
    starts.push(paths.len());
    let constructor_stage = starts.len() - 1;
    paths.append(&mut constructors);
    starts.push(paths.len());
    let stage_of = |at: usize| starts.partition_point(|start| *start <= at) - 1;
    let mut stages = [(); 6].map(|_| Stage::default());
    for (at, path) in paths.iter().enumerate() {
        let index = stage_of(at);
        let stage = &mut stages[index];
        if let Some(from) = path.edges.first().map(|edge| &edge.from) {
            stage
                .source_spans
                .entry((from.file.clone(), from.line))
                .or_default()
                .insert((from.start_byte, from.end_byte));
        }
        for edge in &path.edges {
            let evidence = stages::evidence_of(
                &flow_evidence,
                edge,
                at >= added_from,
                index == go_return_stage,
                index == constructor_stage,
            );
            keep_best_evidence(
                &mut stage.evidence_by_lines,
                (
                    edge.from.file.clone(),
                    edge.from.line,
                    edge.to.file.clone(),
                    edge.to.line,
                ),
                evidence,
            );
        }
    }
    let mut all_tainted: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    // Flat built-in sinks are decided by `taint_sinks` (call position and
    // receiver, #622 S1); caller-supplied and wrapper sinks keep name matching.
    let sink_classifier = taint_sinks::SinkClassifier::default();
    let names = NameSinks::new(&taint_config.extra_sinks, &wrapper_sinks);
    let extra_sinks: Vec<&str> = names.admission_patterns().collect();
    let mut js_indexes = BTreeMap::new();
    let mut js_flat_lines = BTreeMap::new();
    let mut js_bindings = BTreeMap::new();
    let js_index = |parsed| {
        #[cfg(test)]
        if let Some(count) = scope.js_sink_collections {
            count.set(count.get() + 1);
        }
        JsSinkIndex::new(parsed)
    };

    for (at, path) in paths.iter().enumerate() {
        let index = stage_of(at);
        let stage = &mut stages[index];
        let go_return = index == go_return_stage;
        let steps = match index {
            2 => Some(ExitWalk::Try),
            3 => Some(ExitWalk::All),
            _ => None,
        };
        let walk = SinkWalk {
            cpg: &ctx.cpg,
            steps,
        };
        // Argument taint and cleansing read this path and its stage's walk.
        let mut js_path_lines = BTreeMap::new();
        for edge in &path.edges {
            let to = (edge.to.file.clone(), edge.to.line);
            let constructor = index == constructor_stage;
            if !constructor && !exits.may_judge(&to, steps) {
                continue;
            }
            all_tainted
                .entry(edge.from.file.clone())
                .or_default()
                .insert(edge.from.line);
            all_tainted
                .entry(edge.to.file.clone())
                .or_default()
                .insert(edge.to.line);

            // Check if the target location involves a sink
            if let Some(parsed) = ctx.files.get(&edge.to.file) {
                // Consult the structured Go sink registry. Three outcomes:
                // - `Match(p)`: structured sink fires (modulo cleanser
                //   suppression by category).
                // - `SemanticallyExcluded`: a structured pattern's call_path
                //   matched but did not fire on this path. This outcome is NOT
                //   used to suppress every flat-pattern catch-all on the line —
                //   see PR #73 review feedback (P1: unmodeled shells; P2:
                //   unrelated same-line sinks). Cleanser suppression below is
                //   scoped to identifiers inside the cleansed structured call.
                // - `NoMatch`: no structured opinion; flat-pattern catch-all
                //   runs normally.
                //
                // Path-aware cleanser suppression (spec §3.7): if `Match(p)` and
                // the path is cleansed for `p.category`, suppress the structured
                // finding and flat identifiers inside that structured call. Do
                // not suppress unrelated flat sinks that share the same line.
                let js = is_js_ts_language(parsed.language).then(|| {
                    &*js_indexes
                        .entry(edge.to.file.as_str())
                        .or_insert_with(|| js_index(parsed))
                });
                let line = edge.to.line;
                let js_match = js.filter(|index| index.has_site(line)).map(|index| {
                    let found = js_path_lines
                        .entry((edge.to.file.as_str(), line))
                        .or_insert_with(|| JsPathLine::new(index, walk, line, path));
                    (index, &*found)
                });
                #[cfg(test)]
                old_visits::begin_site();
                let outcome = match js {
                    Some(_) => {
                        js_match.map_or(SinkMatchOutcome::NoMatch, |(_, found)| found.outcome)
                    }
                    None => structured_sink_outcome(parsed, line, Some(path)),
                };
                #[cfg(test)]
                let selected = js_match
                    .and_then(|(_, found)| found.selected)
                    .or_else(old_visits::take_selected);

                let other_ranges = LazyCell::new(|| {
                    cleansed_structured_sink_call_ranges(parsed, walk, line, path)
                });
                let ranges = || -> &[(usize, usize)] {
                    match js {
                        Some(_) => js_match.map_or(&[], |(index, found)| {
                            found
                                .safe_ranges
                                .get_or_init(|| index.safe_ranges(walk, line, path))
                        }),
                        None => &other_ranges,
                    }
                };
                let structured_suppressed_by_cleanser = match outcome {
                    SinkMatchOutcome::Match(p) => match js_match {
                        Some((_, found)) => found.suppressed,
                        None => structured_sink_line_cleansed_for_path(parsed, walk, path, line, p),
                    },
                    _ => false,
                };
                // A match takes the tainted value, whether it is silenced below or not.
                if !go_return && !constructor && matches!(outcome, SinkMatchOutcome::Match(_)) {
                    exits.judge(&to, steps);
                }

                // Suppress flat substring matches on lines that are recognized
                // framework SOURCE calls — e.g., `Query` would otherwise fire
                // as a flat sink on `r.URL.Query()` even though that's the
                // source, not a sink. Structured Go sinks (which we know are
                // sinks, not sources) are not affected by this filter.
                let is_framework_source_line =
                    framework_source_set.contains(&(edge.to.file.clone(), edge.to.line));
                let framework_source_access_ranges =
                    framework_source_access_ranges.get(&(edge.to.file.clone(), edge.to.line));
                let framework_source_target_ranges =
                    framework_source_target_ranges.get(&(edge.to.file.clone(), edge.to.line));
                let is_js_ts_framework_source_line =
                    is_framework_source_line && is_js_ts_language(parsed.language);
                // Flat candidacy reads syntax, bindings and the configured names.
                // Request-source and cleanser filters below still read the current path.
                let is_flat_candidate = |id, text| {
                    sink_classifier
                        .classify(&edge.to.file, parsed, id, text, SINK_PATTERNS)
                        .is_some()
                        || extra_sinks.iter().any(|s| matches_sink(text, s))
                };
                let ids = if js.is_some() {
                    let ids = js_flat_lines
                        .entry((edge.to.file.as_str(), line))
                        .or_insert_with(|| {
                            let mut ids = parsed.identifiers_on_line(line);
                            let bindings = js_bindings
                                .entry(edge.to.file.as_str())
                                .or_insert_with(|| taint_sinks::JsBindingFacts::collect(parsed));
                            ids.retain(|id| {
                                let text = parsed.node_text(id);
                                bindings.classify(parsed, *id, text).is_some()
                                    || extra_sinks.iter().any(|s| matches_sink(text, s))
                            });
                            ids
                        });
                    Cow::Borrowed(ids.as_slice())
                } else {
                    Cow::Owned(parsed.identifiers_on_line(line))
                };
                for id in &*ids {
                    let text = parsed.node_text(id);
                    if is_framework_source_line
                        && (!is_js_ts_language(parsed.language)
                            || js_ts_request_source_identifier(text)
                            || framework_source_target_ranges
                                .is_some_and(|ranges| node_in_ranges(id, ranges))
                            || framework_source_access_ranges
                                .is_some_and(|ranges| node_in_ranges(id, ranges)))
                    {
                        continue;
                    }
                    if js.is_none() && !is_flat_candidate(*id, text) {
                        continue;
                    }
                    if node_in_ranges(id, ranges()) {
                        continue;
                    }
                    if is_js_ts_framework_source_line
                        && !js_ts_flat_sink_identifier_has_tainted_request_source(
                            parsed,
                            id,
                            path,
                            framework_source_access_ranges
                                .map(|ranges| ranges.as_slice())
                                .unwrap_or(&[]),
                        )
                    {
                        continue;
                    }
                    {
                        #[cfg(test)]
                        old_visits::flat(&sink_classifier, &names, &paths, path, edge, parsed, id);
                        let sink = (edge.to.file.clone(), edge.to.line);
                        if !go_return && !constructor {
                            exits.judge(&sink, steps);
                        }
                        stage.sinks.insert(sink.clone());
                        if let Some(first_edge) = path.edges.first() {
                            stage
                                .sources
                                .entry(sink.clone())
                                .or_default()
                                .insert((first_edge.from.file.clone(), first_edge.from.line));
                        }
                        if let Some(evidence) = stage
                            .evidence_by_lines
                            .get(&(
                                edge.from.file.clone(),
                                edge.from.line,
                                edge.to.file.clone(),
                                edge.to.line,
                            ))
                            .cloned()
                        {
                            keep_best_evidence(&mut stage.evidence, sink, evidence);
                        }
                    }
                }

                // Structured sinks (Go Phase 1 plus Python Phase 2).
                if matches!(outcome, SinkMatchOutcome::Match(_))
                    && !structured_suppressed_by_cleanser
                {
                    #[cfg(test)]
                    old_visits::structured(path, edge, &paths, parsed, selected);
                    let sink = (edge.to.file.clone(), edge.to.line);
                    stage.sinks.insert(sink.clone());
                    if let Some(first_edge) = path.edges.first() {
                        stage
                            .sources
                            .entry(sink.clone())
                            .or_default()
                            .insert((first_edge.from.file.clone(), first_edge.from.line));
                    }
                    if let Some(evidence) = stage
                        .evidence_by_lines
                        .get(&(
                            edge.from.file.clone(),
                            edge.from.line,
                            edge.to.file.clone(),
                            edge.to.line,
                        ))
                        .cloned()
                    {
                        keep_best_evidence(&mut stage.evidence, sink, evidence);
                    }
                }
            }
        }
    }

    let [mut stage, later @ ..] = stages;
    let wrapped = &later[0];
    let mut sink_lines = stage.sinks.clone();
    for (file, parsed) in ctx.files {
        // An inline source=sink finding is not an ordinary seed: filtering seeds
        // alone would still report a context file's own `load(req.body.payload)`.
        if !scope.admits_source_file(ctx.files, file) {
            continue;
        }
        if is_js_ts_language(parsed.language) {
            #[cfg(test)]
            old_visits::begin_site();
            let index = js_indexes
                .entry(file.as_str())
                .or_insert_with(|| js_index(parsed));
            for line in index.inline_yaml_sink_lines() {
                #[cfg(test)]
                old_visits::yaml(parsed, line);
                sink_lines.insert((file.clone(), line));
                stage.inline_source_sinks.insert((file.clone(), line));
            }
        }
    }

    // Source lines themselves are taint-bearing — a structured sink on the
    // exact source line still fires. (E.g., `c.File(c.Param("f"))` — the
    // c.Param source and the c.File sink share a line.)
    //
    // Three branches (see design note §2.3):
    //   1. originating.is_empty() → primary Option::None fallback for pure
    //      source==sink shapes (no FlowEdge connects source to sink because
    //      they share a line and the source result is consumed inline).
    //   2. originating non-empty → per-path Match-and-cleansing combined loop.
    //      Fire iff at least one matching path is uncleansed. Non-matching
    //      paths are skipped — their cleansing state is irrelevant because
    //      per-arg DFG already says they don't fire this sink.
    //   3. originating non-empty + branch 2 found no fire → secondary inline-
    //      source fallback for mixed same-line shapes (the line hosts both a
    //      non-inline source driving the FlowPath AND an inline source==sink
    //      shape that conservative recursion can't recognize).
    for (file, line) in &taint_sources {
        if let Some(parsed) = ctx.files.get(file) {
            if parsed.language == Language::Python {
                #[cfg(test)]
                old_visits::begin_site();
                if let Some(pat) = python_sink_with_inline_flask_source(parsed, *line) {
                    #[cfg(test)]
                    let selected = old_visits::take_selected();
                    let cleansed = source_line_cleansed_for_sink(parsed, &ctx.cpg, *line, pat);
                    if !cleansed {
                        #[cfg(test)]
                        old_visits::flask_inline(parsed, *line, selected);
                        sink_lines.insert((file.clone(), *line));
                        stage.inline_source_sinks.insert((file.clone(), *line));
                    }
                }
                continue;
            }
            if parsed.language != Language::Go {
                continue;
            }
            // Find every path whose source is this (file, line).
            let originating: Vec<&FlowPath> = paths[..added_from]
                .iter()
                .filter(|p| {
                    p.edges
                        .first()
                        .map(|e| e.from.file == *file && e.from.line == *line)
                        .unwrap_or(false)
                })
                .collect();

            if originating.is_empty() {
                // No FlowPath originates — pure source==sink shape (e.g.
                // c.File(c.Param("f"))). Pass None to skip per-arg DFG; the
                // engine falls back to call_path + semantic_check matching.
                // Preserves today's source==sink behavior.
                #[cfg(test)]
                old_visits::begin_site();
                let sink_pat = match go_sink_outcome(parsed, *line, None) {
                    SinkMatchOutcome::Match(p) => p,
                    SinkMatchOutcome::SemanticallyExcluded | SinkMatchOutcome::NoMatch => continue,
                };
                #[cfg(test)]
                let selected = old_visits::take_selected();
                // No FlowPath cleansing applies. Fall back to function-body scan.
                let cleansed = source_line_cleansed_for_sink(parsed, &ctx.cpg, *line, sink_pat);
                if !cleansed {
                    #[cfg(test)]
                    old_visits::go_primary(parsed, *line, selected);
                    sink_lines.insert((file.clone(), *line));
                    // The line matches as a whole: the request read may be no part of the call.
                    let read_in_argument =
                        find_sink_with_inline_framework_source(parsed, *line).is_some();
                    let site = (file.clone(), *line);
                    if read_in_argument {
                        stage.inline_source_sinks.insert(site);
                    } else {
                        stage.unattributed_sinks.insert(site);
                    }
                }
            } else {
                // Per-arg DFG applies. Walk originating paths; for each that
                // Matches, check whether its FlowPath is cleansed for the
                // matched category. Fire iff AT LEAST ONE matching path is
                // not cleansed.
                //
                // Crucially, we ONLY consult cleansing for paths that actually
                // Match (per-arg DFG: relevant args are tainted on this path).
                // A non-matching path's cleansing state is irrelevant — per-arg
                // DFG already says it doesn't fire this sink, so its cleansing-
                // or-not can't move the decision.
                let mut any_matching_uncleansed = false;
                for p in &originating {
                    #[cfg(test)]
                    old_visits::begin_site();
                    if let SinkMatchOutcome::Match(pat) = go_sink_outcome(parsed, *line, Some(p)) {
                        #[cfg(test)]
                        let selected = old_visits::take_selected();
                        if !flow_path_cleansed_for_sink(parsed, &ctx.cpg, p, *line, pat) {
                            #[cfg(test)]
                            old_visits::go_per_path(&paths, p, parsed, *line, selected);
                            any_matching_uncleansed = true;
                            break;
                        }
                    }
                }

                // Secondary inline-source fallback for mixed same-line shapes.
                // The line may host both a non-inline source (driving an
                // originating FlowPath) AND an inline source==sink shape (e.g.
                // `c.File(c.Param("f"))`) that the primary per-arg DFG can't
                // recognize because its conservative recursion only checks
                // identifiers against FlowPath edges, and the inline c.Param
                // call generates no FlowEdge.
                //
                // The helper scans ALL (call, sink_pat) combinations on the
                // line and returns the first sink pattern whose tainted_arg
                // subtree contains an inline framework-source call. This is
                // intentionally NOT routed through go_sink_outcome's first-
                // match-wins aggregation — that would only consider the first
                // matching sink and miss inline shapes when an unrelated
                // structured sink earlier on the line shadows them.
                if !any_matching_uncleansed {
                    #[cfg(test)]
                    old_visits::begin_site();
                    if let Some(pat) = find_sink_with_inline_framework_source(parsed, *line) {
                        #[cfg(test)]
                        let selected = old_visits::take_selected();
                        let cleansed = source_line_cleansed_for_sink(parsed, &ctx.cpg, *line, pat);
                        if !cleansed {
                            #[cfg(test)]
                            old_visits::go_secondary(parsed, *line, selected);
                            any_matching_uncleansed = true;
                        }
                    }
                }

                if any_matching_uncleansed {
                    sink_lines.insert((file.clone(), *line));
                    stage.inline_source_sinks.insert((file.clone(), *line));
                }
                // else: every matching path is cleansed (or no path matches
                // AND no inline source==sink shape was detected). Suppress.
            }
        }
    }

    // The sinks that the first stage does not have, each with the first of the later ones that has it.
    let mut later_sinks: BTreeMap<(String, usize), usize> = BTreeMap::new();
    for (at, own) in later.iter().enumerate() {
        let new = own
            .sinks
            .iter()
            .filter(|line| at + 1 != go_return_stage || !exits.judged(line));
        let new = new.filter(|sink| sink_lines.insert((*sink).clone()));
        later_sinks.extend(new.map(|sink| (sink.clone(), at)));
    }

    // Also check source lines for sinks (taint at source)
    for (file, line) in &taint_sources {
        all_tainted.entry(file.clone()).or_default().insert(*line);
    }

    // Sources whose location was actually selected as the reported origin of
    // an emitted sink finding (P1 Change 2). `taint_source` findings are only
    // emitted for members of this set — built up below as each sink finding's
    // `source_location` is resolved — instead of unconditionally for every
    // seed (most diff-line seeds never reach a sink and are noise).
    let mut sources_with_emitted_sinks: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut evidence_for_sources: BTreeMap<(String, usize), EvidencePath> = BTreeMap::new();
    // By stage: a later one changes no evidence of a source that an earlier one reports.
    let mut evidence_for_later_sources = [(); 5].map(|_| BTreeMap::new());

    // Only a run seeded from the diff asks which flows the diff has a part in (#622).
    let diff_touch = taint_config.taint_from_diff.then(|| {
        DiffTouch::new(
            ctx.files,
            diff,
            &taint_config.deletion_anchors,
            &taint_config.sources,
        )
        .with_callers(&ctx.cpg)
    });
    // Emit findings for each taint sink reached
    for (file, line) in &sink_lines {
        let sink = (file.clone(), *line);
        let of_later = later_sinks.get(&sink).copied();
        let (own, own_paths) = match of_later {
            Some(at) => (&later[at], &paths[starts[at + 1]..starts[at + 2]]),
            None => (&stage, &paths[..added_from]),
        };
        // Find a source that reaches this sink.
        // Prefer a source that the actual FlowPath identified as flowing into this sink.
        // Pick the one nearest to the sink (largest line number that's still <= sink line)
        // to remain consistent with the existing "nearest-in-file" semantics for the
        // reviewer-friendly source description.
        let path_derived_source: Option<(&str, usize)> = own.sources.get(&sink).and_then(|set| {
            set.iter()
                .filter(|(sf, sl)| sf == file && *sl <= *line)
                .max_by_key(|(_, sl)| *sl)
                // #602: no same-file path source -> name a cross-file one.
                .or_else(|| set.iter().find(|(sf, _)| sf != file))
                .map(|(sf, sl)| (sf.as_str(), *sl))
        });

        // Fall back to existing heuristic for sinks added without path linkage
        // (e.g., YAML inline-framework-source sinks, IPC sources).
        // Prefer the nearest IPC source before the sink (user-controlled IPC reads
        // are the semantically interesting starting point for confused-deputy analysis).
        // Then fall back to the nearest diff-line source, then any source in the same file.
        let source_location: Option<(&str, usize)> = path_derived_source.or_else(|| {
            ipc_source_set
                .iter()
                .filter(|(sf, sl)| sf == file && *sl < *line)
                .max_by_key(|(_, sl)| *sl)
                .map(|(sf, sl)| (sf.as_str(), *sl))
                .or_else(|| {
                    taint_sources
                        .iter()
                        .filter(|(sf, sl)| sf == file && *sl < *line)
                        .max_by_key(|(_, sl)| *sl)
                        .map(|(sf, sl)| (sf.as_str(), *sl))
                })
                .or_else(|| {
                    taint_sources
                        .iter()
                        .find(|(sf, _)| sf == file)
                        .map(|(sf, sl)| (sf.as_str(), *sl))
                })
        });
        // Every path-derived source recorded for this sink genuinely reached
        // it via a real FlowPath — including cross-file ones. `path_derived_source`
        // above is filtered to the same file as the sink (a reviewer-friendly
        // "nearest in this file" pick for `source_desc`); it must not gate
        // which sources earn a `taint_source` finding, or a source that
        // reaches a sink in a *different* file (e.g. a cross-file call chain)
        // is silently dropped (P1 review-fix F1). Union in the whole set.
        // A source that only a later stage connects to the sink comes after, with its evidence.
        let at = of_later.unwrap_or(0);
        let later_stages = &later;
        let later = &later_stages[at];
        let first = stage.sources.get(&sink);
        let across = later.sources.get(&sink).into_iter().flatten();
        let across = across.filter(|source| !first.is_some_and(|set| set.contains(source)));
        let first = first.into_iter().flatten().map(|source| (false, source));
        let from_additive = [go_return_stage - 1, constructor_stage - 1]
            .into_iter()
            .filter(|&index| at != index)
            .flat_map(|index| {
                later_stages[index]
                    .sources
                    .get(&sink)
                    .into_iter()
                    .flatten()
                    .map(move |source| (Some(index), source))
            })
            .filter(|(_, source)| {
                !stage
                    .sources
                    .get(&sink)
                    .is_some_and(|set| set.contains(*source))
                    && !later
                        .sources
                        .get(&sink)
                        .is_some_and(|set| set.contains(*source))
            });
        let from_legacy = first
            .chain(across.map(|source| (true, source)))
            .map(|(across, source)| (across.then_some(at), source));
        for (stage_index, (sf, sl)) in from_legacy.chain(from_additive) {
            let (reach, evidence_for_sources) = match stage_index {
                None => (&stage, &mut evidence_for_sources),
                Some(index) => (&later_stages[index], &mut evidence_for_later_sources[index]),
            };
            sources_with_emitted_sinks.insert((sf.clone(), *sl));
            let evidence = reach
                .evidence_by_lines
                .get(&(sf.clone(), *sl, file.clone(), *line))
                .cloned()
                .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
            rec.license((sf.as_str(), *sl), &evidence, LicenseRoute::Path);
            keep_best_evidence(evidence_for_sources, (sf.clone(), *sl), evidence);
        }

        // Record the exact source location chosen for this sink finding:
        // the path-derived source unconditionally if available, otherwise
        // the fallback source only if it is itself a member of
        // `taint_sources` (the ipc/nearest-in-file fallbacks all resolve to
        // members of `taint_sources`, but guard explicitly per spec).
        match path_derived_source {
            Some((sf, sl)) => {
                sources_with_emitted_sinks.insert((sf.to_string(), sl));
            }
            None => {
                if let Some((sf, sl)) = source_location {
                    if taint_sources.iter().any(|(f, l)| f == sf && *l == sl) {
                        sources_with_emitted_sinks.insert((sf.to_string(), sl));
                        let evidence = EvidencePath::unlabeled_for("taint");
                        rec.license((sf, sl), &evidence, LicenseRoute::Fallback);
                        // A sink of a later stage changes no evidence of the first.
                        let kept = match std::ptr::eq(own, &stage) {
                            true => &mut evidence_for_sources,
                            false => &mut evidence_for_later_sources[at],
                        };
                        keep_best_evidence(kept, (sf.to_string(), sl), evidence);
                    }
                }
            }
        }

        // A source read in the sink's own call is on the sink line, whatever else is near.
        let source_location = match path_derived_source {
            None if own.inline_source_sinks.contains(&sink) => Some((file.as_str(), *line)),
            _ => source_location,
        };
        let source_desc = source_location
            .map(|(sf, sl)| {
                if sf == file.as_str() {
                    format!("line {}", sl)
                } else {
                    format!("{}:{}", sf, sl)
                }
            })
            .unwrap_or_else(|| "diff lines".to_string());

        // Build a Chain diagram for this sink finding.
        // If we have an identified source location, use it as the Source node;
        // otherwise fall back to a sink-only diagram (Source == Sink as the taint origin).
        let sink_text = ctx
            .files
            .get(file.as_str())
            .map(|p| source_line_text(&p.source, *line))
            .unwrap_or_default();
        let diagram = if let Some((src_file, src_line)) = source_location {
            let src_text = ctx
                .files
                .get(src_file)
                .map(|p| source_line_text(&p.source, src_line))
                .unwrap_or_default();
            build_taint_chain_diagram(src_file, src_line, &src_text, file, *line, &sink_text, &[])
        } else {
            // No upstream source resolved; emit a single-step chain with sink only.
            // Use the sink as both source and sink nodes to satisfy the Chain contract.
            build_taint_chain_diagram(file, *line, &sink_text, file, *line, &sink_text, &[])
        };

        // #622: a flow the diff has no part in is reported in its own category.
        let preexisting = diff_touch
            .as_ref()
            .filter(|touch| own.preexisting(&sink, touch));
        if let Some(touch) = preexisting {
            let known_sources = own.known_sources(&sink);
            let reached = own_paths
                .iter()
                .flat_map(|path| &path.edges)
                .filter(|edge| {
                    known_sources.contains_key(&(edge.from.file.clone(), edge.from.line))
                })
                .map(|edge| (edge.to.file.as_str(), edge.to.line));
            if touch.touches_function_of(reached) {
                eprintln!(
                    "taint: pre-existing finding at {file}:{line} is shown as a suggestion although the diff touches a function on its forward closure (#1115)"
                );
            }
            let additive_route = [
                ("a wrapped assignment", wrapped),
                ("a class call", &later_stages[constructor_stage - 1]),
            ]
            .into_iter()
            .find(|(_, stage)| stage.touches_a_source(&sink, touch));
            if let Some((route, _)) = additive_route {
                eprintln!(
                    "taint: pre-existing finding at {file}:{line} is shown as a suggestion although {route} connects it to a source the diff touches (#1093)"
                );
            }
        }
        // #636: a sink whose argument shape defuses it is reported at `suggestion`.
        let severity = ctx.files.get(file.as_str()).map_or("warning", |parsed| {
            let is_extra = |t: &str| extra_sinks.iter().any(|s| matches_sink(t, s));
            sink_classifier
                .line_strength(file, parsed, *line, &is_extra)
                .severity()
        });
        let (category, severity, suffix) = match preexisting {
            Some(_) => (
                diff_dependence::CATEGORY,
                diff_dependence::SEVERITY,
                diff_dependence::SUFFIX,
            ),
            None => ("taint_sink", severity, ""),
        };
        let mut finding = SliceFinding {
            algorithm: "taint".to_string(),
            file: file.clone(),
            line: *line,
            severity: severity.to_string(),
            description: format!(
                "tainted value from {} reaches sink at line {}{}",
                source_desc, line, suffix
            ),
            function_name: None,
            related_lines: taint_sources
                .iter()
                .filter(|(sf, _)| sf == file)
                .map(|(_, sl)| *sl)
                .collect(),
            related_files: vec![],
            category: Some(category.to_string()),
            parse_quality: None,
            diagrams: vec![],
            rules: Vec::new(),
        };
        finding.diagrams.push(diagram);
        let finding_evidence = source_location
            .and_then(|(source_file, source_line)| {
                own.evidence_by_lines.get(&(
                    source_file.to_string(),
                    source_line,
                    file.clone(),
                    *line,
                ))
            })
            .or_else(|| own.evidence.get(&sink))
            .cloned()
            .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
        let at = (file.as_str(), *line);
        rec.sink(result.findings.len(), category, at, source_location);
        result.findings.push(finding);
        result.evidence.push(Some(finding_evidence));
    }

    // Bash-specific: detect unquoted variable expansions on tainted lines.
    // In shell, unquoted $VAR in command arguments is a word-splitting /
    // injection vector. Runs BEFORE the gated source-emission loop below
    // (P1 review-fix F2): an unquoted-expansion finding is itself a
    // sink-style finding, so — like a sink finding — it must license its
    // reaching source into `sources_with_emitted_sinks` before that loop
    // decides which `taint_source` findings to emit. Without this, a bash
    // flow whose only sink-style finding is an unquoted expansion would
    // license no source and silently drop that source's `taint_source`
    // finding (a regression vs. the pre-Change-2 behavior of emitting every
    // source unconditionally).
    let unquoted = detect_unquoted_expansions(ctx.files, &all_tainted);
    for (file, line, var_name) in &unquoted {
        // Avoid duplicate findings if line is already flagged as a sink
        if !sink_lines.contains(&(file.clone(), *line)) {
            sink_lines.insert((file.clone(), *line));

            // License the nearest preceding same-file taint source (the
            // member of `taint_sources` with the same file and the largest
            // line <= this finding's line, if any) as having reached an
            // emitted sink-style finding.
            let unquoted_source = taint_sources
                .iter()
                .filter(|(sf, sl)| sf == file && *sl <= *line)
                .max_by_key(|(_, sl)| *sl)
                .cloned();
            if let Some((sf, sl)) = &unquoted_source {
                sources_with_emitted_sinks.insert((sf.clone(), *sl));
                let evidence = stage
                    .evidence_by_lines
                    .get(&(sf.clone(), *sl, file.clone(), *line))
                    .cloned()
                    .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
                rec.license((sf.as_str(), *sl), &evidence, LicenseRoute::Unquoted);
                keep_best_evidence(&mut evidence_for_sources, (sf.clone(), *sl), evidence);
            }

            let finding_evidence = unquoted_source
                .as_ref()
                .and_then(|(sf, sl)| {
                    stage
                        .evidence_by_lines
                        .get(&(sf.clone(), *sl, file.clone(), *line))
                })
                .cloned()
                .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
            let at = (file.as_str(), *line);
            rec.sink(result.findings.len(), "unquoted_expansion", at, None);
            result.findings.push(SliceFinding {
                algorithm: "taint".to_string(),
                file: file.clone(),
                line: *line,
                severity: "warning".to_string(),
                description: format!(
                    "unquoted expansion {} in command argument — word splitting / injection risk",
                    var_name,
                ),
                function_name: None,
                related_lines: taint_sources
                    .iter()
                    .filter(|(sf, _)| sf == file)
                    .map(|(_, sl)| *sl)
                    .collect(),
                related_files: vec![],
                category: Some("unquoted_expansion".to_string()),
                parse_quality: None,
                diagrams: vec![],
                rules: Vec::new(),
            });
            result.evidence.push(Some(finding_evidence));
        }
    }

    // Emit findings for each taint source that reaches an emitted sink-style
    // finding (P1 Change 2). Runs AFTER sink emission AND the
    // unquoted-expansion block above so `sources_with_emitted_sinks` is
    // fully populated; a source that reaches nothing contributes no finding.
    // Applies uniformly to diff-seeded, explicit `--taint-source`, IPC, and
    // framework sources alike, since all of them flow through the shared
    // `taint_sources` collection.
    for (file, line) in &taint_sources {
        if !sources_with_emitted_sinks.contains(&(file.clone(), *line)) {
            continue;
        }
        rec.source(result.findings.len(), (file.as_str(), *line));
        result.findings.push(SliceFinding {
            algorithm: "taint".to_string(),
            file: file.clone(),
            line: *line,
            severity: "info".to_string(),
            description: format!("taint source: origin of tainted data at line {}", line),
            function_name: None,
            related_lines: vec![],
            related_files: vec![],
            category: Some("taint_source".to_string()),
            parse_quality: None,
            diagrams: vec![],
            rules: Vec::new(),
        });
        result.evidence.push(Some(
            evidence_for_sources
                .get(&(file.clone(), *line))
                .or_else(|| {
                    let mut later = evidence_for_later_sources.iter();
                    later.find_map(|evidence| evidence.get(&(file.clone(), *line)))
                })
                .cloned()
                .unwrap_or_else(|| EvidencePath::unlabeled_for("taint")),
        ));
    }

    // Build output blocks
    let mut block_id = 0;
    for (file, lines) in &all_tainted {
        let mut block = DiffBlock::new(block_id, file.clone(), ModifyType::Modified);

        for &line in lines {
            let is_source = taint_sources.iter().any(|(f, l)| f == file && *l == line);
            let is_sink = sink_lines.contains(&(file.clone(), line));
            // Mark sources and sinks as diff lines for highlighting
            block.add_line(file, line, is_source || is_sink);
        }

        if !lines.is_empty() {
            result.blocks.push(block);
            block_id += 1;
        }
    }

    Ok(result)
}
