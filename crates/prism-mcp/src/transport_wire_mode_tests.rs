use super::*;

#[test]
fn omit_default_path_wire_omits_structured_content_but_keeps_content_text_intact() {
    // S2: canonical_json path under `omit-default-path` drops `structuredContent` from
    // the wire; `content[0].text` still carries the identical JSON (nothing is lost, only the
    // redundant second copy).
    let (_dir, mut provider) = provider(&[("a.py", "def f():\n    return 1\n")]);
    let always = call_tool_at_cap_with_mode(
        &mut provider,
        &ToolRegistry::nav_v1(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nav_nodes_at","arguments":{"file":"a.py","line":1,"format":"canonical_json"}}}"#,
        crate::output::MAX_RESULT_CHARS,
        crate::output::StructuredContentMode::Always,
    );
    let omitted = call_tool_at_cap_with_mode(
        &mut provider,
        &ToolRegistry::nav_v1(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nav_nodes_at","arguments":{"file":"a.py","line":1,"format":"canonical_json"}}}"#,
        crate::output::MAX_RESULT_CHARS,
        crate::output::StructuredContentMode::OmitDefaultPath,
    );

    assert!(always["result"].get("structuredContent").is_some());
    assert!(
        omitted["result"].get("structuredContent").is_none(),
        "omit-default-path must drop structuredContent from the default-path wire: {omitted}"
    );
    assert_eq!(
        omitted["result"]["content"][0]["text"], always["result"]["content"][0]["text"],
        "content_text must be unaffected by the structuredContent gate"
    );
    let content_text = omitted["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: serde_json::Value = serde_json::from_str(content_text).unwrap();
    assert_eq!(
        parsed, always["result"]["structuredContent"],
        "content_text JSON must be identical to the omitted structuredContent"
    );
    assert_eq!(omitted["result"]["isError"], false);
}

#[test]
fn wire_modes_cover_each_format() {
    use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
    let (_dir, mut provider) = provider(&[("a.py", "def f():\n    return 1\n")]);
    for mode in [Always, OmitDefaultPath] {
        for format in ["canonical_json", "agent_markdown", "agent_json"] {
            let request = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
                "name":"nav_nodes_at","arguments":{"file":"a.py","line":1,"format":format}
            }});
            let response = call_tool_at_cap_with_mode(
                &mut provider,
                &ToolRegistry::nav_v1(),
                &request.to_string(),
                crate::output::MAX_RESULT_CHARS,
                mode,
            );
            let result = &response["result"];
            assert_eq!(result["isError"], false);
            assert_eq!(
                result.get("structuredContent").is_some(),
                mode == Always,
                "{mode:?} {format}"
            );
            let text = result["content"][0]["text"].as_str().unwrap();
            match format {
                "canonical_json" => assert!(serde_json::from_str::<serde_json::Value>(text)
                    .unwrap()["items"]
                    .is_array()),
                "agent_json" => assert!(serde_json::from_str::<serde_json::Value>(text).unwrap()
                    ["summary"]
                    .is_object()),
                _ => assert!(text.starts_with("# Prism Evidence\n")),
            }
        }
    }
}

#[test]
fn wire_modes_cover_error_with_internal_structured_data() {
    use crate::output::StructuredContentMode::{Always, OmitDefaultPath};
    let mut result = super::build_failure_result("boom", None);
    result.meta.insert(
        crate::output::CONTENT_TEXT_FORMAT_META_KEY.into(),
        json!("agent_markdown"),
    );
    for mode in [Always, OmitDefaultPath] {
        let wire = result.to_call_tool_result_value(mode);
        assert_eq!(wire["isError"], true);
        assert_eq!(wire.get("structuredContent").is_some(), mode == Always);
    }
    assert_eq!(result.structured.unwrap()["cause"], "boom");
}

#[test]
fn tools_list_uses_the_connection_result_cap() {
    for (requested, advertised) in [(20_000, 20_000), (700_000, 500_000)] {
        let settings = crate::settings::ClientSettings::new(
            crate::settings::ConnectionSettings {
                result_cap: requested,
                structured_content: Default::default(),
                concise_shape: Default::default(),
            },
            0,
            false,
        )
        .unwrap();
        let registry = ToolRegistry::all_v1();
        let message = json!({"id":2,"jsonrpc":"2.0","method":"tools/list"});
        let super::super::Control::Response(result) = super::super::handle_control(
            &message,
            &mut super::super::Lifecycle::Initialized,
            &registry,
            crate::StartupMode::Eager,
            false,
            settings.output(),
        ) else {
            panic!("expected tool listing")
        };
        assert_eq!(settings.output().result_cap, advertised);
        for tool in result["result"]["tools"].as_array().unwrap() {
            assert_eq!(tool["_meta"]["anthropic/maxResultSizeChars"], advertised);
        }
    }
}
