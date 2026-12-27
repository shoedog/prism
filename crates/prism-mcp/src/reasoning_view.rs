use crate::cut_recovery::{
    advise_structured, result_advice, rows as structured_rows, taint_narrow, StructuredRetry,
};
use crate::freshness::FreshnessShape;
use crate::input::{MAX_RESULTS_CAP, MAX_VIEW_BYTES_CAP};
use crate::output::{project_evidence, McpToolResult, StructuredContentMode, Verbosity};
use crate::registry::ToolContext;
use crate::tools_reasoning::clip_taint_reaches;
use crate::view_fit::{fit_notice, fitted_prefix, markdown_result, size_error, ViewBudget};
use prism::navigation::onboarding::inline_code;
use prism::navigation::render::{clean_variable_path, through_state_mark};
use prism::navigation::types::{
    Evidence, EvidenceItem, GraphNode, Reason, ReasoningReason, ReasoningWarning, SinkSourceResult,
    SymbolRef, WarningKind,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;

const MORE_BYTES: &str = "Set max_view_bytes=80000.";

pub(crate) fn shape(
    ctx: &ToolContext<'_>,
    evidence: Evidence,
    max_results: usize,
    max_view_bytes: usize,
    verbosity: Verbosity,
) -> McpToolResult {
    let omitted = evidence
        .reasoning
        .as_ref()
        .map_or(0, |summary| summary.sinks_omitted);
    let (clipped, available, max_results_clipped) =
        clip_taint_reaches(evidence.clone(), max_results);
    let total = available + omitted;
    let mut view = View::new(ctx, &clipped, total, max_results_clipped, verbosity);
    let retry_limit = available.min(MAX_RESULTS_CAP);
    if ctx.structured_content_mode == StructuredContentMode::Always
        && max_results_clipped
        && max_results < retry_limit
    {
        let (retry, _, retry_clipped) = clip_taint_reaches(evidence.clone(), retry_limit);
        let retry = View::new(ctx, &retry, total, retry_clipped, verbosity);
        let advice = longest_advice(retry.witness);
        let result = retry.fit(max_view_bytes, advice).map_or_else(
            || retry.notice(max_view_bytes, advice),
            |candidate| candidate.result,
        );
        view.structured_retry = result
            .structured
            .as_ref()
            .map(structured_rows)
            .map(|shown| StructuredRetry {
                limit: retry_limit,
                shown,
            });
    }
    let mut best = view.fit(max_view_bytes, MORE_BYTES);
    if best.as_ref().is_some_and(|result| !result.cut) {
        return best.unwrap().result;
    }
    let shown = best.as_ref().map(|result| result.shown);
    let advice = if max_view_bytes < MAX_VIEW_BYTES_CAP
        && improves(view.fit(MAX_VIEW_BYTES_CAP, MORE_BYTES), shown)
    {
        MORE_BYTES.to_owned()
    } else {
        result_advice(max_results, available, |retry_limit, advice| {
            let (retry, _, clipped) = clip_taint_reaches(evidence, retry_limit);
            let retry = View::new(ctx, &retry, total, clipped, verbosity);
            let current_rows = view
                .fit(max_view_bytes, advice)
                .map_or(0, |candidate| candidate.shown.rows);
            // The retry can itself be cut. Measure with the longest recovery line it can add.
            retry
                .fit(max_view_bytes, longest_advice(view.witness))
                .is_some_and(|candidate| candidate.shown.rows > current_rows)
        })
        .unwrap_or_else(|| taint_narrow(view.witness).to_owned())
    };

    if advice != MORE_BYTES {
        best = view.fit(max_view_bytes, &advice);
    }
    if let Some(best) = best {
        return best.result;
    }
    view.notice(max_view_bytes, &advice)
}

fn longest_advice(witness: bool) -> &'static str {
    let narrow = taint_narrow(witness);
    if narrow.len() > MORE_BYTES.len() {
        narrow
    } else {
        MORE_BYTES
    }
}

