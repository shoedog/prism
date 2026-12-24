use super::*;

pub(super) fn empty_exact_hint(kind: &NavigationViewKind) -> Option<&'static str> {
    match kind {
        NavigationViewKind::Callers { depth: 1.., confidence: CallConfidence::Exact } =>
            Some("No statically resolved callers found. You can retry with confidence=\"all\" to include name-only matches."),
        NavigationViewKind::Callees { depth: 1.., confidence: CallConfidence::Exact, .. } =>
            Some("No statically resolved callees found. You can retry with confidence=\"all\" to include name-only matches."),
        _ => None,
    }
}

pub(super) fn render_markdown(view: &EvidenceView, short_cut: bool) -> String {
    let mut out = String::new();
    out.push_str("# Prism Evidence\n");
    let shown = view.summary.visible_items;
    let total = view.summary.total_items;
    let count = format!("items: {shown} of {total}");
    let status = match &view.cut_advice {
        Some(advice) if short_cut => {
            let advice = advice
                .strip_prefix("Set ")
                .and_then(|value| value.strip_suffix('.'))
                .unwrap_or(advice);
            format!("Shown {shown}/{total}. {advice}")
        }
        Some(advice) => format!("{count} shown. {advice}"),
        None if view.summary.truncated => format!("{count}\ntruncated: true"),
        None => count,
    };
    let profile = if short_cut {
        view.profile.clone()
    } else {
        format!("`{}`", view.profile)
    };
    out.push_str(&format!(
        "query: `{}`\nprofile: {profile}\n{status}\nfiles: {}\ntrust: exact={} name_only={} fallback={} unresolved={} heuristic={}\ncode: production={} test={}\n",
        view.query,
        view.summary.visible_files,
        view.summary.exact,
        view.summary.name_only,
        view.summary.fallback,
        view.summary.unresolved,
        view.summary.heuristic,
        view.summary.production,
        view.summary.test
    ));
    if let Some(hint) = view.empty_exact_hint {
        out.push_str(hint);
        out.push('\n');
    }
    if !view.warnings.is_empty() {
        out.push_str("\n## Warnings\n");
        for warning in &view.warnings {
            out.push_str(&format!("- {}\n", warning.message));
        }
    }
    if let Some(graph) = &view.graph {
        out.push_str("\n## Graph\n");
        out.push_str(&format!(
            "nodes: {} of {}, edges: {} of {}\n",
            graph.visible_nodes,
            graph.total_nodes,
            graph.edges_shown.len(),
            graph.edges
        ));
        for node in &graph.nodes {
            out.push_str(&format!(
                "- `{}` {} code={}\n",
                node.loc,
                symbol_at(node.symbol.as_deref(), &node.location),
                node.code.role
            ));
        }
        if !graph.edges_shown.is_empty() {
            out.push_str("\n### Edges\n");
            for edge in &graph.edges_shown {
                let from = &graph.nodes[edge.from];
                let to = &graph.nodes[edge.to];
                out.push_str(&format!(
                    "- `{}`{} -> `{}`{} ({})\n",
                    from.loc,
                    edge_symbol(from),
                    to.loc,
                    edge_symbol(to),
                    edge.kind
                ));
            }
        }
    }
    let mut ungrouped = view
        .items
        .iter()
        .chain(
            view.groups
                .iter()
                .filter(|group| group.item_count == 1)
                .flat_map(|group| &group.items),
        )
        .peekable();
    if ungrouped.peek().is_some() {
        out.push_str("\n## Items\n");
        for item in ungrouped {
            render_markdown_item(&mut out, item);
        }
    }
    for group in view.groups.iter().filter(|group| group.item_count > 1) {
        let trust = markdown_trust_counts(&group.trust);
        let code = markdown_code_counts(&group.code);
        let counts = join_non_empty([trust.as_str(), code.as_str()]);
        let key = if view.meta.group_by == GroupPolicy::Symbol.as_str() {
            group
                .key
                .rsplit_once(" @ ")
                .map_or(group.key.as_str(), |(name, _)| name)
        } else {
            group.key.as_str()
        };
        out.push_str(&format!(
            "\n## {key} (items={} files={} {counts})\n",
            group.item_count, group.file_count
        ));
        for item in &group.items {
            render_markdown_item(&mut out, item);
        }
    }
    if !view.next_queries.is_empty() {
        out.push_str("\n## Next Queries\n");
        for query in &view.next_queries {
            out.push_str(&format!(
                "- {} reason={} {}\n",
                query.tool, query.reason, query.arguments
            ));
        }
    }
    out
}

fn markdown_trust_counts(counts: &TrustCounts) -> String {
    let mut parts = Vec::new();
    if counts.exact > 0 {
        parts.push(format!("exact={}", counts.exact));
    }
    if counts.name_only > 0 {
        parts.push(format!("name_only={}", counts.name_only));
    }
    if counts.fallback > 0 {
        parts.push(format!("fallback={}", counts.fallback));
    }
    if counts.unresolved > 0 {
        parts.push(format!("unresolved={}", counts.unresolved));
    }
    if counts.heuristic > 0 {
        parts.push(format!("heuristic={}", counts.heuristic));
    }
    parts.join(" ")
}

fn markdown_code_counts(counts: &CodeCounts) -> String {
    let mut parts = Vec::new();
    if counts.production > 0 {
        parts.push(format!("production={}", counts.production));
    }
    if counts.test > 0 {
        parts.push(format!("test={}", counts.test));
    }
    parts.join(" ")
}

fn join_non_empty<const N: usize>(parts: [&str; N]) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_markdown_item(out: &mut String, item: &ViewItem) {
    out.push_str(&format!(
        "- `{}` {} score={:.2}; trust={}; code={}; {}\n",
        item.loc,
        symbol_at(item.symbol.as_deref(), &item.location),
        item.score,
        item.trust,
        item.code.role,
        reason_at(item)
    ));
    if let Some(snippet) = &item.snippet {
        out.push_str("  ");
        out.push_str(snippet);
        out.push('\n');
    }
}

fn symbol_at<'a>(label: Option<&'a str>, location: &ViewLocation) -> &'a str {
    let label = label.unwrap_or("");
    let at = format!(" @ {}:{}", location.file, location.start_line);
    label.strip_suffix(&at).unwrap_or(label)
}

fn reason_at(item: &ViewItem) -> std::borrow::Cow<'_, str> {
    if !item.reasons.first().is_some_and(|reason| {
        reason.file.as_deref() == Some(item.location.file.as_str())
            && reason.line == Some(item.location.start_line)
    }) {
        return item.reason.as_str().into();
    }
    let at = format!(" @ {}:{}", item.location.file, item.location.start_line);
    if let Some((head, tail)) = item.reason.split_once(&at) {
        if tail.is_empty() || tail.starts_with([' ', ';']) {
            return format!("{head}{tail}").into();
        }
    }
    item.reason.as_str().into()
}

fn edge_symbol(node: &ViewNode) -> String {
    node.symbol.as_ref().map_or_else(String::new, |label| {
        format!(" {}", symbol_at(Some(label), &node.location))
    })
}
