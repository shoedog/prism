use crate::navigation::types::{
    Evidence, Location, QueryError, Reason, ReasoningReason, ReasoningSummary, SymbolRef,
    SymbolSpans,
};

const MAX_TEXT_AMBIGUOUS_CANDIDATES: usize = 20;

pub fn render_err(e: &QueryError, format: &str) -> (String, i32) {
    let rendered = match format {
        "json" => serde_json::to_string_pretty(&serde_json::json!({ "error": e }))
            .unwrap_or_else(|_| "{}".into()),
        _ => format!("error: {}", error_text(e)),
    };
    (rendered, 3)
}

fn format_symbol_label(sym: &SymbolRef) -> String {
    match sym {
        SymbolRef::Function { name, .. } => format!("fn {name}"),
        SymbolRef::Statement { kind, .. } => format!("stmt {kind}"),
        SymbolRef::Variable {
            path,
            access,
            function,
            ..
        } => format!("var {path} ({access} in {function})"),
    }
}

fn format_symbol_site(sym: &SymbolRef) -> String {
    match sym {
        SymbolRef::Function {
            file,
            name,
            start_line,
            end_line,
            ..
        } => {
            if start_line == end_line {
                format!("{file}:{start_line} (fn {name})")
            } else {
                format!("{file}:{start_line}-{end_line} (fn {name})")
            }
        }
        SymbolRef::Statement {
            file, line, kind, ..
        } => format!("{file}:{line} (stmt {kind})"),
        SymbolRef::Variable {
            file,
            line,
            path,
            access,
            function,
            ..
        } => format!("{file}:{line} (var {path}, {access} in {function})"),
    }
}

fn error_text(e: &QueryError) -> String {
    match e {
        QueryError::AmbiguousSymbol { candidates } => {
            let mut s = format!("ambiguous symbol ({} candidates)", candidates.len());
            for candidate in candidates.iter().take(MAX_TEXT_AMBIGUOUS_CANDIDATES) {
                s.push_str(&format!("\n  {}", format_symbol_site(candidate)));
            }
            if candidates.len() > MAX_TEXT_AMBIGUOUS_CANDIDATES {
                s.push_str(&format!(
                    "\n  ... and {} more",
                    candidates.len() - MAX_TEXT_AMBIGUOUS_CANDIDATES
                ));
            }
            if !candidates.is_empty() {
                s.push_str("\n  hint: pass --file <PATH> to disambiguate");
            }
            s
        }
        QueryError::SymbolNotFound { seed } => format!("symbol not found: {seed}"),
        QueryError::LocationOutOfRange { file, line } => {
            format!("location out of range: {file}:{line}")
        }
        QueryError::NoEnclosingCallable { file, line } => {
            format!("no enclosing callable: {file}:{line}")
        }
        QueryError::NoNamedEnclosingCallable { file, line } => {
            format!("no named enclosing callable: {file}:{line}")
        }
        QueryError::UnsupportedFile { file } => format!("unsupported file: {file}"),
        QueryError::UnknownEdge { edge } => format!("unknown edge: {edge}"),
    }
}

pub fn render_symbol_spans(result: &SymbolSpans, format: &str) -> String {
    fn push_location(output: &mut String, label: &str, location: Option<&Location>) {
        match location {
            Some(location) => output.push_str(&format!(
                "  {label}: {}:{}-{} bytes {}..{}\n",
                location.file,
                location.start_line,
                location.end_line,
                location.start_byte,
                location.end_byte
            )),
            None => output.push_str(&format!("  {label}: unavailable\n")),
        }
    }

    if format == "json" {
        return serde_json::to_string_pretty(result).unwrap_or_else(|_| "{}".into());
    }

    let mut output = format!("{}\n", result.query);
    push_location(&mut output, "symbol_span", Some(&result.symbol_span));
    push_location(&mut output, "name_span", result.name_span.as_ref());
    push_location(&mut output, "body_span", result.body_span.as_ref());
    output.push_str(&format!(
        "  insert_before: {}:{} byte {}\n",
        result.insert_before.file, result.insert_before.line, result.insert_before.byte
    ));
    output.push_str(&format!(
        "  insert_after: {}:{} byte {}\n",
        result.insert_after.file, result.insert_after.line, result.insert_after.byte
    ));
    match &result.indentation.symbol {
        Some(value) => output.push_str(&format!("  indentation.symbol: {value:?}\n")),
        None => output.push_str("  indentation.symbol: unavailable\n"),
    }
    match &result.indentation.body {
        Some(value) => output.push_str(&format!("  indentation.body: {value:?}\n")),
        None => output.push_str("  indentation.body: unavailable\n"),
    }
    for (field, reason) in &result.unavailable {
        output.push_str(&format!("  unavailable {field}: {reason}\n"));
    }
    for warning in &result.warnings {
        output.push_str(&format!("  ! {:?}: {}\n", warning.kind, warning.message));
    }
    output
}

