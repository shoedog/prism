//! Output formatting for sliced code.
//!
//! Produces the line-numbered, diff-marked format described in the paper:
//!
//! ```text
//! +linenumber|{added code line}
//! -linenumber|{deleted code line}
//!  linenumber|{context code line}
//!        ...|...
//! ```

use prism::diff::DiffBlock;
use prism::slice::{
    AlgorithmError, DiagramWarning, FileParseQuality, SliceFinding, SliceGraph, SliceResult,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

// --- Review output types ---

#[derive(Debug, Serialize)]
pub struct ReviewBlock {
    pub block_id: usize,
    pub file: String,
    pub modify_type: String,
    pub diff_lines: Vec<usize>,
    pub slice_lines: Vec<usize>,
    pub slice_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function_lines: Option<[usize; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lvalues: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rvalues: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub callees: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cross_file_refs: Vec<String>,
    /// Lines identified as taint sources (populated for taint algorithm only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_lines: Vec<usize>,
    /// Lines identified as taint sinks (populated for taint algorithm only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sink_lines: Vec<usize>,
}

#[derive(Debug, Serialize)]
pub struct ReviewOutput {
    pub algorithm: String,
    pub slices: Vec<ReviewBlock>,
    pub findings: Vec<SliceFinding>,
    /// Parse quality warnings for input files (e.g. high ERROR-node rate).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Structured per-file parse quality data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parse_quality: BTreeMap<String, FileParseQuality>,
    /// Data-flow / call-graph diagrams emitted by this algorithm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagrams: Vec<SliceGraph>,
    /// Diagram rendering warnings (truncation, self-loops, etc.).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagram_warnings: Vec<DiagramWarning>,
}

#[derive(Debug, Serialize)]
pub struct MultiReviewOutput {
    pub version: String,
    pub algorithms_run: Vec<String>,
    pub results: Vec<ReviewOutput>,
    pub all_findings: Vec<SliceFinding>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<AlgorithmError>,
    /// Parse quality warnings for input files (e.g. high ERROR-node rate).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Structured per-file parse quality data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parse_quality: BTreeMap<String, FileParseQuality>,
    /// Aggregated diagram rendering warnings across all algorithm results.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagram_warnings: Vec<DiagramWarning>,
}

/// Render a DiffBlock as a line-numbered, diff-marked text snippet.
/// Non-contiguous lines get "...|..." ellipsis gaps.
pub fn render_review_block(block: &DiffBlock, sources: &BTreeMap<String, String>) -> ReviewBlock {
    let mut slice_text = String::new();
    let mut all_slice_lines: Vec<usize> = Vec::new();
    let mut cross_file_refs: Vec<String> = Vec::new();

    for (file_path, line_map) in &block.file_line_map {
        let source = match sources.get(file_path) {
            Some(s) => s,
            None => continue,
        };
        let source_lines: Vec<&str> = source.lines().collect();

        if block.file_line_map.len() > 1 {
            writeln!(slice_text, "--- {}", file_path).unwrap();
            if *file_path != block.file {
                cross_file_refs.push(file_path.clone());
            }
        }

        let lines: Vec<(&usize, &bool)> = line_map.iter().collect();
        let mut prev_line: Option<usize> = None;

        for (&line_num, &is_diff) in lines.iter() {
            all_slice_lines.push(line_num);

            if let Some(prev) = prev_line {
                if line_num > prev + 1 {
                    let width = format!("{}", line_num).len();
                    writeln!(slice_text, "{:>width$}|...", "...", width = width).unwrap();
                }
            }

            let line_content = if line_num > 0 && line_num <= source_lines.len() {
                source_lines[line_num - 1]
            } else {
                ""
            };

            let prefix = if is_diff { "+" } else { " " };
            writeln!(slice_text, "{}{:>4}|{}", prefix, line_num, line_content).unwrap();
            prev_line = Some(line_num);
        }
    }

    ReviewBlock {
        block_id: block.block_id,
        file: block.file.clone(),
        modify_type: block.modify_type.code().to_string(),
        diff_lines: block.diff_lines.iter().copied().collect(),
        slice_lines: all_slice_lines,
        slice_text,
        function_name: None,
        function_lines: None,
        lvalues: vec![],
        rvalues: vec![],
        callees: vec![],
        cross_file_refs,
        source_lines: vec![],
        sink_lines: vec![],
    }
}

/// Populate taint source/sink line annotations for `file` from `findings`
/// (taint algorithm only; other algorithms' findings have no matching
/// category so contribute nothing). Shared by `to_review_output` and the
/// compact review-only path in `review_compact.rs`.
pub(crate) fn taint_line_annotations(
    file: &str,
    findings: &[SliceFinding],
) -> (Vec<usize>, Vec<usize>) {
    let mut source_lines = Vec::new();
    let mut sink_lines = Vec::new();
    for finding in findings {
        if finding.file == file {
            match finding.category.as_deref() {
                Some("taint_source") => source_lines.push(finding.line),
                Some("taint_sink" | "taint_sink_preexisting") => sink_lines.push(finding.line),
                _ => {}
            }
        }
    }
    (source_lines, sink_lines)
}

#[doc(hidden)]
pub fn append_go_return_notes(
    description: &mut String,
    evidence: &prism::finding_confidence::EvidencePath,
) {
    for note in &evidence.go_return_notes {
        description.push_str(". ");
        description.push_str(note);
    }
}

pub(super) fn finding_with_go_return_notes(
    result: &SliceResult,
    index: usize,
    finding: &SliceFinding,
) -> SliceFinding {
    let mut finding = finding.clone();
    if let Some(evidence) = result.evidence.get(index).and_then(Option::as_ref) {
        append_go_return_notes(&mut finding.description, evidence);
    }
    finding
}

/// Convert a SliceResult into a ReviewOutput.
pub fn to_review_output(result: &SliceResult, sources: &BTreeMap<String, String>) -> ReviewOutput {
    let slices = result
        .blocks
        .iter()
        .map(|b| {
            let mut rb = render_review_block(b, sources);
            let (source_lines, sink_lines) = taint_line_annotations(&b.file, &result.findings);
            rb.source_lines = source_lines;
            rb.sink_lines = sink_lines;
            rb
        })
        .collect();
    ReviewOutput {
        algorithm: result.algorithm.name().to_string(),
        slices,
        findings: result
            .findings
            .iter()
            .enumerate()
            .map(|(index, finding)| finding_with_go_return_notes(result, index, finding))
            .collect(),
        warnings: result.warnings.clone(),
        parse_quality: BTreeMap::new(),
        diagrams: result.diagrams.clone(),
        diagram_warnings: result.diagram_warnings.clone(),
    }
}

/// Render one result using the public same-review view selected by the caller.
pub fn to_review_output_for(
    result: &SliceResult,
    view: crate::api::ResultView<'_>,
) -> ReviewOutput {
    to_review_output_in(result, view.maps(), view.context_files())
}

/// Render a result using the caller-selected completed map view.
#[allow(dead_code)] // S5d supplies the first production caller.
pub(crate) fn to_review_output_in(
    result: &SliceResult,
    view: crate::api::map_view::MapView<'_>,
    context_files: Option<&std::collections::BTreeSet<String>>,
) -> ReviewOutput {
    let mut output = to_review_output(result, view.sources);
    output.parse_quality = context_parse_quality(view, context_files);
    output
}

/// Per-result quality is sparse and restricted to admitted context files.
/// A clean file parsed cleanly; its imports are not thereby analysed. The universe
/// remains the original files plus admitted files. Run-level quality stays original.
pub(super) fn context_parse_quality(
    view: crate::api::map_view::MapView<'_>,
    context_files: Option<&std::collections::BTreeSet<String>>,
) -> BTreeMap<String, FileParseQuality> {
    view.parse_quality
        .iter()
        .filter(|(file, _)| context_files.is_some_and(|files| files.contains(*file)))
        .map(|(file, quality)| (file.clone(), quality.clone()))
        .collect()
}

/// Format a slice block as the paper's line-numbered output.
pub fn format_block(block: &DiffBlock, sources: &BTreeMap<String, String>) -> String {
    let mut output = String::new();

    for (file_path, line_map) in &block.file_line_map {
        let source = match sources.get(file_path) {
            Some(s) => s,
            None => continue,
        };
        let source_lines: Vec<&str> = source.lines().collect();

        if block.file_line_map.len() > 1 {
            writeln!(output, "--- {}", file_path).unwrap();
        }

        let lines: Vec<(&usize, &bool)> = line_map.iter().collect();
        let mut prev_line: Option<usize> = None;

        for (&line_num, &is_diff) in lines.iter() {
            // Insert ellipsis for gaps
            if let Some(prev) = prev_line {
                if line_num > prev + 1 {
                    let width = format!("{}", line_num).len();
                    writeln!(output, "{:>width$}|...", "...", width = width).unwrap();
                }
            }

            let line_content = if line_num > 0 && line_num <= source_lines.len() {
                source_lines[line_num - 1]
            } else {
                ""
            };

            let prefix = if is_diff { "+" } else { " " };
            writeln!(output, "{}{:>4}|{}", prefix, line_num, line_content).unwrap();
            prev_line = Some(line_num);
        }
    }

    output
}

/// Format all blocks in a slice result.
pub fn format_slice_result(blocks: &[DiffBlock], sources: &BTreeMap<String, String>) -> String {
    let mut output = String::new();

    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            output.push_str("\n---\n\n");
        }
        writeln!(
            output,
            "# Block {} [{}] {}",
            block.block_id,
            block.modify_type.code(),
            block.file
        )
        .unwrap();
        output.push_str(&format_block(block, sources));
    }

    output
}

