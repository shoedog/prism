use super::{
    prune_graph_to_reasoning, retain_edge, retain_visible_source_warnings, retained_count,
    Verbosity,
};
use prism::navigation::types::{Evidence, Warning, WarningKind};

pub(crate) fn project_evidence(
    ev: &Evidence,
    retained: usize,
    total: usize,
    max_results_clipped: bool,
    verbosity: Verbosity,
    source_retained: Option<usize>,
    force_compact_reasoning: bool,
) -> Evidence {
    let original_n = retained_count(ev);
    let mut shaped = ev.clone();
    shaped.items.truncate(retained);

    let mut source_clipped = false;
    if shaped
        .reasoning
        .as_ref()
        .is_some_and(|reasoning| !reasoning.per_sink.is_empty())
    {
        if let Some(reasoning) = &mut shaped.reasoning {
            reasoning.truncate_sinks(retained);
            let source_limit =
                source_retained.or_else(|| (retained < original_n).then_some(retained.max(1)));
            if let Some(source_limit) = source_limit {
                source_clipped = reasoning
                    .per_sink
                    .iter()
                    .any(|sink| source_limit < sink.sources.len());
                reasoning.truncate_sources(source_limit);
            }
            if matches!(verbosity, Verbosity::Concise) || force_compact_reasoning || source_clipped
            {
                reasoning.compact_non_verdict_detail();
            }
        }
        if source_clipped {
            retain_visible_source_warnings(&mut shaped);
        }
        if matches!(verbosity, Verbosity::Concise) || force_compact_reasoning || source_clipped {
            shaped.graph = None;
        } else {
            prune_graph_to_reasoning(&mut shaped);
        }
    } else if let Some(graph) = &mut shaped.graph {
        let kept = retained.min(graph.nodes.len());
        graph.nodes.truncate(kept);
        graph.edges = graph
            .edges
            .iter()
            .filter_map(|edge| retain_edge(edge, kept))
            .collect();
        if let Some(reasoning) = &mut shaped.reasoning {
            reasoning.repair_after_clip(kept);
        }
    }

    let adapter_clipped =
        max_results_clipped || retained < original_n || source_clipped || force_compact_reasoning;
    // Compose with the query's own truncation rather than clobbering it (round-6 MAJOR): a future nav
    // query may set truncated/ResultTruncated itself; don't reset it to false or drop its warning.
    shaped.truncated = ev.truncated || adapter_clipped;
    if adapter_clipped {
        // The adapter's own clip is authoritative (carries retained/total/detail state); replace
        // earlier adapter ResultTruncated warnings so max_results and byte-cap passes cannot emit
        // conflicting "showing N of M" counts.
        shaped
            .warnings
            .retain(|warning| warning.kind != WarningKind::ResultTruncated);
        let unit = if ev
            .reasoning
            .as_ref()
            .is_some_and(|summary| !summary.per_sink.is_empty())
        {
            "sinks"
        } else if ev.graph.is_some() {
            "nodes"
        } else {
            match_unit(&ev.query)
        };
        shaped.warnings.push(result_truncated_warning(
            unit,
            retained,
            total,
            source_clipped,
            max_results_clipped,
            retained < original_n,
            force_compact_reasoning,
        ));
    }
    // else: leave the query's own warnings (including any ResultTruncated) intact.

    shaped
}

fn result_truncated_warning(
    unit: &str,
    retained: usize,
    total: usize,
    source_clipped: bool,
    max_results_clipped: bool,
    cap_clipped: bool,
    detail_clipped: bool,
) -> Warning {
    let detail = match (source_clipped, detail_clipped) {
        (true, _) => "; per-sink source detail was truncated to fit the server result cap",
        (false, true) => "; witness detail was truncated to fit the server result cap",
        _ => "",
    };
    let cause = match (max_results_clipped, cap_clipped) {
        (true, true) => " after max_results and the server result cap",
        (true, false) => " after max_results",
        (false, true) => " after the server result cap",
        _ => "",
    };
    Warning {
        kind: WarningKind::ResultTruncated,
        message: format!("showing {retained} of {total} {unit}{cause}{detail}."),
        location: None,
    }
}

pub(crate) fn match_unit(query: &str) -> &'static str {
    if query.starts_with("callers:") || query.starts_with("callees:") {
        "matches"
    } else {
        "items"
    }
}