fn render_reasoning_text(s: &mut String, reasoning: &ReasoningSummary) {
    if !reasoning.per_sink.is_empty() {
        if let Some(aggregate) = reasoning.reachability {
            s.push_str(&format!("  verdict: {aggregate:?}\n"));
        }
        for sink_res in &reasoning.per_sink {
            s.push_str(&format!(
                "  sink {}: {:?}\n",
                format_symbol_site(&sink_res.sink),
                sink_res.reachability
            ));
            for src in &sink_res.sources {
                for site in &src.sanitized_by {
                    s.push_str(&format!(
                        "    sanitized by {} ({}) @ {}:{}\n",
                        site.callee_text, site.category, site.file, site.line
                    ));
                }
                if let Some(reason) = &src.reason {
                    s.push_str(&format!("    reason: {reason}\n"));
                }
            }
        }
        if reasoning.sinks_omitted > 0 {
            s.push_str(&format!("  ({} sinks omitted)\n", reasoning.sinks_omitted));
        }
    } else {
        s.push_str(&format!(
            "  sources={}  frontier={}\n",
            reasoning.source_count, reasoning.frontier_count
        ));
    }
}

pub fn render(ev: &Evidence, format: &str) -> String {
    match format {
        "json" => serde_json::to_string_pretty(ev).unwrap_or_else(|_| "{}".into()),
        _ => {
            // text
            let mut s = format!("{}\n", ev.query);
            if let Some(reasoning) = &ev.reasoning {
                render_reasoning_text(&mut s, reasoning);
            }
            for it in &ev.items {
                match &it.symbol {
                    Some(sym) => s.push_str(&format!(
                        "  {}:{}-{}  {}  score={:.2}  {:?}\n",
                        it.location.file,
                        it.location.start_line,
                        it.location.end_line,
                        format_symbol_label(sym),
                        it.score,
                        it.source
                    )),
                    None => s.push_str(&format!(
                        "  {}:{}-{}  score={:.2}  {:?}\n",
                        it.location.file,
                        it.location.start_line,
                        it.location.end_line,
                        it.score,
                        it.source
                    )),
                }
                for reason in &it.why {
                    match reason {
                        Reason::Calls {
                            callee,
                            call_site_line,
                            qualifier,
                        } => {
                            let callee = qualifier
                                .as_ref()
                                .map(|q| format!("{q}.{callee}"))
                                .unwrap_or_else(|| callee.clone());
                            // `call_site_line` is a SOURCE-side line; do NOT pair it with
                            // `it.location.file` (target-side for module_deps) — that would
                            // name the wrong file (holistic-review MAJOR). The target file is
                            // already shown in the item header line above.
                            s.push_str(&format!(
                                "    calls {} @ call-site line {}\n",
                                callee, call_site_line
                            ));
                        }
                        Reason::CalledBy {
                            caller,
                            call_site_line,
                        } => {
                            s.push_str(&format!(
                                "    called by {} @ line {}\n",
                                caller, call_site_line
                            ));
                        }
                        Reason::EnclosingFunction { function } => {
                            s.push_str(&format!("    in {}\n", format_symbol_site(function)));
                        }
                        Reason::Containment { parent } => {
                            s.push_str(&format!(
                                "    contained in {}\n",
                                format_symbol_site(parent)
                            ));
                        }
                        Reason::Resolution { kind } => {
                            s.push_str(&format!("    resolution: {kind}\n"));
                        }
                        Reason::ResolvedImport {
                            module,
                            target_file,
                        } => {
                            s.push_str(&format!("    import {module} -> {target_file}\n"));
                        }
                        Reason::UnresolvedImport { module } => {
                            s.push_str(&format!("    unresolved import {module}\n"));
                        }
                        Reason::Reasoning(ReasoningReason::TaintedBy {
                            source,
                            path_proven,
                            ..
                        }) => {
                            let tag = if *path_proven { " (proven)" } else { "" };
                            s.push_str(&format!(
                                "    tainted by {}{tag}\n",
                                format_symbol_site(source)
                            ));
                        }
                    }
                }
            }
            for w in &ev.warnings {
                if let crate::navigation::types::WarningKind::Reasoning(
                    crate::reasoning::types::ReasoningWarning::InterproceduralBoundary {
                        sink,
                        reason,
                    },
                ) = &w.kind
                {
                    let suffix = reason.map_or_else(String::new, |reason| format!(" ({reason})"));
                    s.push_str(&format!(
                        "  ! Reasoning(InterproceduralBoundary {{ sink: {sink:?} }}): {}{suffix}\n",
                        w.message
                    ));
                } else {
                    s.push_str(&format!("  ! {:?}: {}\n", w.kind, w.message));
                }
            }
            if let Some(graph) = &ev.graph {
                for (i, n) in graph.nodes.iter().enumerate() {
                    match &n.symbol {
                        Some(sym) => s.push_str(&format!(
                            "  [{i}] {}:{} ({})\n",
                            n.location.file,
                            n.location.start_line,
                            format_symbol_label(sym)
                        )),
                        None => s.push_str(&format!(
                            "  [{i}] {}:{}\n",
                            n.location.file, n.location.start_line
                        )),
                    }
                }
                for e in &graph.edges {
                    s.push_str(&format!("  {} --{}--> {}\n", e.from, e.kind, e.to));
                }
            }
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::types::{
        EvidenceItem, Reachability, SanitizerSite, SinkResult, SinkSourceResult, Source,
    };

    #[test]
    fn ambiguous_error_text_lists_candidate_locations_and_disambiguation_hint() {
        let err = QueryError::AmbiguousSymbol {
            candidates: vec![
                SymbolRef::Function {
                    file: "auth.py".into(),
                    name: "helper".into(),
                    start_line: 1,
                    end_line: 4,
                    start_byte: 0,
                    end_byte: 40,
                    ordinal: 0,
                },
                SymbolRef::Function {
                    file: "utils.py".into(),
                    name: "helper".into(),
                    start_line: 10,
                    end_line: 10,
                    start_byte: 0,
                    end_byte: 20,
                    ordinal: 0,
                },
            ],
        };
        let (rendered, code) = render_err(&err, "text");
        assert_eq!(code, 3);
        assert!(rendered.starts_with("error: ambiguous symbol (2 candidates)\n"));
        assert!(rendered.contains("  auth.py:1-4 (fn helper)\n"));
        assert!(rendered.contains("  utils.py:10 (fn helper)\n"));
        assert!(rendered.contains("hint: pass --file <PATH> to disambiguate"));
    }

    #[test]
    fn render_text_includes_symbol_labels_and_taint_verdicts() {
        let sink_sym = SymbolRef::Variable {
            file: "app.py".into(),
            function: "list_users".into(),
            line: 6,
            path: "y".into(),
            access: "use".into(),
            start_byte: 0,
            end_byte: 1,
            ordinal: 0,
        };
        let src_sym = SymbolRef::Variable {
            file: "app.py".into(),
            function: "list_users".into(),
            line: 3,
            path: "x".into(),
            access: "def".into(),
            start_byte: 0,
            end_byte: 1,
            ordinal: 0,
        };
        let ev = Evidence {
            query: "taint_reaches".into(),
            items: vec![EvidenceItem {
                symbol: Some(src_sym.clone()),
                location: Location {
                    file: "app.py".into(),
                    start_line: 3,
                    end_line: 3,
                    start_byte: 0,
                    end_byte: 1,
                },
                score: 1.0,
                source: Source::PrismCpg,
                fallback: false,
                why: vec![Reason::Resolution {
                    kind: "import_member".into(),
                }],
                snippet: None,
            }],
            truncated: false,
            warnings: vec![],
            graph: None,
            reasoning: Some(ReasoningSummary {
                reachability: Some(Reachability::Sanitized),
                per_sink: vec![SinkResult {
                    sink: sink_sym,
                    reachability: Reachability::Sanitized,
                    sources: vec![SinkSourceResult {
                        source: src_sym,
                        reachability: Reachability::Sanitized,
                        reason: None,
                        graph_node: None,
                        sanitizers_present_in_source_fn: vec![],
                        sanitized_by: vec![SanitizerSite {
                            category: "xss".into(),
                            callee_text: "html.escape".into(),
                            file: "app.py".into(),
                            line: 4,
                        }],
                        descent_depth: 0,
                    }],
                    sources_omitted: 0,
                }],
                source_count: 1,
                frontier_count: 2,
                sinks_omitted: 0,
            }),
        };
        let text = render(&ev, "text");
        assert!(text.contains("  verdict: Sanitized\n"), "{text}");
        assert!(
            text.contains("  sink app.py:6 (var y, use in list_users): Sanitized\n"),
            "{text}"
        );
        assert!(
            text.contains("    sanitized by html.escape (xss) @ app.py:4\n"),
            "{text}"
        );
        assert!(
            text.contains("  app.py:3-3  var x (def in list_users)  score=1.00  PrismCpg\n"),
            "{text}"
        );
        assert!(text.contains("    resolution: import_member\n"), "{text}");
    }
}
