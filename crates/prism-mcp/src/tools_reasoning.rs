use super::error::query_error_result;
use super::input::{parse_taint_reaches, SeedInput, TwoViewFormat, Verbosity as InputVerbosity};
use super::output::{shape_result, McpToolResult, Verbosity};
use super::registry::{ToolAnnotations, ToolContext, ToolDescriptor, ToolRegistry};
use super::tool_schemas::taint_reaches_schema;
use prism::navigation::types::Evidence;
use prism::reasoning::seeds::SeedSpec;

const SNAPSHOT_HEDGE: &str = "Snapshot details: see server instructions.";

pub fn register_all(r: &mut ToolRegistry) {
    r.register(tool_with_handler(
        "taint_reaches",
        "Taint Reaches",
        "Traces taint to a frontier or to per-sink Reached, BoundaryExited, Sanitized, or NotReached verdicts. Sanitized means the witness passes through a recognized sanitizer. An advisory Cleansed warning leaves a reached witness Reached. Do NOT use for call hierarchy or module dependencies. Example: {\"sources\":[{\"kind\":\"loc\",\"file\":\"app.py\",\"line\":2}],\"sinks\":[{\"kind\":\"loc\",\"file\":\"app.py\",\"line\":4}]}.",
        taint_reaches_schema(),
        Box::new(taint_reaches),
    ));
}

fn tool_with_handler(
    name: &'static str,
    title: &str,
    description: &str,
    input_schema: serde_json::Value,
    handler: Box<super::registry::ToolHandler>,
) -> ToolDescriptor {
    ToolDescriptor {
        name,
        description: format!("{description} {SNAPSHOT_HEDGE}"),
        input_schema,
        annotations: ToolAnnotations::read_only(title),
        runtime_behavior: None,
        handler,
    }
}

