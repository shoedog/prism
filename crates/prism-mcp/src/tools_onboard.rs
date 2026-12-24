use crate::freshness::FreshnessShape;
use crate::input::{parse_module_deps, parse_onboard, TwoViewFormat, MAX_VIEW_BYTES_CAP};
use crate::output::{shape_structured_value, McpToolResult};
use crate::registry::{ToolAnnotations, ToolContext, ToolDescriptor, ToolRegistry};
use crate::view_fit::{fit_notice, fitted_prefix, markdown_result, size_error, ViewBudget};
use prism::navigation::onboarding::{self, inline_code, ProjectOverview};
use serde_json::{json, Value};
use std::fmt::Write;

pub(crate) fn register(registry: &mut ToolRegistry) {
    registry.register(ToolDescriptor {
        name: "nav_onboard",
        description: "Summarizes files, modules and call resolution. Do NOT use for individual call sites. Example: {}. Snapshot details: see server instructions.".into(),
        input_schema: crate::tool_schemas::onboard_schema(),
        annotations: ToolAnnotations::read_only("Project Overview"),
        runtime_behavior: None,
        handler: Box::new(onboard),
    });
}

fn onboard(ctx: &ToolContext<'_>, args: &Value) -> McpToolResult {
    let options = match parse_onboard(args) {
        Ok(options) => options,
        Err(error) => return error.into_result(),
    };
    let report = match onboarding::build_report(ctx.session) {
        Ok(report) => report,
        Err(_) => return size_error(ctx.cap, "Could not build the project overview. Check that the repository still exists and is readable."),
    };
    let structured = serde_json::to_value(&report).expect("ProjectOverview serializes");
    if options.format == TwoViewFormat::CanonicalJson {
        let mut result = shape_structured_value(structured, ctx.cap, ctx.structured_content_mode);
        if result.is_error {
            return over_cap(ctx.cap);
        }
        result.freshness_shape = FreshnessShape::ProjectOverview;
        return result;
    }

    let total = report.modules.connected.len();
    let connected = report.modules.nodes - report.modules.isolated_files;
    let connected_note = if connected > total {
        format!(" ({connected} connected modules)")
    } else {
        String::new()
    };
    let hints = next_queries(&report);
    let budget = |max: usize| {
        ViewBudget::new(
            ctx.cap,
            max.saturating_sub(ctx.view_text_reserve),
            ctx.structured_content_mode,
        )
    };
    let compose = |text, cut| {
        markdown_result(
            &structured,
            ctx.cap,
            FreshnessShape::ProjectOverview,
            text,
            cut,
        )
    };
    let fit = |max, advice: &str| {
        let budget = budget(max);
        let with_hints = compose(
            format!(
                "{}\n{hints}",
                onboarding::render_overview(&report, total, false)
            ),
            false,
        );
        if budget.fits(&with_hints) {
            return Some((total, true, with_hints));
        }
        fitted_prefix(total, |shown| {
            let mut text = onboarding::render_overview(&report, shown, false);
            writeln!(text, "\nShowing {shown} of {total} ranked modules{connected_note}. Suggested queries omitted. {advice}").unwrap();
            let result = compose(text, true);
            budget.fits(&result).then_some((shown, false, result))
        })
    };
    let raise = "Set max_view_bytes=80000.";
    let narrower = "Use nav_repo_map for module structure.";
    if let Some((shown, with_hints, mut result)) = fit(options.max_view_bytes, raise) {
        if !with_hints
            && !(options.max_view_bytes < MAX_VIEW_BYTES_CAP
                && fit(MAX_VIEW_BYTES_CAP, raise)
                    .is_some_and(|(more, hints, _)| more > shown || hints))
        {
            // Try the actual recovery text against the budget as well.
            if let Some((_, _, retry)) = fit(options.max_view_bytes, narrower) {
                result = retry;
            } else {
                return notice(
                    ctx,
                    options.max_view_bytes,
                    fit(MAX_VIEW_BYTES_CAP, raise).is_some(),
                    compose(String::new(), true),
                );
            }
        }
        return result;
    }

    notice(
        ctx,
        options.max_view_bytes,
        fit(MAX_VIEW_BYTES_CAP, raise).is_some(),
        compose(String::new(), true),
    )
}

fn next_queries(report: &ProjectOverview) -> String {
    let mut text =
        "## Suggested next queries\n\n- `nav_repo_map {\"max_results\":20}`\n".to_owned();
    if let Some(module) = report.modules.connected.first() {
        let args = json!({"file":module.file});
        if parse_module_deps(&args).is_ok() {
            writeln!(
                text,
                "- {}",
                inline_code(&format!("nav_module_deps {args}"))
            )
            .unwrap();
        }
    }
    text
}

fn notice(
    ctx: &ToolContext<'_>,
    max: usize,
    can_raise: bool,
    result: McpToolResult,
) -> McpToolResult {
    let budget = ViewBudget::new(ctx.cap, max, ctx.structured_content_mode);
    let advice = if max < MAX_VIEW_BYTES_CAP && can_raise {
        "Set max_view_bytes=80000."
    } else {
        "Use nav_repo_map for module structure."
    };
    fit_notice(
        result,
        budget,
        &[
            format!("0 of 1 project overviews shown. {advice}"),
            "Overview omitted.".into(),
        ],
    )
    .unwrap_or_else(|| over_cap(ctx.cap))
}

fn over_cap(cap: usize) -> McpToolResult {
    size_error(
        cap,
        "Project overview exceeds the size cap. Request nav_repo_map for module structure.",
    )
}
