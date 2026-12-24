//! #1165 point 3: the stale notice of a Markdown view adds a section and never removes results.

use super::*;
use crate::session::{CacheMode, ServerConfig, SessionProvider};
use crate::{registry::ToolRegistry, settings::ConnectionSettings, transport};
use serde_json::json;

fn markdown(text: &str) -> McpToolResult {
    McpToolResult {
        content_text: text.into(),
        structured: Some(json!({ "warnings": [] })),
        is_error: false,
        freshness_shape: crate::freshness::FreshnessShape::Evidence,
        meta: [(
            CONTENT_FORMAT_KEY.to_string(),
            Value::String(AGENT_MARKDOWN_FORMAT.into()),
        )]
        .into_iter()
        .collect(),
    }
}

fn stale(paths: &[&str]) -> FreshnessReport {
    FreshnessReport {
        stale: true,
        total_changed: paths.len(),
        changed_paths: paths.iter().map(|path| path.to_string()).collect(),
    }
}

/// The view with the notice for each of `reports` applied in turn.
fn annotated(text: &str, reports: &[FreshnessReport]) -> String {
    let mut result = markdown(text);
    for report in reports {
        apply_freshness_report(&mut result, report, 80_000);
    }
    result.content_text
}

#[test]
fn the_notice_follows_the_whole_view_whatever_its_headings_say() {
    let one = [stale(&["app.py"])];
    for view in [
        "# Prism Evidence\n\n## Freshness.py (items=1 files=1)\n- `Freshness.py:1` load\n",
        "# Prism Evidence\n\n## Freshness (items=1 files=1)\n- `a.py:1` load\n\n## Next Queries\n- q\n",
        // The words of the notice itself, but not at the end: no section the program wrote.
        "# V\n\n## Freshness\n\nMCP index may be stale; quoted\n- `a.py:1` load\n",
        "# V\n\n## Freshness\n\nanother text\n",
        "# V without a final newline",
        "# Project `repo ## Freshness`\n- remaining content\n",
    ] {
        let text = annotated(view, &one);
        assert!(text.starts_with(view), "{text}");
        assert!(text.contains("\n\n## Freshness\n\nMCP index may be stale; 1 tracked path"));
    }
}

#[test]
fn a_second_notice_replaces_the_first() {
    for view in ["# V\n\n## Freshness.py (items=1)\n- item\n", "# V"] {
        let first = annotated(view, &[stale(&["app.py"])]);
        let same = annotated(view, &[stale(&["app.py"]), stale(&["app.py"])]);
        assert_eq!(same, first);
        let newer = annotated(view, &[stale(&["app.py"]), stale(&["b.py", "c.py"])]);
        assert_eq!(newer, annotated(view, &[stale(&["b.py", "c.py"])]));
        assert!(!newer.contains("app.py"), "{newer}");
    }
}

/// The example of the issue: `app.py` calls into `Freshness.py`, is edited after the index was
/// built, and the default `nav_callees` call is made twice.
#[test]
fn stale_callees_keep_the_item_for_a_file_named_freshness() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    write("Freshness.py", "def load():\n    return 1\n");
    let app = "from Freshness import load\n\ndef run():\n    return load()\n";
    write("app.py", app);
    let mut cfg = ServerConfig::new(dir.path().to_path_buf());
    cfg.cache = CacheMode::NoCache;
    cfg.refresh_policy = crate::RefreshPolicy::WarnOnly;
    let mut provider = SessionProvider::bootstrap(&cfg).unwrap();
    write("app.py", &format!("{app}\nEDITED = True\n"));

    let registry = ToolRegistry::all_v1();
    let settings = ConnectionSettings {
        result_cap: 80_000,
        structured_content: Default::default(),
        concise_shape: Default::default(),
    };
    let message = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
        "name":"nav_callees",
        "arguments":{"seed":{"kind":"symbol", "name":"run", "file":"app.py"}}}});
    let mut call = || {
        let mut lifecycle = transport::Lifecycle::Initialized;
        let transport::Control::ToolCall(call) = transport::handle_control(
            &message,
            &mut lifecycle,
            &registry,
            crate::StartupMode::Eager,
            false,
            &settings,
        ) else {
            panic!("a valid call")
        };
        let result = transport::dispatch_tool(&call, &mut provider, &settings)["result"].clone();
        assert_eq!(result["_meta"]["prism/index_freshness"], "stale");
        result["content"][0]["text"].as_str().unwrap().to_string()
    };
    let text = call();
    assert!(text.contains("items: 1 of 1"), "{text}");
    assert!(
        text.contains("- `Freshness.py:1-2` function load"),
        "{text}"
    );
    assert_eq!(text.matches("MCP index may be stale").count(), 1, "{text}");
    assert_eq!(call(), text);
}

#[test]
fn a_freshness_notice_at_the_start_is_replaced() {
    let previous = stale_warning(&stale(&["old.py"]));
    let text = format!("## Freshness\n\n{}\n", previous.message);
    let replaced = annotated(&text, &[stale(&["new.py"])]);
    assert!(replaced.starts_with("## Freshness\n"));
    assert!(!replaced.contains("old.py"));
    assert!(replaced.contains("new.py"));
    assert_eq!(replaced.matches("## Freshness").count(), 1);
}

#[test]
fn metadata_only_freshness_keeps_text_and_payload() {
    let mut result = markdown("Original response.");
    result.freshness_shape = FreshnessShape::MetadataOnly;
    let structured = result.structured.clone();
    apply_freshness_report(&mut result, &stale(&["new.py"]), 80_000);
    assert_eq!(result.structured, structured);
    assert_eq!(result.content_text, "Original response.");
    assert_eq!(result.meta["prism/index_freshness"], "stale");
}
