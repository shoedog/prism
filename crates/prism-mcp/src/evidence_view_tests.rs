use super::*;

fn function_symbol(name: &str, file: &str, start_line: usize) -> SymbolRef {
    SymbolRef::Function {
        file: file.into(),
        name: name.into(),
        start_line,
        end_line: start_line + 1,
        start_byte: 10,
        end_byte: 20,
        ordinal: 0,
    }
}

fn statement_symbol(kind: &str, file: &str, line: usize) -> SymbolRef {
    SymbolRef::Statement {
        file: file.into(),
        line,
        kind: kind.into(),
        start_byte: 30,
        end_byte: 40,
        ordinal: 0,
    }
}

#[test]
fn view_reason_maps_reasoning_without_debug_output() {
    let reason = Reason::Reasoning(ReasoningReason::TaintedBy {
        source: function_symbol("source", "a.py", 3),
        sanitizers_present_in_source_fn: vec!["clean".into(), "escape".into()],
        path_proven: true,
        through_state: false,
    });

    let mapped = view_reason(&reason);
    assert_eq!(mapped.kind, "reasoning");
    assert!(mapped.label.contains("tainted by function source @ a.py:3"));
    assert!(!mapped.label.contains("TaintedBy"));
    assert_eq!(mapped.file.as_deref(), Some("a.py"));
    assert_eq!(mapped.line, Some(3));
    assert_eq!(
        mapped.detail.as_deref(),
        Some("path_proven=true sanitizers=2")
    );
}

#[test]
fn view_reason_extracts_symbol_location_fields() {
    let enclosing = view_reason(&Reason::EnclosingFunction {
        function: function_symbol("outer", "a.py", 11),
    });
    assert_eq!(enclosing.kind, "enclosing_function");
    assert_eq!(
        enclosing.label,
        "enclosing function function outer @ a.py:11"
    );
    assert_eq!(enclosing.file.as_deref(), Some("a.py"));
    assert_eq!(enclosing.line, Some(11));

    let containment = view_reason(&Reason::Containment {
        parent: statement_symbol("if_statement", "b.py", 7),
    });
    assert_eq!(containment.kind, "containment");
    assert_eq!(
        containment.label,
        "contained by statement if_statement @ b.py:7"
    );
    assert_eq!(containment.file.as_deref(), Some("b.py"));
    assert_eq!(containment.line, Some(7));
}

#[test]
fn call_site_source_location_is_line_only() {
    let location = call_site_source_location("main.py", 4);
    assert_eq!(location.kind, "call_site");
    assert_eq!(location.display, "main.py:4");
    assert_eq!(location.start_byte, None);
    assert_eq!(location.end_byte, None);
}

#[test]
fn symbol_next_queries_are_never_suggested_for_anonymous_owners() {
    for name in ["<anon@2:21>", "var Default"] {
        let mut queries = Vec::new();
        let mut seen = BTreeSet::new();
        push_symbol_query(
            &mut queries,
            &mut seen,
            "nav_callers",
            "caller_symbol",
            CallConfidence::All,
            &Some(function_symbol(name, "a.js", 2)),
            None,
        );
        assert!(queries.is_empty(), "{name}: {queries:?}");
    }
}

#[test]
fn package_value_caller_is_visible_in_markdown_and_agent_json() {
    let session = crate::tools::test_support::session(&[(
        "app.go",
        "package p\n\nfunc build(n int) int { return n }\n\nvar Default = build(1)\n",
    )]);
    let evidence =
        prism::navigation::queries::callers(&session, Some("build"), None, None, 1).unwrap();
    assert_eq!(evidence.items.len(), 1);
    let view = |format| {
        build_view(
            &session,
            &evidence,
            ViewOptions {
                format,
                ..ViewOptions::default_markdown(EvidenceProfile::Impact)
            },
            &NavigationViewKind::Callers {
                depth: 1,
                confidence: CallConfidence::All,
            },
            1,
            1,
            0,
            false,
            None,
            false,
            ViewDetails::Plain,
        )
    };
    let markdown = render_view(&view(ViewFormat::AgentMarkdown), ViewFormat::AgentMarkdown);
    assert!(markdown.contains("- app.go:5 in var Default"), "{markdown}");
    let json_view = view(ViewFormat::AgentJson);
    let json = render_view(&json_view, ViewFormat::AgentJson);
    assert!(
        json.contains(r#""symbol":"var Default @ app.go:5""#),
        "{json}"
    );
    assert!(!serde_json::to_string(&json_view.next_queries)
        .unwrap()
        .contains("var Default"));
}

/// A function that a variable hands on: no view says that the variable calls it, and each names the
/// field.
#[test]
fn package_value_registration_names_the_field_in_every_view() {
    let session = crate::tools::test_support::session(&[(
        "app.go",
        "package p\n\ntype C struct{ Run func() }\n\nfunc serve() {}\n\nvar cmd = C{Run: serve}\n\n\
         var all = []func(){serve}\n",
    )]);
    let evidence =
        prism::navigation::queries::callers(&session, Some("serve"), None, None, 1).unwrap();
    assert_eq!(evidence.items.len(), 2);
    for profile in [EvidenceProfile::Impact, EvidenceProfile::Audit] {
        let view = |format| {
            let kind = NavigationViewKind::Callers {
                depth: 1,
                confidence: CallConfidence::All,
            };
            let options = ViewOptions {
                format,
                ..ViewOptions::default_markdown(profile)
            };
            let details = ViewDetails::Plain;
            build_view(
                &session, &evidence, options, &kind, 2, 2, 0, false, None, false, details,
            )
        };
        let markdown = render_view(&view(ViewFormat::AgentMarkdown), ViewFormat::AgentMarkdown);
        let json = serde_json::to_value(view(ViewFormat::AgentJson)).unwrap();
        let list = |of: &serde_json::Value, key: &str| -> Vec<serde_json::Value> {
            of[key].as_array().cloned().unwrap_or_default()
        };
        let mut rows = list(&json, "items");
        rows.extend(
            list(&json, "groups")
                .iter()
                .flat_map(|group| list(group, "items")),
        );
        rows.sort_by_key(|row| row["loc"].to_string());
        assert_eq!(rows.len(), 2, "{json:#}");
        let said = |at: usize| rows[at]["reason"].as_str().unwrap();
        let cmd = "registered by `var cmd` at line 7 (callback_registration), field `Run`";
        let all = "registered by `var all` at line 9 (callback_registration)";
        assert!(
            said(0).starts_with(cmd) && said(1).starts_with(all),
            "{json:#}"
        );
        assert_eq!(rows[0]["registered_field"], "Run");
        assert_eq!(rows[1].get("registered_field"), None);
        for row in &rows {
            let label = row["reasons"][0]["label"].as_str().unwrap();
            assert!(label.starts_with("registered by `var "), "{label}");
        }
        if profile == EvidenceProfile::Impact {
            for row in [
                "- app.go:7 in var cmd [registered as a function here, field `Run`]",
                "- app.go:9 in var all [registered as a function here]",
            ] {
                assert!(markdown.contains(row), "{markdown}");
            }
        }
    }
}

#[test]
fn symbol_next_queries_are_still_suggested_for_named_functions() {
    let mut queries = Vec::new();
    let mut seen = BTreeSet::new();
    push_symbol_query(
        &mut queries,
        &mut seen,
        "nav_callers",
        "caller_symbol",
        CallConfidence::All,
        &Some(function_symbol("outer", "a.js", 1)),
        None,
    );
    assert_eq!(queries.len(), 1);
}