fn improves(retry: Option<Candidate>, shown: Option<Shown>) -> bool {
    retry.map(|candidate| candidate.shown) > shown
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Shown {
    rows: usize,
    sources: usize,
    edges: usize,
}

struct Candidate {
    result: McpToolResult,
    shown: Shown,
    cut: bool,
}

struct View<'a> {
    ctx: &'a ToolContext<'a>,
    evidence: &'a Evidence,
    canonical: Value,
    total: usize,
    max_results_clipped: bool,
    verbosity: Verbosity,
    rows: usize,
    sources: usize,
    edges: Vec<String>,
    witness: bool,
    structured_retry: Option<StructuredRetry>,
}

impl<'a> View<'a> {
    fn new(
        ctx: &'a ToolContext<'a>,
        evidence: &'a Evidence,
        total: usize,
        max_results_clipped: bool,
        verbosity: Verbosity,
    ) -> Self {
        let sinks = evidence.reasoning.as_ref().map(|r| &r.per_sink);
        let witness = sinks.is_some_and(|sinks| !sinks.is_empty());
        let rows = if witness {
            sinks.unwrap().len()
        } else {
            evidence.items.len()
        };
        let sources = sinks
            .and_then(|sinks| sinks.iter().map(|sink| sink.sources.len()).max())
            .unwrap_or(0);
        let projected = project_evidence(
            evidence,
            rows,
            total,
            max_results_clipped,
            verbosity,
            None,
            false,
        );
        let edges = witness_edges(&projected);
        // Keep the canonical projection for the complete answer and for text-only connections.
        let canonical = serde_json::to_value(&projected).expect("Evidence serializes");
        Self {
            ctx,
            evidence,
            canonical,
            total,
            max_results_clipped,
            verbosity,
            rows,
            sources,
            edges,
            witness,
            structured_retry: None,
        }
    }

    fn fit(&self, max: usize, advice: &str) -> Option<Candidate> {
        let budget = self.budget(max.saturating_sub(self.ctx.view_text_reserve));
        let candidate = |rows, sources, edges| self.candidate(budget, rows, sources, edges, advice);
        if !self.witness {
            return fitted_prefix(self.rows, |rows| candidate(rows, 0, 0));
        }
        // Finish each step before moving on to the next. Keep at least one source per sink
        // until the verdict-only step and one sink until the notice.
        fitted_prefix(self.edges.len(), |edges| {
            candidate(self.rows, self.sources, edges)
        })
        .or_else(|| {
            fitted_prefix(self.sources.saturating_sub(1), |sources| {
                candidate(self.rows, sources + 1, 0)
            })
        })
        .or_else(|| fitted_prefix(self.rows, |rows| candidate(rows, 0, 0)))
    }

    fn candidate(
        &self,
        budget: ViewBudget,
        rows: usize,
        sources: usize,
        edges: usize,
        advice: &str,
    ) -> Option<Candidate> {
        if rows == 0 && self.rows > 0 {
            return None;
        }
        let mut text = String::new();
        let (source_shown, source_total) = if self.witness {
            self.write_witness(&mut text, rows, sources, edges)
        } else {
            self.write_frontier(&mut text, rows);
            (0, 0)
        };
        self.write_warnings(&mut text);

        let total_edges = self.edges.len();
        let mut cuts = Vec::new();
        if rows < self.total {
            cuts.push(format!("{rows} of {} {}", self.total, self.row_kind()));
        }
        if source_shown < source_total {
            cuts.push(format!(
                "{source_shown} of {source_total} sources for shown sinks"
            ));
        }
        if edges < total_edges {
            cuts.push(format!("{edges} of {total_edges} witness edges"));
        }
        if self.evidence.truncated {
            text.push_str("\nThe query truncated its result.\n");
        }
        let cut = !cuts.is_empty();
        if cut {
            writeln!(text, "\nShowing {}. {advice}", cuts.join(", ")).unwrap();
        }

        let mut result = self.compose(&self.canonical, text, cut);
        if !budget.fits(&result) {
            if self.ctx.structured_content_mode != StructuredContentMode::Always || !cut {
                return None;
            }
            let compact = project_evidence(
                self.evidence,
                rows,
                self.total,
                self.max_results_clipped,
                self.verbosity,
                self.witness.then_some(sources),
                edges < total_edges,
            );
            let compact = serde_json::to_value(compact).expect("Evidence serializes");
            result = self.compose(&compact, result.content_text, cut);
        }
        budget.fits(&result).then_some(Candidate {
            result,
            shown: Shown {
                rows,
                sources: source_shown,
                edges,
            },
            cut,
        })
    }

