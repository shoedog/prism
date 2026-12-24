use crate::{
    registry::{ToolContext, ToolRegistry},
    tools::test_support::session,
};
use serde_json::{json, Value};

fn call(ctx: &ToolContext<'_>, tool: &str, args: Value) -> String {
    let result = (ToolRegistry::all_v1().get(tool).unwrap().handler)(ctx, &args);
    assert!(!result.is_error, "{}", result.content_text);
    result.content_text
}

#[test]
fn listing_advertises_cap_and_keeps_confidence_implicit() {
    for tool in ToolRegistry::all_v1().list() {
        let entry = tool.to_listed_with_cap(crate::output::MAX_RESULT_CHARS);
        assert_eq!(
            entry["_meta"]["anthropic/maxResultSizeChars"],
            crate::output::MAX_RESULT_CHARS
        );
        if matches!(tool.name, "nav_callers" | "nav_callees") {
            assert!(entry["inputSchema"]["properties"]
                .get("confidence")
                .is_none());
        }
    }
}

#[test]
fn module_dependency_preserves_each_call_in_every_profile() {
    let s = session(&[
        (
            "a.py",
            "from b import one, two\ndef run():\n    one()\n    one()\n    two()\n",
        ),
        ("b.py", "def one(): pass\ndef two(): pass\n"),
    ]);
    for profile in ["dependencies", "audit", "orientation"] {
        let text = call(
            &ToolContext::for_test(&s),
            "nav_module_deps",
            json!({"file":"a.py","profile":profile}),
        );
        assert!(text.contains("calls `one` at lines 3, 4"), "{text}");
        assert!(text.contains("`two` at line 5"), "{text}");
    }
}

#[test]
fn compact_calls_identify_each_level_and_exact_filter() {
    let s = session(&[
        ("a.py", "def leaf(): pass\ndef middle():\n    leaf()\n    leaf()\ndef outer():\n    middle()\n    foreign()\n"),
    ]);
    let ctx = ToolContext::for_test(&s);
    let text = call(
        &ctx,
        "nav_callees",
        json!({"seed":{"kind":"symbol","name":"outer"},"depth":2}),
    );
    assert!(text.contains("called by middle at 3, 4"), "{text}");
    assert!(
        text.contains("outside this repository or not resolved"),
        "{text}"
    );
    let text = call(
        &ctx,
        "nav_callers",
        json!({"seed":{"kind":"symbol","name":"leaf"},"depth":2,"confidence":"exact","snippets":"line"}),
    );
    assert!(text.contains("Only statically resolved targets"), "{text}");
    assert!(text.contains("a.py:6 in outer"), "{text}");
    assert!(text.contains("calls middle"), "{text}");
    assert!(
        text.contains("Rows without a note: exact static resolution."),
        "{text}"
    );
}

#[test]
fn onboarding_uses_mcp_suggestions_without_cli_commands() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.py"), "def f(): pass\n").unwrap();
    let provider = crate::SessionProvider::bootstrap(&crate::session::ServerConfig::new(
        dir.path().to_owned(),
    ))
    .unwrap();
    let text = call(
        &ToolContext::for_test(provider.session()),
        "nav_onboard",
        json!({}),
    );
    assert!(text.contains("Suggested next queries"), "{text}");
    assert!(!text.contains("Next commands"), "{text}");
}

#[test]
fn json_cut_advice_is_actionable_and_specific_to_the_tool() {
    let s = session(&[("a.py", "def f(): pass\ndef g():\n    f()\n    f()\n")]);
    let ctx = ToolContext::for_test(&s);
    let mut args =
        json!({"seed":{"kind":"symbol","name":"f"},"max_results":1,"format":"canonical_json"});
    let text = call(&ctx, "nav_callers", args.clone());
    assert!(text.contains("Set max_results=2."), "{text}");
    args["max_results"] = json!(2);
    let wider: Value = serde_json::from_str(&call(&ctx, "nav_callers", args)).unwrap();
    assert_eq!(wider["items"].as_array().unwrap().len(), 2);
}

#[test]
fn oversized_module_row_reports_call_progress_and_stays_bounded() {
    let mut a = String::from("from b import one\ndef run():\n");
    for _ in 0..280 {
        a.push_str("    one()\n");
    }
    let s = session(&[("a.py", &a), ("b.py", "def one(): pass\n")]);
    for mode in [
        crate::output::StructuredContentMode::Always,
        crate::output::StructuredContentMode::OmitDefaultPath,
    ] {
        let ctx = ToolContext::new(&s, 80_000, Default::default(), mode);
        let text = call(
            &ctx,
            "nav_module_deps",
            json!({"file":"a.py", "max_view_bytes":700}),
        );
        assert!(text.len() <= 700, "{text}");
        assert!(text.contains("of 280 calls"), "{text}");
        assert!(text.contains("max_view_bytes=80000"), "{text}");
        let full = call(
            &ctx,
            "nav_module_deps",
            json!({"file":"a.py", "max_view_bytes":80000}),
        );
        assert!(full.contains("281, 282"), "{full}");
        assert!(!full.contains("of 280 calls"), "{full}");
    }
}

