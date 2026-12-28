use crate::access_path::ARRAY_FIELD;
use crate::anon_owner::is_package_value_owner_name;
use crate::navigation::types::{
    Evidence, Location, QueryError, Reason, ReasoningReason, ReasoningSummary, SymbolRef,
    SymbolSpans,
};
use std::collections::BTreeSet;

const MAX_TEXT_AMBIGUOUS_CANDIDATES: usize = 20;

pub fn render_err(e: &QueryError, format: &str) -> (String, i32) {
    let rendered = match format {
        "json" => serde_json::to_string_pretty(&serde_json::json!({ "error": e }))
            .unwrap_or_else(|_| "{}".into()),
        _ => format!("error: {}", error_text(e)),
    };
    (rendered, 3)
}

/// Convert serialized `AccessPath { base: "x", fields: ["y", "[]"] }` debug strings into `x.y[]` for
/// human-readable text output without altering the JSON wire representation of `SymbolRef`.
pub fn clean_variable_path(raw: &str) -> String {
    let Some(rest) = raw.strip_prefix("AccessPath { base: \"") else {
        return raw.to_string();
    };
    let Some((base, fields_part)) = rest.split_once("\", fields: [") else {
        return raw.to_string();
    };
    let Some(inner_fields) = fields_part.strip_suffix("] }") else {
        return raw.to_string();
    };
    let mut out = base.to_string();
    if !inner_fields.trim().is_empty() {
        for piece in inner_fields.split(',') {
            let trimmed = piece.trim().trim_matches('"');
            if !trimmed.is_empty() {
                if trimmed != ARRAY_FIELD {
                    out.push('.');
                }
                out.push_str(trimmed);
            }
        }
    }
    out
}

fn symbol_file(sym: &SymbolRef) -> &str {
    match sym {
        SymbolRef::Function { file, .. }
        | SymbolRef::Statement { file, .. }
        | SymbolRef::Variable { file, .. } => file.as_str(),
    }
}

fn format_symbol_label(sym: &SymbolRef) -> String {
    match sym {
        SymbolRef::Function { name, .. } if is_package_value_owner_name(name) => name.clone(),
        SymbolRef::Function { name, .. } => format!("fn {name}"),
        SymbolRef::Statement { kind, .. } => format!("stmt {kind}"),
        SymbolRef::Variable {
            path,
            access,
            function,
            ..
        } => format!("var {} ({access} in {function})", clean_variable_path(path)),
    }
}