    fn write_witness(
        &self,
        text: &mut String,
        rows: usize,
        sources: usize,
        edges: usize,
    ) -> (usize, usize) {
        let reasoning = self
            .evidence
            .reasoning
            .as_ref()
            .expect("witness has reasoning");
        text.push_str("# Taint reachability\n\n");
        match reasoning.reachability.filter(|_| rows == self.rows) {
            Some(verdict) => writeln!(text, "Verdict: {verdict:?}").unwrap(),
            None => text.push_str("Partial result — aggregate unavailable\n"),
        }
        let mut source_shown = 0;
        let mut source_total = 0;
        let sinks = &reasoning.per_sink[..rows];
        let sites: Vec<_> = sinks.iter().map(|sink| symbol_site(&sink.sink)).collect();
        let mut counts = BTreeMap::new();
        for site in &sites {
            *counts.entry(site).or_insert(0) += 1;
        }
        for (sink, site) in sinks.iter().zip(sites.iter()) {
            let heading = if counts[site] > 1 {
                symbol_site_with_column(&sink.sink, self.ctx.session)
            } else {
                site.clone()
            };
            writeln!(text, "\n## Sink {heading} · {:?}", sink.reachability).unwrap();
            let mut all = sink.sources.iter().collect::<Vec<_>>();
            let sink_source_total = all.len() + sink.sources_omitted;
            let sink_source_shown = sources.min(all.len());
            if rows > 1 && sink_source_shown < sink_source_total {
                writeln!(
                    text,
                    "{} of {} sources for this sink.",
                    sink_source_shown, sink_source_total
                )
                .unwrap();
            }
            if sources < all.len() {
                all.sort_by_key(|source| source.reachability.severity_rank());
            }
            source_total += all.len() + sink.sources_omitted;
            for source in all.into_iter().take(sources) {
                write_source(text, source, self.verbosity);
                source_shown += 1;
            }
        }
        if edges > 0 {
            text.push_str("\n### Witness evidence\n\n");
            for edge in self.edges.iter().take(edges) {
                writeln!(text, "- {edge}").unwrap();
            }
        }
        if self.verbosity == Verbosity::Concise
            && self
                .evidence
                .graph
                .as_ref()
                .is_some_and(|graph| !graph.edges.is_empty())
        {
            text.push_str("\nRequest verbosity=\"detailed\" for witness graph steps.\n");
        }
        (source_shown, source_total)
    }

    fn write_frontier(&self, text: &mut String, rows: usize) {
        text.push_str("# Taint frontier\n");
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for item in self.evidence.items.iter().take(rows) {
            groups.entry(&item.location.file).or_default().push(item);
        }
        if groups.is_empty() {
            text.push_str("\nNo frontier items.\n");
        }
        for (file, items) in groups {
            writeln!(text, "\n## {}", inline_code(file)).unwrap();
            for item in items {
                write_frontier_item(text, item, self.verbosity);
            }
        }
    }

