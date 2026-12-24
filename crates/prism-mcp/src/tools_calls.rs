use super::*;

pub(super) fn nav_callers(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callers(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let (mut evidence, mut sites, filtered) = match queries::callers_with_sites(
        ctx.session,
        symbol,
        file,
        location.as_deref(),
        input.depth,
        input.confidence == CallConfidence::Exact,
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let raw = (input.view.format == crate::input::ViewFormat::AgentMarkdown
        && input.view.profile != crate::input::EvidenceProfile::Audit)
        .then(|| evidence.clone());
    if raw.is_some() {
        crate::evidence_view::dedup_callers(&mut evidence.items, &mut sites);
    }
    let raw_clipped = raw
        .as_ref()
        .map(|raw| clip_flat(raw.clone(), input.max_results));
    let (canonical, total, max_results_clipped) = clip_flat(evidence.clone(), input.max_results);
    shape_navigation_result_with_reserve(
        ctx.session,
        &evidence,
        canonical,
        total,
        0,
        max_results_clipped,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        NavigationViewKind::Callers {
            depth: input.depth,
            confidence: input.confidence,
        },
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
        ViewDetails::Calls {
            sites: &sites,
            filtered,
            wire: raw.as_ref().zip(raw_clipped.as_ref()),
        },
    )
}

pub(super) fn nav_callees(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callees(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let view_kind = NavigationViewKind::Callees {
        depth: input.depth,
        seed_file: seed_file(&input.seed),
        confidence: input.confidence,
    };
    let (symbol, file, location) = input.seed.to_triple();
    let (evidence, sites, filtered) = match queries::callees_with_sites(
        ctx.session,
        symbol,
        file,
        location.as_deref(),
        input.depth,
        input.confidence == CallConfidence::Exact,
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let (canonical, total, max_results_clipped) = clip_flat(evidence.clone(), input.max_results);
    shape_navigation_result_with_reserve(
        ctx.session,
        &evidence,
        canonical,
        total,
        0,
        max_results_clipped,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        view_kind,
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
        ViewDetails::Calls {
            sites: &sites,
            filtered,
            wire: None,
        },
    )
}