// --- Callers output types ---

#[derive(Debug, Serialize)]
pub struct CallersOutput {
    pub callers: Vec<FunctionCallerEntry>,
}

#[derive(Debug, Serialize)]
pub struct FunctionCallerEntry {
    pub function: String,
    pub file: String,
    pub line_range: [usize; 2],
    pub callers: Vec<CallerRef>,
}

#[derive(Debug, Serialize)]
pub struct CallerRef {
    pub name: String,
    pub file: String,
    pub call_line: usize,
    pub depth: usize,
    /// If this caller reaches the function via an IPC dispatch mechanism
    /// (e.g. GLib signal/D-Bus callback), the trust level of the caller.
    /// `"untrusted_ipc"` means callers are unprivileged users.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust: Option<String>,
    /// Categorises the dispatch mechanism: `"dbus_callback"` for GLib
    /// `g_signal_connect` / `G_CALLBACK` registrations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller_type: Option<String>,
}

/// Scan all files in `ctx` for `g_signal_connect(…, G_CALLBACK(func), …)` calls.
///
/// Returns a map from `func_name → Vec<(registrar_file, call_line)>` so that
/// `to_callers_output` can inject synthetic `CallerRef` entries with
/// `caller_type = "dbus_callback"` and `trust = "untrusted_ipc"` for any
/// diff-touched function that is wired up as a GLib/D-Bus callback.
///
/// Matching is text-level (not AST): finds `G_CALLBACK(` on each line and
/// extracts the identifier inside the parentheses.  This is sufficient for
/// the patterns seen in real D-Bus plugin code.
fn detect_glib_callbacks(
    files: &std::collections::BTreeMap<String, prism::ast::ParsedFile>,
) -> std::collections::BTreeMap<String, Vec<(String, usize)>> {
    use prism::languages::Language;
    let mut map: std::collections::BTreeMap<String, Vec<(String, usize)>> =
        std::collections::BTreeMap::new();

    for (file_path, parsed) in files {
        if !matches!(parsed.language, Language::C | Language::Cpp) {
            continue;
        }
        for (idx, line_text) in parsed.source.lines().enumerate() {
            let line_num = idx + 1;
            // Find every G_CALLBACK( occurrence on this line.
            // Both `G_CALLBACK(func)` and `G_CALLBACK (func)` forms are common.
            let mut search = line_text;
            while let Some(pos) = search.find("G_CALLBACK") {
                let rest = search[pos + "G_CALLBACK".len()..].trim_start();
                if let Some(rest_after_paren) = rest.strip_prefix('(') {
                    let content = rest_after_paren.trim_start();
                    // Extract the identifier up to ')' or whitespace
                    let end = content
                        .find(|c: char| !c.is_alphanumeric() && c != '_')
                        .unwrap_or(content.len());
                    let func_name = content[..end].trim();
                    if !func_name.is_empty() {
                        map.entry(func_name.to_string())
                            .or_default()
                            .push((file_path.clone(), line_num));
                    }
                }
                // Advance past this match to find any further occurrences.
                search = &search[pos + 1..];
            }
        }
    }
    map
}

