use crate::{
    cut_recovery::rows,
    output::{McpToolResult, StructuredContentMode::Always},
    registry::{ToolContext, ToolRegistry},
    tools::test_support::session,
    transport::payload_budget,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn wire(ctx: &ToolContext<'_>, tool: &str, args: Value) -> Value {
    let result = (ToolRegistry::all_v1().get(tool).unwrap().handler)(ctx, &args);
    assert!(!result.is_error, "{tool}: {}", result.content_text);
    assert!(result.wire_len(Always) <= crate::transport::payload_budget(ctx.cap));
    result.to_call_tool_result_value(Always)
}

fn text(value: &Value) -> &str {
    value["content"][0]["text"].as_str().unwrap()
}

fn seed(name: &str, file: &str) -> Value {
    json!({"kind":"symbol","name":name,"file":file})
}

#[test]
fn g1_callee_rows_count_distinct_spans() {
    let s = session(&[("a.py", "def target(): pass\ndef outer():\n    target(); target(); foreign(); foreign()\n    def inner():\n        target(); foreign()\n    inner()\n")]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    for depth in [1, 2] {
        for snippets in ["none", "line"] {
            let result = wire(
                &ctx,
                "nav_callees",
                json!({"seed":seed("outer","a.py"),"depth":depth,"snippets":snippets}),
            );
            let md = text(&result);
            let rows = result["structuredContent"]["items"].as_array().unwrap();
            for (name, fragment) in [("target", "3 (2 calls)"), ("foreign", "3 (2 calls)")] {
                assert_eq!(
                    rows.iter()
                        .filter(|row| row["why"][0]["Calls"]["callee"] == name
                            && row["why"][0]["Calls"]["call_site_line"] == 3)
                        .count(),
                    2
                );
                let row = md.lines().find(|line| line.contains(name)).unwrap();
                assert!(row.contains(fragment), "{name} lost same-line calls: {row}");
                assert!(
                    !row.contains("5 (2 calls)"),
                    "duplicate enclosing owner: {row}"
                );
            }
        }
    }
}

#[test]
fn g1_registration_multiplicity() {
    let s = session(&[("a.go", "package main\ntype Command struct { Run func() }\nfunc target() {}\nfunc setup() { a := Command{Run: target}; b := Command{Run: target}; _, _ = a, b }\n")]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    let result = wire(&ctx, "nav_callees", json!({"seed":seed("setup","a.go")}));
    assert!(
        text(&result).contains("registered at 4 (2 registrations)"),
        "registration multiplicity: {}",
        text(&result)
    );
}

#[test]
fn g2_counts_matches_even_when_the_call_site_is_shared() {
    let s = session(&[("a.py", "class A:\n    def take(self): pass\nclass B:\n    def take(self): pass\nclass C:\n    def take(self): pass\ndef run(obj):\n    obj.take()\n")]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    let args = json!({"seed":seed("run","a.py")});
    let result = wire(&ctx, "nav_callees", args.clone());
    assert_eq!(
        result["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(
        text(&result).contains("matches: 3 of 3"),
        "one site has three matches: {}",
        text(&result)
    );
    let result = wire(
        &ctx,
        "nav_callees",
        json!({"seed":args["seed"],"max_results":1}),
    );
    assert!(
        text(&result).contains("matches: 1 of 3 shown."),
        "cut count: {}",
        text(&result)
    );
}

#[test]
fn g3_property_notes_reflect_static_trust() {
    let s = session(&[("a.py", "class C:\n    @property\n    def x(self): return 1\n    @x.setter\n    def x(self, value): pass\n    @x.deleter\n    def x(self): pass\n    def exact(self):\n        y = self.x\n        self.x = y\n        del self.x\ndef loose(obj):\n    y = obj.x\n    obj.x = y\n    del obj.x\n")]);
    let ctx = ToolContext::for_test(&s);
    let mut failures = Vec::new();
    for (name, expected) in [
        (
            "exact",
            [
                "property read, resolved getter",
                "property write, resolved accessor",
            ],
        ),
        (
            "loose",
            [
                "property read, getter matched by name",
                "Rows without a note: exact static resolution.",
            ],
        ),
    ] {
        let result = wire(&ctx, "nav_callees", json!({"seed":seed(name,"a.py")}));
        let md = text(&result);
        for note in expected
            .into_iter()
            .chain(["Rows without a note: exact static resolution."])
        {
            if !md.contains(note) {
                failures.push(format!("missing {note:?} in {md}"));
            }
        }
        if name == "exact" {
            for line in [10, 11] {
                assert!(md.contains(&format!("called at {line}")), "{md}");
            }
        } else {
            assert!(!md.contains("property write"), "{md}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn g3_conditional_setter_and_deleter_are_name_only() {
    let s = session(&[("a.py", "class C:\n    @property\n    def x(self): return 1\n    if FLAG:\n        @x.setter\n        def x(self, value): pass\n        @x.deleter\n        def x(self): pass\n    else:\n        @x.setter\n        def x(self, value): pass\n        @x.deleter\n        def x(self): pass\ndef uncertain(obj: C):\n    obj.x = 1\n    del obj.x\n")]);
    let result = wire(
        &ToolContext::for_test(&s),
        "nav_callees",
        json!({"seed":seed("uncertain","a.py")}),
    );
    let md = text(&result);
    assert_eq!(
        md.matches("property write, accessor matched by name")
            .count(),
        4,
        "{md}"
    );
    assert_eq!(md.matches("called at 15").count(), 2, "{md}");
    assert_eq!(md.matches("called at 16").count(), 2, "{md}");
}

#[test]
fn g4_registrations_use_registration_verbs() {
    let s = session(&[
        ("a.go", "package main\ntype Command struct { Run func() }\nfunc setup() { target(); c := Command{Run: target}; c.Run() }\n"),
        ("b.go", "package main\nfunc target() {}\n"),
    ]);
    let ctx = ToolContext::for_test(&s);
    let module = wire(&ctx, "nav_module_deps", json!({"file":"a.go"}));
    let md = text(&module);
    let callees = wire(
        &ctx,
        "nav_callees",
        json!({"seed":seed("setup","a.go"),"profile":"audit"}),
    );
    let callers = wire(
        &ctx,
        "nav_callers",
        json!({"seed":seed("target","b.go"),"profile":"audit"}),
    );
    assert!(
        md.find("calls ")
            .zip(md.find("registers `target`"))
            .is_some_and(|(call, registration)| call < registration)
            && text(&callees).contains("registers `target` at line 3 (callback_registration)")
            && text(&callers).contains("registered by `setup` at line 3 (callback_registration)")
            && text(&callees)
                .lines()
                .any(|line| line.contains("calls ") && line.contains("func_value_field")),
        "registration verbs and ordinary calls: {md}\n{}\n{}",
        text(&callees),
        text(&callers)
    );
}

#[test]
fn g5_structured_copy_has_its_own_recovery_advice() {
    let s = session(&[
        ("a.py", "from b import one, two\ndef run():\n    x = input()\n    y = x\n    z = y\n    one()\n    two()\n    one()\n    sink(y)\n    sink(z)\n"),
        ("b.py", "def one(): pass\ndef two(): pass\n"),
        ("c.py", "def spare(): pass\n"),
    ]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    let run = seed("run", "a.py");
    let loc = |line| json!({"kind":"loc","file":"a.py","line":line});
    let cases = [
        ("nav_callers", json!({"seed":seed("one","b.py")}), "/items"),
        ("nav_callees", json!({"seed":run}), "/items"),
        ("nav_module_deps", json!({"file":"a.py"}), "/items"),
        ("nav_repo_map", json!({}), "/graph/nodes"),
        (
            "nav_ego_graph",
            json!({"seed":run,"hops":2}),
            "/graph/nodes",
        ),
        ("taint_reaches", json!({"sources":[loc(3)]}), "/items"),
        (
            "taint_reaches",
            json!({"sources":[loc(3)],"sinks":[loc(9),loc(10)]}),
            "/reasoning/per_sink",
        ),
    ];
    let mut failures = Vec::new();
    for (tool, mut args, rows) in cases {
        let complete = wire(&ctx, tool, args.clone());
        let evidence = &complete["structuredContent"];
        let total = evidence.pointer(rows).unwrap().as_array().unwrap().len();
        assert_eq!(evidence["truncated"], false, "{tool}");
        args["max_results"] = json!(1);
        let cut = wire(&ctx, tool, args.clone());
        let evidence = &cut["structuredContent"];
        assert_eq!(
            evidence.pointer(rows).unwrap().as_array().unwrap().len(),
            1,
            "{tool}"
        );
        let expected = format!("Set max_results={total}.");
        let message = truncation(evidence);
        if !message.contains(&format!("showing 1 of {total} ")) || !message.ends_with(&expected) {
            failures.push(format!("{tool} {rows}: expected {expected}, got {message}"));
        }
        args["max_results"] = json!(total);
        let retry = wire(&ctx, tool, args);
        assert_eq!(
            retry["structuredContent"]
                .pointer(rows)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            total,
            "{tool}"
        );
        assert!(!retry["structuredContent"]["warnings"]
            .to_string()
            .contains("Set max_results="));
    }
    let line = (0..95)
        .map(|i| format!("value_{i} = {i}"))
        .collect::<Vec<_>>()
        .join("; ");
    let source = format!("def run():\n    {line}\n");
    let s = session(&[("a.py", &source)]);
    let ctx = ToolContext::new(&s, 12_000, Default::default(), Always);
    let cut = wire(&ctx, "nav_nodes_at", json!({"file":"a.py","line":2}));
    let message = truncation(&cut["structuredContent"]);
    if !message.ends_with("Read the requested line.") {
        failures.push(format!(
            "nav_nodes_at: expected a narrower query, got {message}"
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn g5_structured_counts_can_differ_from_the_markdown_counts() {
    let s = session(&[(
        "a.py",
        "def target(): pass\ndef outer():\n    def inner():\n        target()\n    return inner\n",
    )]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    let args = json!({"seed":seed("target","a.py"),"max_results":1});
    let result = wire(&ctx, "nav_callers", args.clone());
    assert!(
        text(&result).contains("matches: 1 of 1"),
        "{}",
        text(&result)
    );
    assert_eq!(
        truncation(&result["structuredContent"]),
        "showing 1 of 2 matches after max_results. Set max_results=2."
    );
    let mut args = args;
    args["max_results"] = json!(2);
    args["max_view_bytes"] = json!(100);
    let result = wire(&ctx, "nav_callers", args);
    assert!(
        text(&result).contains("max_view_bytes=80000"),
        "{}",
        text(&result)
    );
    assert_eq!(
        result["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(result["structuredContent"]["truncated"], false);
    assert!(!result["structuredContent"]["warnings"]
        .to_string()
        .contains("Set max_"));
}

fn truncation(evidence: &Value) -> &str {
    evidence["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|warning| warning["kind"] == "ResultTruncated")
        .unwrap()["message"]
        .as_str()
        .unwrap()
}

#[test]
fn g6_cap_documentation_covers_environment_and_json() {
    let docs = include_str!("../../../docs/MCP.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        docs.contains("500,000 bytes, even when `PRISM_MCP_MAX_RESULT_CHARS` is higher"),
        "missing configured ceiling"
    );
    assert!(
        docs.contains("JSON answers that exceed the cap are cut with a notice"),
        "missing JSON cap behavior"
    );
}

#[test]
fn g7_framework_note_covers_middleware() {
    let s = session(&[("app.js", "const express = require('express');\nconst app = express();\nfunction logger(req, res, next) { next(); }\napp.use(logger);\n")]);
    let result = wire(
        &ToolContext::for_test(&s),
        "nav_callers",
        json!({"seed":seed("logger","app.js")}),
    );
    assert!(
        text(&result).contains("registered as a route or middleware handler here"),
        "middleware: {}",
        text(&result)
    );
}

#[test]
fn g8_module_level_callers_keep_site_inspection_and_lose_symbol_query() {
    let s = session(&[
        ("app.py", "from flask import Flask\napp = Flask(__name__)\n@app.route('/x')\ndef handler(): pass\n"),
        ("app.js", "const express = require('express');\nconst app = express();\nfunction handler(req, res) {}\napp.get('/x', handler);\n"),
    ]);
    for (file, line) in [("app.py", 3), ("app.js", 4)] {
        let result = wire(
            &ToolContext::for_test(&s),
            "nav_callers",
            json!({"seed":seed("handler",file)}),
        );
        let md = text(&result);
        assert!(
            md.contains(&format!("- {file}:{line} in module-level"))
                && md.contains("nav_nodes_at")
                && !md.contains("nav_callers reason=caller_symbol"),
            "module owner: {md}"
        );
    }
}

#[test]
fn g9_duplicate_sink_sites_get_columns_even_when_verdicts_differ() {
    use prism::navigation::types::{
        Evidence, Reachability, ReasoningSummary, SinkResult, SymbolRef,
    };
    let code = "def run():\n    sink(value, value)\n    sink(value)\n";
    let s = session(&[("a.py", code)]);
    let sinks = code
        .match_indices("value")
        .enumerate()
        .map(|(index, (byte, _))| SinkResult {
            sink: SymbolRef::Variable {
                file: "a.py".into(),
                function: "run".into(),
                line: if index < 2 { 2 } else { 3 },
                path: "value".into(),
                access: "use".into(),
                start_byte: byte,
                end_byte: byte + 5,
                ordinal: 0,
            },
            reachability: if index == 1 {
                Reachability::NotReached
            } else {
                Reachability::Reached
            },
            sources: vec![],
            sources_omitted: 0,
        })
        .collect();
    let evidence = Evidence {
        query: "taint_reaches".into(),
        items: vec![],
        truncated: false,
        warnings: vec![],
        graph: None,
        reasoning: Some(ReasoningSummary {
            reachability: Some(Reachability::Reached),
            per_sink: sinks,
            source_count: 0,
            frontier_count: 0,
            sinks_omitted: 0,
        }),
    };
    let result = crate::reasoning_view::shape(
        &ToolContext::for_test(&s),
        evidence,
        10,
        32_000,
        crate::output::Verbosity::Concise,
    );
    let md = &result.content_text;
    assert!(
        md.contains("## Sink `a.py:2:10 (value in run)` · Reached")
            && md.contains("## Sink `a.py:2:17 (value in run)` · NotReached")
            && md.contains("## Sink `a.py:3 (value in run)`"),
        "duplicate sink heading: {md}"
    );
}

#[test]
fn g5_notice_only_text_can_still_carry_an_improvable_structured_copy() {
    let s = session(&[(
        "a.py",
        "def target(): pass\ndef caller():\n    target()\n    target()\n",
    )]);
    let ctx = ToolContext::new(&s, 80_000, Default::default(), Always);
    let result = wire(
        &ctx,
        "nav_callers",
        json!({"seed":seed("target","a.py"),"max_results":1,"max_view_bytes":20}),
    );
    assert_eq!(result["_meta"]["prism/view_notice_only"], true);
    let warning = truncation(&result["structuredContent"]);
    assert!(warning.ends_with("Set max_results=2."), "{warning}");
}

#[test]
fn g5_canonical_copy_includes_advice_at_the_wire_boundary() {
    let s = session(&[(
        "a.py",
        "def target(): pass\ndef caller():\n    target()\n    target()\n",
    )]);
    let args = json!({"seed":seed("target","a.py"),"max_results":1,"format":"canonical_json"});
    let tool = ToolRegistry::all_v1();
    let handler = &tool.get("nav_callers").unwrap().handler;
    let run = |cap| {
        handler(
            &ToolContext::new(&s, cap, Default::default(), Always),
            &args,
        )
    };
    let roomy = run(80_000);
    let envelope = 80_000 - crate::transport::payload_budget(80_000);
    let cap = roomy.wire_len(Always) + envelope;
    for cap in cap - 80..=cap {
        let result = run(cap);
        if result.is_error {
            continue;
        }
        assert!(result.wire_len(Always) <= crate::transport::payload_budget(cap));
        let wire = result.to_call_tool_result_value(Always);
        let warning = truncation(&wire["structuredContent"]);
        assert!(
            warning.ends_with("Narrow the query.") || warning.ends_with("Set max_results=2."),
            "cap={cap}: {warning}"
        );
    }
}

/// The advised retry carries its own advice in both copies and longer digits in its text, which can
/// cost it a row.
#[test]
fn g5_advised_canonical_retry_shows_more_at_every_cap() {
    let body = "    target()\n    item.target()\n".repeat(6);
    let mid = "    caller()\n".repeat(12);
    let source = format!(
        "class A:\n    def target(self): pass\ndef target(): pass\ndef caller(item):\n{body}def outer():\n{mid}def flow(v):\n    a = v\n    b = a\n    c = b\n    d = c\n    e = d\n    return e\n"
    );
    let s = session(&[
        ("a.py", &source),
        ("b.py", "import a\ndef f():\n    a.outer()\n"),
    ]);
    let first = source
        .lines()
        .position(|line| line.contains("a = v"))
        .unwrap()
        + 1;
    let sources = json!([{"kind":"loc","file":"a.py","line":first}]);
    let cases = [
        ("nav_callers", json!({"seed":seed("caller","a.py")})),
        (
            "nav_callers",
            json!({"seed":{"kind":"loc","file":"a.py","line":3},"depth":2}),
        ),
        (
            "nav_callees",
            json!({"seed":seed("outer","a.py"),"depth":2}),
        ),
        ("nav_module_deps", json!({"file":"b.py"})),
        ("taint_reaches", json!({"sources":sources})),
    ];
    let (mut followed, mut narrowed) = (BTreeSet::new(), 0);
    for (tool, args) in &cases {
        let tools = ToolRegistry::all_v1();
        let handler = &tools.get(tool).unwrap().handler;
        let run = |cap, limit: usize| {
            let mut args = args.clone();
            args["max_results"] = json!(limit);
            args["format"] = json!("canonical_json");
            handler(
                &ToolContext::new(&s, cap, Default::default(), Always),
                &args,
            )
        };
        let shown = |result: &McpToolResult| result.structured.as_ref().map(rows);
        let all = run(80_000, 1000);
        let whole = shown(&all).unwrap_or_else(|| panic!("{tool}: {}", all.content_text));
        for start in (1..whole).step_by(4).take(4) {
            let envelope = 80_000 - payload_budget(80_000);
            let end = run(80_000, start + 1).wire_len(Always) + envelope;
            for cap in (end - 100..end + 60).step_by(5) {
                let result = run(cap, start);
                let Some(evidence) = result.structured.as_ref() else {
                    continue;
                };
                if evidence["truncated"] != true {
                    continue;
                }
                let warning = truncation(evidence);
                if let Some((_, limit)) = warning.split_once("Set max_results=") {
                    let limit = limit.trim_end_matches('.').parse().unwrap();
                    let retry = run(cap, limit);
                    assert!(
                        shown(&retry) > shown(&result),
                        "{tool} cap={cap}: {warning}"
                    );
                    assert!(retry.wire_len(Always) <= payload_budget(cap));
                    followed.insert(*tool);
                } else {
                    narrowed += 1;
                }
            }
        }
    }
    assert!(
        followed.len() >= 3 && narrowed > 0,
        "{followed:?} {narrowed}"
    );
}
