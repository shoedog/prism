use crate::freshness::{apply_freshness_report, FreshnessReport};
use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
use crate::registry::{ToolContext, ToolRegistry};
use serde_json::{json, Value};

fn with_repo(test: impl FnOnce(&ToolContext<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("fixture ## Freshness");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("util.py"), "def helper():\n    return 1\n").unwrap();
    std::fs::write(
        root.join("app.py"),
        "from util import helper\n\ndef f():\n    user = input()\n    value = user\n    sink(value)\n    sink(user)\n    helper()\n",
    )
    .unwrap();
    let mut config = crate::session::ServerConfig::new(root);
    config.cache = crate::session::CacheMode::NoCache;
    let provider = crate::session::SessionProvider::bootstrap(&config).unwrap();
    test(&ToolContext::new(
        provider.session(),
        80_000,
        Default::default(),
        OmitDefaultPath,
    ));
}

fn call(ctx: &ToolContext<'_>, tool: &str, args: Value) -> crate::output::McpToolResult {
    let registry = ToolRegistry::all_v1();
    let Some(tool) = registry.get(tool) else {
        panic!("missing tool {tool}")
    };
    (tool.handler)(ctx, &args)
}

fn witness() -> Value {
    json!({"sources":[{"kind":"loc","file":"app.py","line":4}],
           "sinks":[{"kind":"loc","file":"app.py","line":6},
                    {"kind":"loc","file":"app.py","line":7}]})
}

#[test]
fn onboard_defaults_to_markdown_and_suggests_queries() {
    with_repo(|ctx| {
        let out = call(ctx, "nav_onboard", json!({}));
        assert!(!out.is_error, "{}", out.content_text);
        assert!(out.content_text.starts_with("# Prism project overview"));
        assert!(out.content_text.contains("nav_repo_map"));
        assert!(out.content_text.contains("nav_module_deps"));
        assert!(out
            .to_call_tool_result_value(OmitDefaultPath)
            .get("structuredContent")
            .is_none());
        assert_eq!(
            out.to_call_tool_result_value(Always)["structuredContent"]["project"],
            "fixture ## Freshness"
        );
    });
}

#[test]
fn onboard_stale_warning_keeps_its_type_in_both_formats() {
    with_repo(|ctx| {
        for format in ["agent_markdown", "canonical_json"] {
            let mut out = call(ctx, "nav_onboard", json!({"format":format}));
            assert!(!out.is_error, "{}", out.content_text);
            let report = FreshnessReport::from_changed_paths(["edited.py".into()]);
            apply_freshness_report(&mut out, &report, 80_000);
            let once = out.content_text.clone();
            apply_freshness_report(&mut out, &report, 80_000);
            assert_eq!(out.content_text, once);
            let structured = out.structured.unwrap();
            let warnings = structured["warnings"].as_array().unwrap();
            assert!(warnings.iter().all(Value::is_string));
            assert_eq!(
                warnings
                    .iter()
                    .filter(|w| w.as_str().unwrap().starts_with("MCP index may be stale;"))
                    .count(),
                1
            );
            if format == "canonical_json" {
                assert_eq!(serde_json::from_str::<Value>(&once).unwrap(), structured);
            } else {
                assert!(once.contains("fixture ## Freshness"));
                assert!(once.contains("## Suggested next queries"));
                assert_eq!(once.matches("\n## Freshness\n").count(), 1);
            }
        }
    });
}

#[test]
fn two_format_tools_validate_view_arguments() {
    with_repo(|ctx| {
        for tool in ["taint_reaches", "nav_onboard"] {
            let base = if tool == "taint_reaches" {
                witness()
            } else {
                json!({})
            };
            let mut valid = base.clone();
            valid["max_view_bytes"] = json!(80_000);
            let out = call(ctx, tool, valid);
            assert!(!out.is_error, "{tool}: {}", out.content_text);
            for (key, value) in [
                ("format", json!("agent_json")),
                ("format", json!(3)),
                ("max_view_bytes", json!(0)),
                ("max_view_bytes", json!(80_001)),
                ("max_view_bytes", json!("2000")),
                ("profile", json!("dependencies")),
            ] {
                let mut args = base.clone();
                args[key] = value;
                assert!(call(ctx, tool, args).is_error, "{tool}: {key}");
            }
            let mut args = base;
            args["format"] = json!("canonical_json");
            args["max_view_bytes"] = json!(2000);
            assert!(call(ctx, tool, args).is_error, "{tool}");
        }
    });
}

#[test]
fn witness_default_detailed_and_canonical_views() {
    with_repo(|ctx| {
        let mut args = witness();
        let concise = call(ctx, "taint_reaches", args.clone());
        assert!(
            concise.content_text.contains("Verdict: Reached"),
            "{}",
            concise.content_text
        );
        assert!(concise.content_text.contains("verbosity=\"detailed\""));
        assert!(!concise.content_text.contains("### Witness evidence"));
        assert!(!concise.content_text.contains("descent depth"));
        assert!(concise.structured.unwrap().get("graph").is_none());
        args["verbosity"] = json!("detailed");
        let detailed = call(ctx, "taint_reaches", args.clone());
        assert!(detailed.content_text.contains("### Witness evidence"));
        assert!(detailed.content_text.contains(" → "));
        assert!(detailed.structured.as_ref().unwrap()["graph"]["edges"].is_array());
        for mode in [Always, OmitDefaultPath] {
            assert_eq!(
                detailed
                    .to_call_tool_result_value(mode)
                    .get("structuredContent")
                    .is_some(),
                mode == Always
            );
        }
        args["format"] = json!("canonical_json");
        let canonical = call(ctx, "taint_reaches", args);
        assert!(!canonical.is_error, "{}", canonical.content_text);
        assert_eq!(
            serde_json::from_str::<Value>(&canonical.content_text).unwrap()["reasoning"]
                ["reachability"],
            "Reached"
        );
    });
}