    fn write_warnings(&self, text: &mut String) {
        let mut first = true;
        for warning in &self.evidence.warnings {
            if warning.kind == WarningKind::ResultTruncated {
                continue;
            }
            if first {
                text.push_str("\n## Warnings\n\n");
                first = false;
            }
            let label = match &warning.kind {
                WarningKind::Reasoning(ReasoningWarning::Cleansed { .. }) => "Cleansed: ",
                _ => "",
            };
            write!(text, "- {label}{}", inline_code(&warning.message)).unwrap();
            if let WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary {
                sink,
                reason,
                ..
            }) = &warning.kind
            {
                write!(text, " · boundary {}", inline_code(sink)).unwrap();
                if let Some(reason) = reason {
                    write!(text, " ({reason})").unwrap();
                }
            }
            if let WarningKind::Reasoning(ReasoningWarning::OrderingUnavailable {
                reason, ..
            }) = &warning.kind
            {
                write!(text, " ({reason:?})").unwrap();
            }
            if let Some(location) = &warning.location {
                write!(
                    text,
                    " · {}",
                    inline_code(&format!("{}:{}", location.file, location.start_line))
                )
                .unwrap();
            }
            text.push('\n');
        }
    }

    fn row_kind(&self) -> &'static str {
        if self.witness {
            "sinks"
        } else {
            "frontier items"
        }
    }

    fn compose(&self, canonical: &Value, text: String, cut: bool) -> McpToolResult {
        let mut result = markdown_result(
            canonical,
            self.ctx.cap,
            FreshnessShape::Evidence,
            text,
            cut || self.evidence.truncated,
        );
        if self.ctx.structured_content_mode == StructuredContentMode::Always {
            advise_structured(
                result.structured.as_mut(),
                self.structured_retry.as_ref(),
                taint_narrow(self.witness),
            );
        }
        result
    }

    fn budget(&self, max: usize) -> ViewBudget {
        ViewBudget::new(self.ctx.cap, max, self.ctx.structured_content_mode)
    }

    fn notice(&self, max: usize, advice: &str) -> McpToolResult {
        let verdict = if self.witness {
            " Verdict omitted."
        } else {
            ""
        };
        let notices = [
            format!(
                "Showing 0 of {} {}.{verdict} {advice}",
                self.total,
                self.row_kind()
            ),
            format!("0/{} {}.{verdict} {advice}", self.total, self.row_kind()),
            format!("0/{} {}.{verdict}", self.total, self.row_kind()),
            if self.witness {
                "Verdict omitted.".into()
            } else {
                "Frontier omitted.".into()
            },
        ];
        let result = self.compose(&self.canonical, String::new(), true);
        if let Some(result) = fit_notice(result, self.budget(max), &notices) {
            return result;
        }
        if self.ctx.structured_content_mode == StructuredContentMode::Always {
            let compact = project_evidence(
                self.evidence,
                0,
                self.total,
                self.max_results_clipped,
                self.verbosity,
                Some(0),
                true,
            );
            let compact = serde_json::to_value(compact).expect("Evidence serializes");
            if let Some(result) = fit_notice(
                self.compose(&compact, String::new(), true),
                self.budget(max),
                &notices,
            ) {
                return result;
            }
        }
        size_error(
            self.ctx.cap,
            &format!("Taint result exceeds the size cap.{verdict} {advice}"),
        )
    }
}

fn write_source(text: &mut String, source: &SinkSourceResult, verbosity: Verbosity) {
    write!(
        text,
        "- Source {} · {:?}",
        symbol_site(&source.source),
        source.reachability
    )
    .unwrap();
    if source.descent_depth > 0 {
        write!(text, " · descent depth {}", source.descent_depth).unwrap();
    }
    if let Some(reason) = &source.reason {
        write!(text, " · boundary {reason}").unwrap();
    }
    text.push_str(through_state_mark(source.through_state));
    text.push('\n');
    for site in &source.sanitized_by {
        writeln!(
            text,
            "  - Sanitized by {} ({})",
            inline_code(&format!("{}:{} {}", site.file, site.line, site.callee_text)),
            inline_code(&site.category)
        )
        .unwrap();
    }
    if verbosity == Verbosity::Detailed && !source.sanitizers_present_in_source_fn.is_empty() {
        writeln!(
            text,
            "  - Sanitizers present in source function: {}",
            inline_code(&source.sanitizers_present_in_source_fn.join(", "))
        )
        .unwrap();
    }
}