/// Emit the raw reverse call graph for every function touched by the diff.
///
/// Panics if `ctx` was constructed without a CPG (`ctx.is_cpg_skipped()`).
/// Use [`try_to_callers_output`] for fallible error handling.
pub fn to_callers_output(
    ctx: &prism::cpg::CpgContext,
    diff: &prism::diff::DiffInput,
    max_depth: usize,
) -> CallersOutput {
    try_to_callers_output(ctx, diff, max_depth).expect(
        "to_callers_output requires a CPG-backed CpgContext (ReviewOptions::skip_cpg = false)",
    )
}

/// Fallible counterpart to [`to_callers_output`] that rejects a CPG-skipped context.
pub fn try_to_callers_output(
    ctx: &prism::cpg::CpgContext,
    diff: &prism::diff::DiffInput,
    max_depth: usize,
) -> anyhow::Result<CallersOutput> {
    if ctx.is_cpg_skipped() {
        anyhow::bail!(
            "callers output requires a CPG-backed CpgContext (cannot run with ReviewOptions::skip_cpg = true)"
        );
    }
    use std::collections::{BTreeSet, VecDeque};

    // Build the GLib/D-Bus callback map once for all touched functions.
    let glib_callbacks = detect_glib_callbacks(ctx.files);

    // Slice L: a call through a followed JS/TS alias (`const h = f; h()`) is filed under the
    // alias's spelling, so the name-keyed walk below cannot find it. Collect those sites with the
    // exact `FunctionId` they were proven to call (file, name and span, not just the name).
    let alias_sites: Vec<(
        &prism::call_graph::CallSite,
        Vec<prism::call_graph::FunctionId>,
    )> = ctx
        .cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .filter_map(|site| {
            let outcome = ctx.cpg.call_graph.js_ts_alias_route_outcome(site)?;
            Some((site, outcome))
        })
        .collect();

    let proven_keys: BTreeSet<(prism::call_graph::FunctionId, usize, usize)> = alias_sites
        .iter()
        .map(|(site, _)| (site.caller.clone(), site.start_byte, site.end_byte))
        .collect();

    let mut entries: Vec<FunctionCallerEntry> = Vec::new();
    let mut seen_touched: BTreeSet<(String, String)> = BTreeSet::new(); // (file, name)

    for diff_info in &diff.files {
        let parsed = match ctx.files.get(&diff_info.file_path) {
            Some(f) => f,
            None => continue,
        };
        for &line in &diff_info.diff_lines {
            let func_node = match parsed.enclosing_function(line) {
                Some(n) => n,
                None => continue,
            };
            let name_node = match parsed.language.function_name(&func_node) {
                Some(n) => n,
                None => continue,
            };
            let name = parsed.node_text(&name_node).to_string();
            let key = (diff_info.file_path.clone(), name.clone());
            if !seen_touched.insert(key) {
                continue;
            }
            let (start_line, end_line) = parsed.node_line_range(&func_node);

            // BFS through reverse call graph
            let mut caller_refs: Vec<CallerRef> = Vec::new();
            let mut visited: BTreeSet<(String, String)> = BTreeSet::new(); // (file, name)
            visited.insert((diff_info.file_path.clone(), name.clone()));
            let mut queue: VecDeque<(String, Option<prism::call_graph::FunctionId>, usize)> =
                VecDeque::new();
            let seed = prism::call_graph::FunctionId {
                file: diff_info.file_path.clone(),
                name: name.clone(),
                start_line,
                end_line,
            };
            queue.push_back((name.clone(), Some(seed), 0));

            while let Some((callee_name, identity, depth)) = queue.pop_front() {
                if depth >= max_depth {
                    continue;
                }
                // A predicate-true (followed) site is never taken from its spelling bucket: the
                // bucket key is its alias spelling, which says nothing about the callee it was
                // proven to call. It is admitted only through `alias_sites`, for that identity.
                let mut sites: Vec<&prism::call_graph::CallSite> = ctx
                    .cpg
                    .call_graph
                    .callers
                    .get(&callee_name)
                    .map(|s| {
                        s.iter()
                            .filter(|site| {
                                !proven_keys.contains(&(
                                    site.caller.clone(),
                                    site.start_byte,
                                    site.end_byte,
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for (alias_site, targets) in &alias_sites {
                    if identity.as_ref().is_some_and(|id| targets.contains(id)) {
                        sites.push(alias_site);
                    }
                }
                for site in sites {
                    let ck = (site.caller.file.clone(), site.caller.name.clone());
                    if !visited.insert(ck) {
                        continue;
                    }
                    caller_refs.push(CallerRef {
                        name: site.caller.name.clone(),
                        file: site.caller.file.clone(),
                        call_line: site.line,
                        depth: depth + 1,
                        trust: None,
                        caller_type: None,
                    });
                    queue.push_back((
                        site.caller.name.clone(),
                        Some(site.caller.clone()),
                        depth + 1,
                    ));
                }
            }

            // Inject synthetic callers for GLib/D-Bus signal registrations.
            // `g_signal_connect(…, G_CALLBACK(func), …)` means this function is
            // invoked from the GLib main-loop dispatcher on behalf of unprivileged
            // D-Bus clients — the caller is effectively "untrusted IPC".
            if let Some(registrations) = glib_callbacks.get(&name) {
                for (reg_file, reg_line) in registrations {
                    // Deduplicate: skip if we already found this via the call graph.
                    let ck = (reg_file.clone(), "g_signal_connect".to_string());
                    if visited.insert(ck) {
                        caller_refs.push(CallerRef {
                            name: "g_signal_connect".to_string(),
                            file: reg_file.clone(),
                            call_line: *reg_line,
                            depth: 1,
                            trust: Some("untrusted_ipc".to_string()),
                            caller_type: Some("dbus_callback".to_string()),
                        });
                    }
                }
            }

            entries.push(FunctionCallerEntry {
                function: name,
                file: diff_info.file_path.clone(),
                line_range: [start_line, end_line],
                callers: caller_refs,
            });
        }
    }

    Ok(CallersOutput { callers: entries })
}

/// Produce a JSON output compatible with the paper's diff_outputs.json format.
pub fn to_paper_format(blocks: &[DiffBlock]) -> serde_json::Value {
    let mut output = Vec::new();

    for block in blocks {
        let mut diff_list = serde_json::Map::new();
        for (file_path, line_map) in &block.file_line_map {
            let mut file_lines = serde_json::Map::new();
            for (line, is_diff) in line_map {
                file_lines.insert(
                    line.to_string(),
                    serde_json::Value::Number(if *is_diff { 1.into() } else { 0.into() }),
                );
            }
            diff_list.insert(file_path.clone(), serde_json::Value::Object(file_lines));
        }

        output.push(serde_json::json!({
            "block_id": block.block_id,
            "file": block.file,
            "modify_type": block.modify_type.code(),
            "diff_lines": block.diff_lines.iter().collect::<Vec<_>>(),
            "diff_list": diff_list,
        }));
    }

    serde_json::Value::Array(output)
}

#[cfg(test)]
#[path = "context_render_tests.rs"]
mod context_render_tests;