#[test]
fn only_the_innermost_caller_is_listed_and_distinct_same_line_sites_survive() {
    let s = session(&[("a.py", "def target(): pass\ndef outer():\n    def inner():\n        target(); target()\n    return inner\n")]);
    let text = call(
        &ToolContext::for_test(&s),
        "nav_callers",
        json!({"seed":{"kind":"symbol","name":"target"}}),
    );
    assert_eq!(text.matches("- a.py:4 in inner").count(), 2, "{text}");
    assert!(!text.contains("a.py:4 in outer"), "{text}");
    assert!(text.contains("matches: 2 of 2"), "{text}");
}

#[test]
fn no_retry_with_all_when_no_call_was_filtered() {
    let s = session(&[("a.py", "def f(): pass\n")]);
    let ctx = ToolContext::for_test(&s);
    for tool in ["nav_callers", "nav_callees"] {
        let text = call(
            &ctx,
            tool,
            json!({"seed":{"kind":"symbol","name":"f"}, "confidence":"exact"}),
        );
        assert!(!text.contains("confidence=\"all\""), "{text}");
    }
}

#[test]
fn result_limit_retries_work_across_tools_formats_and_wire_modes() {
    use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
    let s = session(&[
        ("a.py", "from b import one, two\ndef run():\n    x = input()\n    y = x\n    z = y\n    one()\n    two()\n    one()\n    sink(y)\n    sink(z)\n"),
        ("b.py", "def one(): pass\ndef two(): pass\n"),
        ("c.py", "def spare(): pass\n"),
    ]);
    let run = json!({"kind":"symbol","name":"run","file":"a.py"});
    let one = json!({"kind":"symbol","name":"one","file":"b.py"});
    let src = json!({"kind":"loc","file":"a.py","line":3});
    let sink = |line| json!({"kind":"loc","file":"a.py","line":line});
    let cases = [
        ("nav_callers", json!({"seed":one}), "items"),
        ("nav_callees", json!({"seed":run}), "items"),
        ("nav_module_deps", json!({"file":"a.py"}), "items"),
        ("nav_repo_map", json!({}), "graph"),
        ("nav_ego_graph", json!({"seed":run,"hops":2}), "graph"),
        ("taint_reaches", json!({"sources":[src]}), "items"),
        (
            "taint_reaches",
            json!({"sources":[src],"sinks":[sink(9),sink(10)]}),
            "reasoning",
        ),
    ];
    for mode in [Always, OmitDefaultPath] {
        let ctx = ToolContext::new(&s, 80_000, Default::default(), mode);
        for (tool, args, collection) in &cases {
            for format in ["canonical_json", "agent_markdown"] {
                let mut args = args.clone();
                args["format"] = json!(format);
                args["max_results"] = json!(1);
                let text = call(&ctx, tool, args.clone());
                let limit = text
                    .split("Set max_results=")
                    .nth(1)
                    .and_then(|tail| tail.split('.').next())
                    .and_then(|limit| limit.parse::<usize>().ok())
                    .unwrap_or_else(|| panic!("{tool} {mode:?} {format}: {text}"));
                assert!(limit > 1);
                args["max_results"] = json!(limit);
                let retry = call(&ctx, tool, args);
                if format == "canonical_json" {
                    let result: Value = serde_json::from_str(&retry).unwrap();
                    let rows = match *collection {
                        "graph" => &result["graph"]["nodes"],
                        "reasoning" => &result["reasoning"]["per_sink"],
                        _ => &result["items"],
                    };
                    assert!(rows.as_array().unwrap().len() > 1, "{retry}");
                } else {
                    assert!(!retry.contains("Set max_results="), "{retry}");
                    let shown = |s: &str| {
                        s.lines()
                            .find_map(|line| line.split_once(" of "))
                            .and_then(|(prefix, _)| prefix.split_whitespace().last())
                            .and_then(|rows| rows.parse::<usize>().ok())
                    };
                    let more = if *tool == "taint_reaches" {
                        let prefix = if *collection == "reasoning" {
                            "## Sink"
                        } else {
                            "- `"
                        };
                        retry
                            .lines()
                            .filter(|line| line.starts_with(prefix))
                            .count()
                            > 1
                    } else {
                        shown(&retry).is_some_and(|rows| rows > 1)
                    };
                    assert!(more, "{retry}");
                }
            }
        }
    }
}