fn taint_reaches(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_taint_reaches(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let sources = input
        .sources
        .iter()
        .map(seed_spec)
        .collect::<Vec<SeedSpec>>();
    let sinks = input
        .sinks
        .as_ref()
        .map(|sinks| sinks.iter().map(seed_spec).collect::<Vec<SeedSpec>>());
    let evidence = match prism::reasoning::taint_reaches::taint_reaches(
        ctx.session,
        &sources,
        sinks.as_deref(),
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let verbosity = output_verbosity(input.verbosity);
    if input.view.format == TwoViewFormat::AgentMarkdown {
        return crate::reasoning_view::shape(
            ctx,
            evidence,
            input.max_results,
            input.view.max_view_bytes,
            verbosity,
        );
    }
    let (clipped, total, max_results_clipped) =
        clip_taint_reaches(evidence.clone(), input.max_results);
    let limit = max_results_clipped.then_some((input.max_results, total));
    let result = crate::cut_recovery::advise_json(
        |retry, budget| {
            let (clipped, max_results_clipped) = if let Some(limit) = retry {
                let (evidence, _, clipped) = clip_taint_reaches(evidence.clone(), limit);
                (evidence, clipped)
            } else {
                (clipped.clone(), max_results_clipped)
            };
            shape_result(
                clipped,
                total,
                max_results_clipped,
                verbosity,
                budget,
                ctx.structured_content_mode,
            )
        },
        limit,
        crate::cut_recovery::taint_narrow(sinks.is_some()),
        ctx.cap,
        ctx.structured_content_mode,
    );
    super::concise_shape::apply_concise_shape(result, verbosity, ctx.concise_shape_mode)
}

fn seed_spec(seed: &SeedInput) -> SeedSpec {
    match seed {
        SeedInput::Symbol { name, file } => SeedSpec::Symbol {
            name: name.clone(),
            file: file.clone(),
        },
        SeedInput::Loc { file, line } => SeedSpec::Loc {
            file: file.clone(),
            line: *line,
        },
    }
}

pub(crate) fn clip_taint_reaches(
    mut evidence: Evidence,
    max_results: usize,
) -> (Evidence, usize, bool) {
    if evidence
        .reasoning
        .as_ref()
        .is_some_and(|reasoning| !reasoning.per_sink.is_empty())
    {
        let total_sinks = evidence
            .reasoning
            .as_ref()
            .map(|reasoning| reasoning.per_sink.len())
            .unwrap_or(0);
        let retained = max_results.min(total_sinks);
        if retained < total_sinks {
            if let Some(reasoning) = &mut evidence.reasoning {
                reasoning.truncate_sinks(retained);
            }
        }
        return (evidence, total_sinks, retained < total_sinks);
    }

    let total = evidence.items.len();
    let retained = max_results.min(total);
    evidence.items.truncate(retained);
    (evidence, total, retained < total)
}

fn output_verbosity(verbosity: InputVerbosity) -> Verbosity {
    match verbosity {
        InputVerbosity::Concise => Verbosity::Concise,
        InputVerbosity::Detailed => Verbosity::Detailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn taint_reaches_description_hedges_to_instructions_not_full_notice() {
        let registry = ToolRegistry::all_v1();
        let desc = &registry.get("taint_reaches").unwrap().description;
        assert!(
            desc.contains("see server instructions"),
            "taint_reaches description must hedge to server instructions: {desc}"
        );
        assert!(
            !desc.contains("repository snapshot loaded when prism-mcp started"),
            "taint_reaches description must NOT duplicate the full snapshot notice text: {desc}"
        );
    }

    #[test]
    fn taint_reaches_witness_ok() {
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def f():\n    user = input()\n    value = user\n    sink(value)\n",
        )]);
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "sources":[{"kind":"loc","file":"app.py","line":2}],
                "sinks":[{"kind":"loc","file":"app.py","line":4}],
                "format":"canonical_json",
                "verbosity":"detailed"
            }),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["reasoning"]["reachability"], "Reached");
        assert!(value["graph"]["nodes"]
            .as_array()
            .is_some_and(|nodes| !nodes.is_empty()));
    }

    #[test]
    fn taint_reaches_witness_sanitized_verdict_carries_site_and_witness_step() {
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def f():\n    user = input()\n    safe = html.escape(user)\n    sink(safe)\n",
        )]);
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "sources":[{"kind":"loc","file":"app.py","line":2}],
                "sinks":[{"kind":"loc","file":"app.py","line":4}],
                "format":"canonical_json",
                "verbosity":"detailed"
            }),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["reasoning"]["reachability"], "Sanitized");
        let source = &value["reasoning"]["per_sink"][0]["sources"][0];
        assert_eq!(source["reachability"], "Sanitized");
        assert_eq!(source["sanitized_by"][0]["callee_text"], "html.escape");
        assert_eq!(source["sanitized_by"][0]["category"], "xss");
        assert_eq!(source["sanitized_by"][0]["line"], 3);
        assert!(
            value["graph"]["edges"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["kind"] == "SanitizedBy"),
            "{value}"
        );
    }

    #[test]
    fn taint_reaches_witness_descent_pins_edge_kind_and_depth() {
        // P14 T10: pin the wire shape for an Exact-gated descent hop the SAME way the pre-existing
        // "SanitizedBy" pin above pins that edge kind — `graph.edges` must carry a `"CallDescent"`
        // edge and the reached source must carry `descent_depth == 1`.
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    g(user)\n",
        )]);
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "sources":[{"kind":"loc","file":"app.py","line":5}],
                "sinks":[{"kind":"loc","file":"app.py","line":2}],
                "format":"canonical_json",
                "verbosity":"detailed"
            }),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["reasoning"]["reachability"], "Reached");
        let source = &value["reasoning"]["per_sink"][0]["sources"][0];
        assert_eq!(source["reachability"], "Reached");
        assert_eq!(source["descent_depth"], 1);
        assert!(
            value["graph"]["edges"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["kind"] == "CallDescent"),
            "{value}"
        );
    }

    #[test]
    fn taint_reaches_descent_depth_is_omitted_from_wire_when_zero() {
        // P14 S5 byte-compat gate: an intra-function reached verdict (no descent hop at all) must
        // NOT carry a `descent_depth` key on the wire — `#[serde(skip_serializing_if)]` keeps every
        // pre-P14 output byte-identical.
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def f():\n    user = input()\n    value = user\n    sink(value)\n",
        )]);
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "sources":[{"kind":"loc","file":"app.py","line":2}],
                "sinks":[{"kind":"loc","file":"app.py","line":4}],
                "format":"canonical_json",
                "verbosity":"detailed"
            }),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["reasoning"]["reachability"], "Reached");
        let source = &value["reasoning"]["per_sink"][0]["sources"][0];
        assert!(
            source.get("descent_depth").is_none(),
            "descent_depth must be omitted (not `0`) on the wire when there is no descent: {value}"
        );
    }

    #[test]
    fn taint_reaches_canonical_concise_slims_frontier_items() {
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def f():\n    user = input()\n    a = user\n    b = a\n",
        )]);
        let ctx = ToolContext::new(
            &s,
            crate::output::resolve_cap(),
            crate::concise_shape::ConciseShapeMode::Slim,
            crate::output::StructuredContentMode::default(),
        );
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ctx,
            &json!({"format":"canonical_json","sources":[{"kind":"loc","file":"app.py","line":2}]}),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let item = &value["items"][0];
        assert!(item["symbol"]["Variable"].get("start_byte").is_none());
        assert!(item["symbol"]["Variable"].get("ordinal").is_none());
        assert!(!item.as_object().unwrap().contains_key("snippet"));
    }

    #[test]
    fn taint_reaches_frontier_max_results_clips_items() {
        let s = crate::tools::test_support::session(&[(
            "app.py",
            "def f():\n    user = input()\n    a = user\n    b = a\n",
        )]);
        let out = (ToolRegistry::all_v1().get("taint_reaches").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"format":"canonical_json","sources":[{"kind":"loc","file":"app.py","line":2}],"max_results":1}),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["items"].as_array().unwrap().len(), 1);
        assert_eq!(value["truncated"], true);
    }
}