fn format_symbol_site(sym: &SymbolRef) -> String {
    match sym {
        SymbolRef::Function {
            file,
            start_line,
            end_line,
            ..
        } => {
            let label = format_symbol_label(sym);
            if start_line == end_line {
                format!("{file}:{start_line} ({label})")
            } else {
                format!("{file}:{start_line}-{end_line} ({label})")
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
        } => format!(
            "{file}:{line} (var {}, {access} in {function})",
            clean_variable_path(path)
        ),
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
                let distinct_files: BTreeSet<&str> = candidates.iter().map(symbol_file).collect();
                if distinct_files.len() == candidates.len() {
                    s.push_str(
                        "\n  hint: pass --file <PATH> (or --location <FILE:LINE>) to disambiguate",
                    );
                } else {
                    s.push_str("\n  hint: pass --location <FILE:LINE> to disambiguate");
                }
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

/// The mark of a way through a React state, in text.
pub fn through_state_mark(through_state: bool) -> &'static str {
    if through_state {
        " (through React state)"
    } else {
        ""
    }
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
                s.push_str(&format!(
                    "    source {}: {:?}{}\n",
                    format_symbol_site(&src.source),
                    src.reachability,
                    through_state_mark(src.through_state)
                ));
                for site in &src.sanitized_by {
                    s.push_str(&format!(
                        "      sanitized by {} ({}) @ {}:{}\n",
                        site.callee_text, site.category, site.file, site.line
                    ));
                }
                if !src.sanitizers_present_in_source_fn.is_empty() && src.sanitized_by.is_empty() {
                    s.push_str(&format!(
                        "      advisory sanitizers in source fn (not proven on path): {}\n",
                        src.sanitizers_present_in_source_fn.join(", ")
                    ));
                }
                if let Some(reason) = &src.reason {
                    s.push_str(&format!("      reason: {reason}\n"));
                }
            }
            if sink_res.sources_omitted > 0 {
                s.push_str(&format!(
                    "    ({} sources omitted)\n",
                    sink_res.sources_omitted
                ));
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

/// Whether the reason after a call line says that the function is only registered there: a handler
/// or callback that the line hands on, and does not call. The text is the field it is handed to.
fn registration(kind: Option<&Reason>) -> Option<String> {
    let Some(Reason::Resolution { kind, field }) = kind else {
        return None;
    };
    let field = field.as_ref().map(|field| format!(", field {field}"));
    matches!(kind.as_str(), "callback_registration" | "framework_entry")
        .then(|| field.unwrap_or_default())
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
                for (index, reason) in it.why.iter().enumerate() {
                    let registration = registration(it.why.get(index + 1));
                    let field = registration.as_deref().unwrap_or_default();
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
                            let (verb, site) = if registration.is_some() {
                                ("registers", "line")
                            } else {
                                ("calls", "call-site line")
                            };
                            s.push_str(&format!(
                                "    {verb} {callee} @ {site} {call_site_line}{field}\n"
                            ));
                        }
                        Reason::CalledBy {
                            caller,
                            call_site_line,
                        } => {
                            let verb = if registration.is_some() {
                                "registered by"
                            } else {
                                "called by"
                            };
                            s.push_str(&format!(
                                "    {verb} {caller} @ line {call_site_line}{field}\n"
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
                        Reason::Resolution { kind, .. } => {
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
                            sanitizers_present_in_source_fn,
                            path_proven,
                            through_state,
                        }) => {
                            let tag = if *path_proven { " (proven)" } else { "" };
                            s.push_str(&format!(
                                "    tainted by {}{tag}{}\n",
                                format_symbol_site(source),
                                through_state_mark(*through_state)
                            ));
                            if !sanitizers_present_in_source_fn.is_empty() && !*path_proven {
                                s.push_str(&format!(
                                    "      advisory sanitizers in source fn (not proven on path): {}\n",
                                    sanitizers_present_in_source_fn.join(", ")
                                ));
                            }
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
mod reason_text_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::types::{
        EvidenceItem, Reachability, SanitizerSite, SinkResult, SinkSourceResult, Source,
    };

    #[test]
    fn ambiguous_error_text_distinguishes_cross_file_and_same_file_and_truncates_at_20() {
        let cross_file = QueryError::AmbiguousSymbol {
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
        let (rendered, code) = render_err(&cross_file, "text");
        assert_eq!(code, 3);
        assert!(rendered.starts_with("error: ambiguous symbol (2 candidates)\n"));
        assert!(rendered.contains("  auth.py:1-4 (fn helper)\n"));
        assert!(rendered.contains("  utils.py:10 (fn helper)\n"));
        assert!(rendered.contains("hint: pass --file <PATH>"));

        // Same-file duplicate methods (e.g. two classes in app.py): `--file` cannot disambiguate!
        let same_file = QueryError::AmbiguousSymbol {
            candidates: vec![
                SymbolRef::Function {
                    file: "app.py".into(),
                    name: "run".into(),
                    start_line: 5,
                    end_line: 8,
                    start_byte: 0,
                    end_byte: 40,
                    ordinal: 0,
                },
                SymbolRef::Function {
                    file: "app.py".into(),
                    name: "run".into(),
                    start_line: 20,
                    end_line: 25,
                    start_byte: 50,
                    end_byte: 90,
                    ordinal: 1,
                },
            ],
        };
        let (same_rendered, _) = render_err(&same_file, "text");
        assert!(
            same_rendered.contains("hint: pass --location <FILE:LINE> to disambiguate")
                && !same_rendered.contains("--file"),
            "{same_rendered}"
        );

        // 21 candidates -> shows 20 and `... and 1 more`.
        let many = QueryError::AmbiguousSymbol {
            candidates: (1..=21)
                .map(|line| SymbolRef::Function {
                    file: format!("f{line}.py"),
                    name: "dup".into(),
                    start_line: line,
                    end_line: line,
                    start_byte: 0,
                    end_byte: 5,
                    ordinal: 0,
                })
                .collect(),
        };
        let (many_rendered, _) = render_err(&many, "text");
        assert!(many_rendered.contains("f20.py:20 (fn dup)"));
        assert!(!many_rendered.contains("f21.py:21"));
        assert!(many_rendered.contains("  ... and 1 more"));
    }

    #[test]
    fn render_text_attributes_mixed_sources_cleans_access_path_and_shows_frontier_sanitizers() {
        let sink_sym = SymbolRef::Variable {
            file: "app.py".into(),
            function: "list_users".into(),
            line: 10,
            path: "AccessPath { base: \"req\", fields: [\"query\"] }".into(),
            access: "Use".into(),
            start_byte: 0,
            end_byte: 1,
            ordinal: 0,
        };
        let raw_src = SymbolRef::Variable {
            file: "app.py".into(),
            function: "list_users".into(),
            line: 2,
            path: "AccessPath { base: \"raw\", fields: [] }".into(),
            access: "Def".into(),
            start_byte: 0,
            end_byte: 1,
            ordinal: 0,
        };
        let clean_src = SymbolRef::Variable {
            file: "app.py".into(),
            function: "list_users".into(),
            line: 3,
            path: "x".into(),
            access: "Def".into(),
            start_byte: 0,
            end_byte: 1,
            ordinal: 0,
        };
        let ev = Evidence {
            query: "taint_reaches".into(),
            items: vec![EvidenceItem {
                symbol: Some(raw_src.clone()),
                location: Location {
                    file: "app.py".into(),
                    start_line: 2,
                    end_line: 2,
                    start_byte: 0,
                    end_byte: 1,
                },
                score: 1.0,
                source: Source::PrismCpg,
                fallback: false,
                why: vec![Reason::Reasoning(ReasoningReason::TaintedBy {
                    source: raw_src.clone(),
                    sanitizers_present_in_source_fn: vec!["bleach.clean".into()],
                    path_proven: false,
                    through_state: false,
                })],
                snippet: None,
                resolution_confidence: None,
            }],
            truncated: false,
            warnings: vec![],
            graph: None,
            reasoning: Some(ReasoningSummary {
                reachability: Some(Reachability::Reached),
                per_sink: vec![SinkResult {
                    sink: sink_sym,
                    reachability: Reachability::Reached,
                    sources: vec![
                        SinkSourceResult {
                            source: raw_src,
                            reachability: Reachability::Reached,
                            reason: None,
                            graph_node: None,
                            sanitizers_present_in_source_fn: vec!["bleach.clean".into()],
                            sanitized_by: vec![],
                            descent_depth: 0,
                            through_state: false,
                        },
                        SinkSourceResult {
                            source: clean_src,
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
                            through_state: false,
                        },
                    ],
                    sources_omitted: 0,
                }],
                source_count: 2,
                frontier_count: 1,
                sinks_omitted: 0,
            }),
        };
        let text = render(&ev, "text");
        assert!(!text.contains("AccessPath {"), "{text}");
        assert!(text.contains("  verdict: Reached\n"), "{text}");
        assert!(
            text.contains("  sink app.py:10 (var req.query, Use in list_users): Reached\n"),
            "{text}"
        );
        assert!(
            text.contains("    source app.py:2 (var raw, Def in list_users): Reached\n"),
            "{text}"
        );
        assert!(
            text.contains("    source app.py:3 (var x, Def in list_users): Sanitized\n"),
            "{text}"
        );
        assert!(
            text.contains("      sanitized by html.escape (xss) @ app.py:4\n"),
            "{text}"
        );
        assert!(
            text.contains("advisory sanitizers in source fn (not proven on path): bleach.clean"),
            "{text}"
        );
    }
}
