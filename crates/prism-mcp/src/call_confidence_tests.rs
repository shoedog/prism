use crate::{
    registry::{ToolContext, ToolRegistry},
    tools::test_support::session,
};
use prism::navigation::NavigationSession;
use serde_json::{json, Value};

fn call(s: &NavigationSession, tool: &str, args: &Value) -> crate::output::McpToolResult {
    (ToolRegistry::all_v1().get(tool).unwrap().handler)(&ToolContext::for_test(s), args)
}

fn python() -> NavigationSession {
    session(&[(
        "app.py",
        "def root(w):
    w.execute_job()
    bridge()
    missing()

class Worker:
    def execute_job(self):
        inner()

def bridge():
    inner()

def only_guess(w):
    w.execute_job()

def inner():
    pass
",
    )])
}

fn seed(name: &str) -> Value {
    json!({"kind":"symbol", "name":name, "file":"app.py"})
}

#[test]
fn omitted_confidence_equals_all() {
    let s = python();
    for (tool, name) in [("nav_callers", "inner"), ("nav_callees", "root")] {
        let mut args = json!({"seed":seed(name)});
        let implicit = call(&s, tool, &args);
        args["confidence"] = json!("all");
        let explicit = call(&s, tool, &args);
        assert!(
            !implicit.is_error && !explicit.is_error,
            "{tool}: {}",
            explicit.content_text
        );
        assert_eq!(implicit.content_text, explicit.content_text);
        assert_eq!(implicit.structured, explicit.structured);
        assert_eq!(implicit.meta, explicit.meta);
    }
}

#[test]
fn exact_callers_prune_name_only_collision_and_keep_discounted_exact_paths() {
    let s = session(&[
        ("a.rs", "pub fn helper() -> i32 { 1 }\n"),
        ("b.rs", "pub fn helper() -> i32 { 2 }\n"),
        (
            "main.rs",
            "\
mod a;
mod b;
fn exact_caller() -> i32 { a::helper() }
fn name_only_caller() -> i32 { helper() }
fn exact_parent() -> i32 { exact_caller() }
fn pruned_parent() -> i32 { name_only_caller() }
",
        ),
    ]);
    let mut args = json!({
        "seed":{"kind":"symbol","name":"helper","file":"a.rs"},
        "format":"canonical_json","depth":2
    });
    let all = call(&s, "nav_callers", &args);
    assert!(
        all.content_text.contains("pruned_parent"),
        "{}",
        all.content_text
    );
    args["confidence"] = json!("exact");
    let exact = call(&s, "nav_callers", &args);
    assert!(!exact.is_error, "{}", exact.content_text);
    assert!(!exact.content_text.contains("name_only_caller"));
    assert!(!exact.content_text.contains("pruned_parent"));
    let evidence: Value = serde_json::from_str(&exact.content_text).unwrap();
    let items = evidence["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .any(|item| item["score"] == 0.5 && item.to_string().contains("exact_parent")));
}

#[test]
fn exact_callees_prune_name_only_paths_and_unresolved_sites() {
    let s = python();
    let mut args = json!({"seed":seed("root"), "depth":2});
    let all = call(&s, "nav_callees", &args);
    assert!(
        all.content_text.contains("matched by name"),
        "{}",
        all.content_text
    );
    assert!(
        all.content_text
            .contains("outside this repository or not resolved"),
        "{}",
        all.content_text
    );
    args["confidence"] = json!("exact");
    let exact = call(&s, "nav_callees", &args);
    assert!(!exact.is_error, "{}", exact.content_text);
    assert!(!exact.content_text.contains("matched by name"));
    assert!(!exact
        .content_text
        .contains("outside this repository or not resolved"));
    assert!(!exact.content_text.contains("execute_job"));
    assert!(!exact.content_text.contains("missing"));
    assert!(
        exact.content_text.contains("called by bridge at 11"),
        "{}",
        exact.content_text
    );
    assert!(
        exact.content_text.contains("matches: 2 of 2"),
        "{}",
        exact.content_text
    );
}

#[test]
fn exact_follow_ups_preserve_filter_and_leave_locator_arguments_valid() {
    let s = python();
    for (tool, name) in [("nav_callers", "inner"), ("nav_callees", "root")] {
        let args = json!({"seed":seed(name), "confidence":"exact", "format":"agent_json"});
        let result = call(&s, tool, &args);
        assert!(!result.is_error, "{tool}: {}", result.content_text);
        let view: Value = serde_json::from_str(&result.content_text).unwrap();
        let queries = view["next_queries"].as_array().unwrap();
        assert!(queries.iter().any(|query| query["tool"] == tool));
        for query in queries {
            let target = query["tool"].as_str().unwrap();
            let follow_up = &query["arguments"];
            if target == tool {
                assert_eq!(follow_up["confidence"], "exact");
            } else {
                assert_eq!(target, "nav_nodes_at");
                assert!(follow_up.get("confidence").is_none());
            }
            assert!(!call(&s, target, follow_up).is_error, "{query}");
        }
    }
}

#[test]
fn exact_empty_markdown_explains_recovery_but_depth_zero_does_not() {
    let s = python();
    let hint = "retry with confidence=\"all\"";
    for (tool, name) in [
        ("nav_callers", "execute_job"),
        ("nav_callees", "only_guess"),
    ] {
        let mut args = json!({"seed":seed(name), "confidence":"exact"});
        let empty = call(&s, tool, &args);
        assert!(!empty.is_error, "{tool}: {}", empty.content_text);
        assert!(empty.content_text.contains(hint), "{}", empty.content_text);
        args["depth"] = json!(0);
        let depth_zero = call(&s, tool, &args);
        assert!(!depth_zero.is_error, "{tool}: {}", depth_zero.content_text);
        assert!(depth_zero.content_text.contains("matches: 0 of 0"));
        assert!(!depth_zero.content_text.contains(hint));
        args["depth"] = json!(1);
        args["confidence"] = json!("all");
        let recovered = call(&s, tool, &args);
        assert!(!recovered.is_error, "{}", recovered.content_text);
        assert!(
            recovered.content_text.contains("matched by name"),
            "{}",
            recovered.content_text
        );
        assert!(!recovered.content_text.contains(hint));
    }
}

#[test]
fn confidence_rejects_bad_values_and_other_tools_reject_the_field() {
    let s = python();
    for tool in ["nav_callers", "nav_callees"] {
        for bad in [json!("Exact"), json!(true), Value::Null] {
            let result = call(&s, tool, &json!({"seed":seed("inner"), "confidence":bad}));
            assert!(result.is_error);
            assert!(
                result.content_text.contains("must be"),
                "{}",
                result.content_text
            );
            assert!(result.content_text.contains("confidence"));
        }
    }
    for descriptor in ToolRegistry::all_v1().list() {
        let tool = descriptor.name;
        if matches!(tool, "nav_callers" | "nav_callees" | "refresh_index") {
            continue;
        }
        let result = call(&s, tool, &json!({"confidence":"exact"}));
        assert!(result.is_error);
        assert!(
            result
                .content_text
                .contains("unknown argument `confidence`"),
            "{tool}: {}",
            result.content_text
        );
    }
}