#[test]
fn witness_result_limit_marks_aggregate_unavailable() {
    with_repo(|ctx| {
        let mut args = witness();
        args["max_results"] = json!(1);
        let out = call(ctx, "taint_reaches", args);
        assert!(out
            .content_text
            .contains("Partial result — aggregate unavailable"));
        assert!(out.content_text.contains("Showing 1 of 2 sinks"));
        assert!(out.content_text.contains("Set max_results=2."));
        assert!(!out.content_text.contains("Verdict: Reached"));
    });
}

#[test]
fn frontier_and_tiny_answers_explain_what_is_missing() {
    with_repo(|ctx| {
        let mut args = witness();
        args.as_object_mut().unwrap().remove("sinks");
        args["max_results"] = json!(1);
        let out = call(ctx, "taint_reaches", args);
        assert!(out.content_text.starts_with("# Taint frontier"));
        assert!(out.content_text.contains("Set max_results="));
        assert!(!out.content_text.contains("NotReached"));
        for tool in ["taint_reaches", "nav_onboard"] {
            let mut args = if tool == "taint_reaches" {
                witness()
            } else {
                json!({})
            };
            args["max_view_bytes"] = json!(98);
            let out = call(ctx, tool, args.clone());
            assert!(!out.is_error, "{}", out.content_text);
            assert!(out.content_text.len() <= 98);
            assert!(out.content_text.contains("Set max_view_bytes=80000."));
            assert!(!out.content_text.contains("structuredContent"));
            if tool == "taint_reaches" {
                assert!(out.content_text.contains("Verdict"));
                assert!(!out.content_text.contains("NotReached"));
            }
            args["max_view_bytes"] = json!(1);
            assert!(call(ctx, tool, args).is_error);
        }
    });
}

#[test]
fn schemas_and_instructions_advertise_both_markdown_tools() {
    let registry = ToolRegistry::all_v1();
    assert_eq!(registry.list().len(), 10);
    for name in ["nav_onboard", "taint_reaches"] {
        let tool = registry.get(name).unwrap();
        let props = &tool.input_schema["properties"];
        assert_eq!(
            props["format"]["enum"],
            json!(["canonical_json", "agent_markdown"])
        );
        assert_eq!(props["max_view_bytes"]["default"], 32_000);
        assert_eq!(
            props["max_view_bytes"]["description"],
            "Leave out unless an answer says that it was clipped."
        );
    }
    assert!(registry
        .get("taint_reaches")
        .unwrap()
        .description
        .contains("An advisory Cleansed warning leaves a reached witness Reached."));
    assert!(crate::tools::VIEW_NOTICE.contains("nav_onboard"));
    assert!(!crate::tools::VIEW_NOTICE.contains("taint_reaches, and refresh_index return JSON"));
}

#[test]
fn onboard_drops_followups_and_trims_only_displayed_modules() {
    with_repo(|ctx| {
        let report = prism::navigation::onboarding::build_report(ctx.session).unwrap();
        let total = report.modules.connected.len();
        assert!(total >= 2);
        let cut_line = |count| {
            format!("\nShowing {count} of {total} ranked modules. Suggested queries omitted. Set max_view_bytes=80000.\n")
        };
        for shown in [total, total - 1] {
            let expected = prism::navigation::onboarding::render_overview(&report, shown, false);
            let max = expected.len() + cut_line(shown).len();
            for mode in [Always, OmitDefaultPath] {
                let ctx = ToolContext::new(ctx.session, 12_000, Default::default(), mode);
                let result = call(&ctx, "nav_onboard", json!({"max_view_bytes":max}));
                assert_eq!(
                    result.content_text,
                    format!("{expected}{}", cut_line(shown))
                );
                assert!(!result.content_text.contains("## Suggested next queries"));
                assert!(result.wire_len(mode) <= crate::transport::payload_budget(12_000));
                assert_eq!(
                    result.structured.unwrap()["modules"]["connected"]
                        .as_array()
                        .unwrap()
                        .len(),
                    total
                );
            }
        }
    });
}

#[test]
fn onboard_empty_module_graph_has_no_dependency_suggestion() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("alone.py"), "def f():\n    return 1\n").unwrap();
    let mut config = crate::session::ServerConfig::new(dir.path().to_path_buf());
    config.cache = crate::session::CacheMode::NoCache;
    let provider = crate::session::SessionProvider::bootstrap(&config).unwrap();
    let result = call(
        &ToolContext::for_test(provider.session()),
        "nav_onboard",
        json!({}),
    );
    let (_, queries) = result
        .content_text
        .split_once("## Suggested next queries")
        .unwrap();
    assert!(queries.contains("nav_repo_map"));
    assert!(!queries.contains("nav_module_deps"));
}