fn write_frontier_item(text: &mut String, item: &EvidenceItem, verbosity: Verbosity) {
    write!(
        text,
        "- {}",
        inline_code(&format!(
            "{} ({})",
            item.location.start_line,
            item.symbol
                .as_ref()
                .map_or_else(|| "unknown symbol".into(), symbol_name)
        ))
    )
    .unwrap();
    if verbosity == Verbosity::Detailed {
        write!(text, " · score {:.3}", item.score).unwrap();
    }
    for reason in &item.why {
        if let Reason::Reasoning(ReasoningReason::TaintedBy {
            source,
            sanitizers_present_in_source_fn,
            path_proven,
            through_state,
        }) = reason
        {
            write!(text, " · source {}", symbol_site(source)).unwrap();
            text.push_str(through_state_mark(*through_state));
            if *path_proven {
                text.push_str(" (path proved)");
            }
            if !sanitizers_present_in_source_fn.is_empty() {
                write!(
                    text,
                    " · sanitizers present in source function: {}",
                    inline_code(&sanitizers_present_in_source_fn.join(", "))
                )
                .unwrap();
            }
        }
    }
    text.push('\n');
}

fn witness_edges(evidence: &Evidence) -> Vec<String> {
    let Some(graph) = &evidence.graph else {
        return Vec::new();
    };
    let mut edges = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (from, to) = (graph.nodes.get(edge.from)?, graph.nodes.get(edge.to)?);
            let kind = match edge.kind.as_str() {
                "DataFlow"
                | "AssignmentPropagation"
                | "RecoveredDefUse"
                | "CallDescent"
                | "ReturnInput"
                | "ReturnFlow"
                | "StateUpdate"
                | "SanitizedBy" => edge.kind.as_str(),
                _ => "Unknown witness edge",
            };
            Some(format!("{} → {} · {kind}", node_site(from), node_site(to)))
        })
        .collect::<Vec<_>>();
    edges.sort();
    edges
}

fn node_site(node: &GraphNode) -> String {
    let location = &node.location;
    let symbol = node
        .symbol
        .as_ref()
        .map_or_else(|| "unknown symbol".into(), symbol_name);
    inline_code(&format!(
        "{}:{} ({symbol})",
        location.file, location.start_line
    ))
}

fn symbol_site(symbol: &SymbolRef) -> String {
    let (file, line, _) = symbol_coordinates(symbol);
    inline_code(&format!("{file}:{line} ({})", symbol_name(symbol)))
}

fn symbol_site_with_column(
    symbol: &SymbolRef,
    session: &prism::navigation::NavigationSession,
) -> String {
    let (file, line, byte) = symbol_coordinates(symbol);
    if let Some(parsed) = session.repo.files.get(file) {
        if byte < parsed.source.len() && parsed.line_for_byte(byte) == line {
            let column = byte - parsed.line_start_byte(line) + 1;
            return inline_code(&format!("{file}:{line}:{column} ({})", symbol_name(symbol)));
        }
    }
    symbol_site(symbol)
}

fn symbol_coordinates(symbol: &SymbolRef) -> (&str, usize, usize) {
    match symbol {
        SymbolRef::Variable {
            file,
            line,
            start_byte,
            ..
        }
        | SymbolRef::Statement {
            file,
            line,
            start_byte,
            ..
        } => (file, *line, *start_byte),
        SymbolRef::Function {
            file,
            start_line,
            start_byte,
            ..
        } => (file, *start_line, *start_byte),
    }
}

fn symbol_name(symbol: &SymbolRef) -> String {
    match symbol {
        SymbolRef::Variable { path, function, .. } => {
            format!("{} in {function}", clean_variable_path(path))
        }
        SymbolRef::Statement { kind, .. } => kind.clone(),
        SymbolRef::Function { name, .. } => name.clone(),
    }
}

#[cfg(test)]
#[path = "reasoning_view_tests.rs"]
mod tests;