#[test]
fn nodes_at_cannot_retry_with_a_result_limit() {
    use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
    let line = (0..95)
        .map(|index| format!("value_{index} = {index}"))
        .collect::<Vec<_>>()
        .join("; ");
    let source = format!("def run():\n    {line}\n");
    let s = session(&[("a.py", &source)]);
    for mode in [Always, OmitDefaultPath] {
        let ctx = ToolContext::new(&s, 12_000, Default::default(), mode);
        let text = call(
            &ctx,
            "nav_nodes_at",
            json!({"file":"a.py","line":2,"format":"canonical_json"}),
        );
        assert!(text.contains("server result cap"), "{text}");
        assert!(!text.contains("max_results"), "{text}");
        assert!(!text.contains("depth/hops"), "{text}");
        let ctx = ToolContext::new(&s, 80_000, Default::default(), mode);
        let text = call(
            &ctx,
            "nav_nodes_at",
            json!({"file":"a.py","line":2,"max_view_bytes":400}),
        );
        assert!(!text.contains("max_results"), "{text}");
        assert!(text.contains("max_view_bytes=80000"), "{text}");
        let wider = call(
            &ctx,
            "nav_nodes_at",
            json!({"file":"a.py","line":2,"max_view_bytes":80000}),
        );
        let rows = |text: &str| text.lines().filter(|line| line.contains("score=")).count();
        assert!(rows(&wider) > rows(&text), "{text}");
    }
}

#[test]
fn onboarding_distinguishes_ranked_and_connected_counts() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = String::from("def run():\n");
    for number in 0..13 {
        std::fs::write(dir.path().join(format!("m{number}.py")), "def f(): pass\n").unwrap();
        source.insert_str(0, &format!("import m{number}\n"));
        source.push_str(&format!("    m{number}.f()\n"));
    }
    std::fs::write(dir.path().join("a.py"), source).unwrap();
    let mut config = crate::session::ServerConfig::new(dir.path().to_owned());
    config.cache = crate::CacheMode::NoCache;
    let provider = crate::SessionProvider::bootstrap(&config).unwrap();
    let ctx = ToolContext::for_test(provider.session());
    let full = call(&ctx, "nav_onboard", json!({}));
    assert!(full.contains("Connected modules: 14"), "{full}");
    let partial = call(&ctx, "nav_onboard", json!({"max_view_bytes":900}));
    assert!(
        partial.contains("of 12 ranked modules (14 connected modules)"),
        "{partial}"
    );
}

#[test]
fn module_dependency_marks_lower_trust_without_downgrading_the_file() {
    let s = session(&[
        (
            "a.py",
            "from b import exact\ndef run(unknown):\n    exact()\n    unknown.guessed()\n",
        ),
        (
            "b.py",
            "def exact(): pass\nclass Worker:\n    def guessed(self): pass\n",
        ),
    ]);
    let text = call(
        &ToolContext::for_test(&s),
        "nav_module_deps",
        json!({"file":"a.py"}),
    );
    let row = text
        .lines()
        .find(|line| line.starts_with("- `b.py:1`"))
        .unwrap();
    assert!(row.contains("trust=exact"), "{row}");
    assert!(row.contains("`exact` at line 3"), "{row}");
    assert!(
        row.contains("`unknown.guessed` at line 4 (r6_single_owner, name_only)"),
        "{row}"
    );
}

#[test]
fn result_limit_at_parser_ceiling_is_never_raised() {
    use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
    let mut source = String::from("def f(): pass\ndef run():\n");
    for _ in 0..1001 {
        source.push_str("    f()\n");
    }
    let s = session(&[("a.py", &source)]);
    for mode in [Always, OmitDefaultPath] {
        let ctx = ToolContext::new(&s, 80_000, Default::default(), mode);
        for format in ["canonical_json", "agent_markdown"] {
            let mut args =
                json!({"seed":{"kind":"symbol","name":"f"}, "max_results":1000, "format":format});
            if format == "agent_markdown" {
                args["max_view_bytes"] = json!(80_000);
            }
            let text = call(&ctx, "nav_callers", args);
            assert!(!text.contains("Set max_results="), "{text}");
        }
    }
}

#[test]
fn a_module_row_can_show_calls_when_its_full_json_copy_cannot_fit() {
    let mut source = String::from("from b import f\ndef run():\n");
    for _ in 0..500 {
        source.push_str("    f()\n");
    }
    let s = session(&[("a.py", &source), ("b.py", "def f(): pass\n")]);
    let mode = crate::output::StructuredContentMode::Always;
    let ctx = ToolContext::new(&s, 12_000, Default::default(), mode);
    let text = call(
        &ctx,
        "nav_module_deps",
        json!({"file":"a.py", "max_view_bytes":600}),
    );
    assert!(text.contains("of 500 calls"), "{text}");
    assert!(text.len() <= 600, "{text}");
}

#[test]
fn module_dependency_shows_all_imports_to_one_file() {
    let s = session(&[
        (
            "Cargo.toml",
            "[package]\nname = \"fixture\"\nedition = \"2021\"\n",
        ),
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", "use crate::b::{one, two};\n"),
        ("src/b.rs", "pub fn one() {}\npub fn two() {}\n"),
    ]);
    for profile in ["dependencies", "orientation", "audit"] {
        let text = call(
            &ToolContext::for_test(&s),
            "nav_module_deps",
            json!({"file":"src/a.rs", "profile":profile}),
        );
        let row = text
            .lines()
            .find(|line| line.starts_with("- `src/b.rs:1`"))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(row.contains("import `one`"), "{row}");
        assert!(row.contains("import `two`"), "{row}");
    }
}
