use super::error::query_error_result;
use super::evidence_view::{shape_navigation_result_with_reserve, NavigationViewKind};
use super::input::{
    parse_callees, parse_callers, parse_ego, parse_module_deps, parse_nodes_at, parse_repo_map,
    parse_symbol_spans, SeedInput, Verbosity as InputVerbosity,
};
use super::output::{shape_structured_value, McpToolResult, Verbosity};
use super::registry::{ToolAnnotations, ToolContext, ToolDescriptor, ToolRegistry};
use prism::navigation::types::Evidence;
use prism::navigation::{module_graph, queries};
use serde_json::json;

// S1: these two notices are stated ONCE, in `initialize`'s `instructions` field
// (`transport::initialize_response`) — the protocol-legal home for state-once server text —
// instead of being appended in full to every nav tool description on every `tools/list` (they
// were ~592 B/tool of pure repetition across 6 tools). Kept `pub(crate)` so `transport.rs` can
// compose them into `instructions` without duplicating the wording. Each tool description below
// keeps only `SNAPSHOT_VIEW_HEDGE`, a ~50 B pointer, since client ingestion of `instructions` is
// unverified (codex MAJOR) — the hedge preserves discoverability even for a client that never
// surfaces it.
pub(crate) const SNAPSHOT_NOTICE: &str = "Results reflect the repository snapshot loaded when prism-mcp started or last refreshed. If indexed files change during the server session, Prism marks tool results with stale-index metadata and warnings; restart/re-add the MCP server or use CLI nav for a fresh snapshot.";
pub(crate) const VIEW_NOTICE: &str = "Navigation tools default to format=agent_markdown (set format to canonical_json for raw Evidence JSON or agent_json for structured view JSON). Agent views change only content text and view metadata; structuredContent remains canonical Evidence. agent_json includes normalized locations, canonical symbol_ref handles, deterministic reasons, group summaries, and parser-valid next_queries.";
const SNAPSHOT_VIEW_HEDGE: &str = "Snapshot/view details: see server instructions.";

pub fn register_all(r: &mut ToolRegistry) {
    r.register(tool_with_handler(
        "nav_nodes_at",
        "Nodes At",
        "Finds first-class CPG evidence at one repository file and 1-indexed line. Use when you need the symbol or enclosing function for a precise source location; do NOT use for name-based caller/callee expansion. Inputs are file string, line integer >= 1, and optional verbosity concise or detailed. Returns Evidence items with warnings for skipped or unknown files. Example: {\"file\":\"src/main.rs\",\"line\":42,\"verbosity\":\"detailed\"}.",
        nodes_at_schema(),
        Box::new(nav_nodes_at),
    ));
    r.register(tool_with_handler(
        "nav_symbol_spans",
        "Symbol Spans",
        "Returns exact read-only source coordinates for one uniquely resolved callable. Use when an editor needs outer, name, body, insertion-anchor, or indentation coordinates; do NOT use to mutate source or locate classes, fields, variables, or arbitrary statements. Seed grammar is {\"kind\":\"symbol\",\"name\":\"run\",\"file\":\"src/main.rs\"} or {\"kind\":\"loc\",\"file\":\"src/main.rs\",\"line\":42}. Returns a coordinate-only SymbolSpans result and never echoes the callable body. Example: {\"seed\":{\"kind\":\"symbol\",\"name\":\"run\",\"file\":\"src/main.rs\"}}.",
        symbol_spans_schema(),
        Box::new(nav_symbol_spans),
    ));
    r.register(tool_with_handler(
        "nav_callers",
        "Callers",
        "Finds functions that call a seed function, expanding backward through call edges. Use when you need incoming call evidence; do NOT use when you want outgoing callees or a module-level dependency map. Seed grammar is {\"kind\":\"symbol\",\"name\":\"run\",\"file\":\"src/main.rs\"} or {\"kind\":\"loc\",\"file\":\"src/main.rs\",\"line\":42}; depth is 0..5, max_results is 1..1000, verbosity is concise or detailed. Returns Evidence items for caller functions. Example: {\"seed\":{\"kind\":\"symbol\",\"name\":\"run\",\"file\":\"src/main.rs\"},\"depth\":2,\"max_results\":25,\"verbosity\":\"concise\"}.",
        callers_schema(),
        Box::new(nav_callers),
    ));
    r.register(tool_with_handler(
        "nav_callees",
        "Callees",
        "Finds functions called by a seed function, expanding forward through call edges. Use when you need outgoing call evidence; do NOT use for incoming callers or whole-repo module edges. Seed grammar is {\"kind\":\"symbol\",\"name\":\"handler\",\"file\":\"src/server.rs\"} or {\"kind\":\"loc\",\"file\":\"src/server.rs\",\"line\":18}; depth is 0..5, max_results is 1..1000, verbosity is concise or detailed. Returns Evidence items for callee functions and unresolved call sites. Example: {\"seed\":{\"kind\":\"loc\",\"file\":\"src/server.rs\",\"line\":18},\"depth\":1,\"max_results\":50,\"verbosity\":\"detailed\"}.",
        callees_schema(),
        Box::new(nav_callees),
    ));
    r.register(tool_with_handler(
        "nav_ego_graph",
        "Ego Graph",
        "Builds a local CPG graph around a seed symbol or location. Use when you need nearby structural, call, return, data-flow, control-flow, contains, or field ownership edges; do NOT use for a flat caller/callee list. Seed grammar is {\"kind\":\"symbol\",\"name\":\"parse\",\"file\":\"src/parser.rs\"} or {\"kind\":\"loc\",\"file\":\"src/parser.rs\",\"line\":77}; hops is 0..5, max_results is 1..1000 nodes, edges contains Call, Return, DataFlow, Contains, ControlFlow, or FieldOf. Returns Evidence with graph nodes and edges. Example: {\"seed\":{\"kind\":\"symbol\",\"name\":\"parse\",\"file\":\"src/parser.rs\"},\"hops\":2,\"edges\":[\"Call\",\"DataFlow\"],\"max_results\":100}.",
        ego_graph_schema(),
        Box::new(nav_ego_graph),
    ));
    r.register(tool_with_handler(
        "nav_module_deps",
        "Module Dependencies",
        "Lists outbound module dependencies for one repository file. Use when you need target files reached by resolved cross-file calls or unresolved import labels; do NOT use for symbol-level caller/callee exploration. Inputs are file string, optional max_results 1..1000, and optional verbosity concise or detailed. Returns Evidence items whose locations identify dependency target files plus warnings for unresolved modules or skipped paths. Example: {\"file\":\"src/main.rs\",\"max_results\":20,\"verbosity\":\"concise\"}.",
        module_deps_schema(),
        Box::new(nav_module_deps),
    ));
    r.register(tool_with_handler(
        "nav_repo_map",
        "Repo Map",
        "Builds the whole-repository module graph from indexed files and resolved cross-file call dependencies. Use when you need a file-level overview; do NOT use when you need exact symbols at a line or caller/callee chains for one function. Input is optional max_results 1..1000 bounding graph nodes. Returns Evidence with graph nodes for files and ModuleDep edges. Example: {\"max_results\":200}.",
        repo_map_schema(),
        Box::new(nav_repo_map),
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
        description: format!("{description} {SNAPSHOT_VIEW_HEDGE}"),
        input_schema,
        annotations: ToolAnnotations::read_only(title),
        runtime_behavior: None,
        handler,
    }
}

fn nav_nodes_at(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_nodes_at(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let evidence = queries::nodes_at(ctx.session, &input.file, input.line);
    let total = evidence.items.len();
    let view_basis = evidence.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
        evidence,
        total,
        0,
        false,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        NavigationViewKind::NodesAt,
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
    )
}

fn nav_symbol_spans(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_symbol_spans(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let result = match queries::symbol_spans(ctx.session, symbol, file, location.as_deref()) {
        Ok(result) => result,
        Err(error) => return query_error_result(error),
    };
    shape_structured_value(
        serde_json::to_value(result).expect("SymbolSpans serializes"),
        ctx.cap,
        ctx.structured_content_mode,
    )
}

fn nav_callers(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callers(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let evidence =
        match queries::callers(ctx.session, symbol, file, location.as_deref(), input.depth) {
            Ok(evidence) => evidence,
            Err(error) => return query_error_result(error),
        };
    let (canonical, total, max_results_clipped) = clip_flat(evidence, input.max_results);
    let view_basis = canonical.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
        canonical,
        total,
        0,
        max_results_clipped,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        NavigationViewKind::Callers,
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
    )
}

fn nav_callees(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callees(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let view_kind = NavigationViewKind::Callees {
        depth: input.depth,
        seed_file: seed_file(&input.seed),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let evidence =
        match queries::callees(ctx.session, symbol, file, location.as_deref(), input.depth) {
            Ok(evidence) => evidence,
            Err(error) => return query_error_result(error),
        };
    let (canonical, total, max_results_clipped) = clip_flat(evidence, input.max_results);
    let view_basis = canonical.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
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
    )
}

fn nav_ego_graph(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_ego(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let edges = input.edges.iter().map(String::as_str).collect::<Vec<_>>();
    let evidence = match queries::ego_graph(
        ctx.session,
        symbol,
        file,
        location.as_deref(),
        input.hops,
        &edges,
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let total_edges = evidence.graph.as_ref().map(|g| g.edges.len()).unwrap_or(0);
    let (canonical, total, max_results_clipped) = clip_graph(evidence, input.max_results);
    let view_basis = canonical.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
        canonical,
        total,
        total_edges,
        max_results_clipped,
        Verbosity::Concise,
        ctx.cap,
        input.view,
        NavigationViewKind::EgoGraph,
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
    )
}

fn nav_module_deps(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_module_deps(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let evidence = module_graph::module_deps(ctx.session, &input.file);
    let (canonical, total, max_results_clipped) = clip_flat(evidence, input.max_results);
    let view_basis = canonical.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
        canonical,
        total,
        0,
        max_results_clipped,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        NavigationViewKind::ModuleDeps {
            file: input.file.clone(),
        },
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
    )
}

fn nav_repo_map(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_repo_map(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let evidence = module_graph::repo_map(ctx.session);
    let total_edges = evidence.graph.as_ref().map(|g| g.edges.len()).unwrap_or(0);
    let (canonical, total, max_results_clipped) = clip_graph(evidence, input.max_results);
    let view_basis = canonical.clone();
    shape_navigation_result_with_reserve(
        ctx.session,
        &view_basis,
        canonical,
        total,
        total_edges,
        max_results_clipped,
        Verbosity::Concise,
        ctx.cap,
        input.view,
        NavigationViewKind::RepoMap,
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
    )
}

fn seed_file(seed: &SeedInput) -> Option<String> {
    match seed {
        SeedInput::Symbol {
            file: Some(file), ..
        }
        | SeedInput::Loc { file, .. } => Some(file.clone()),
        SeedInput::Symbol { file: None, .. } => None,
    }
}

fn clip_flat(mut evidence: Evidence, max_results: usize) -> (Evidence, usize, bool) {
    let total = evidence.items.len();
    let n = max_results.min(total);
    evidence.items.truncate(n);
    (evidence, total, n < total)
}

fn clip_graph(mut evidence: Evidence, max_results: usize) -> (Evidence, usize, bool) {
    let total = evidence
        .graph
        .as_ref()
        .map(|graph| graph.nodes.len())
        .unwrap_or(0);
    let n = max_results.min(total);
    if let Some(graph) = &mut evidence.graph {
        graph.nodes.truncate(n);
        graph.edges.retain(|edge| edge.from < n && edge.to < n);
    }
    (evidence, total, n < total)
}

fn output_verbosity(verbosity: InputVerbosity) -> Verbosity {
    match verbosity {
        InputVerbosity::Concise => Verbosity::Concise,
        InputVerbosity::Detailed => Verbosity::Detailed,
    }
}

fn seed_schema() -> serde_json::Value {
    json!({
        "oneOf": [
            {
                "type": "object",
            "additionalProperties": false,
                "properties": {
                    "kind": { "const": "symbol" },
                    "name": { "type": "string" },
                    "file": { "type": "string" }
                },
                "required": ["kind", "name"]
            },
            {
                "type": "object",
            "additionalProperties": false,
                "properties": {
                    "kind": { "const": "loc" },
                    "file": { "type": "string" },
                    "line": { "type": "integer", "minimum": 1 }
                },
                "required": ["kind", "file", "line"]
            }
        ]
    })
}

fn verbosity_schema() -> serde_json::Value {
    json!({ "enum": ["concise", "detailed"] })
}

fn format_schema() -> serde_json::Value {
    json!({ "enum": ["canonical_json", "agent_markdown", "agent_json"] })
}

fn profile_schema(values: &[&str]) -> serde_json::Value {
    json!({ "enum": values })
}

fn snippets_schema() -> serde_json::Value {
    json!({ "enum": ["none", "line", "symbol_header"] })
}

fn group_by_schema() -> serde_json::Value {
    json!({ "enum": ["none", "file", "symbol"] })
}

fn max_view_bytes_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 1, "maximum": 80000 })
}

fn max_results_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 1, "maximum": 1000 })
}

fn depth_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 0, "maximum": 5 })
}

fn hops_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 0, "maximum": 5 })
}

fn edges_schema() -> serde_json::Value {
    json!({
        "type": "array",
        "items": {
            "enum": ["Call", "Return", "DataFlow", "Contains", "ControlFlow", "FieldOf"]
        }
    })
}

fn nodes_at_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "file": { "type": "string" },
            "line": { "type": "integer", "minimum": 1 },
            "verbosity": verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["seed", "edit_context", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["file", "line"]
    })
}

fn symbol_spans_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "seed": seed_schema()
        },
        "required": ["seed"]
    })
}

fn callers_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "seed": seed_schema(),
            "depth": depth_schema(),
            "max_results": max_results_schema(),
            "verbosity": verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["impact", "edit_context", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["seed"]
    })
}

fn callees_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "seed": seed_schema(),
            "depth": depth_schema(),
            "max_results": max_results_schema(),
            "verbosity": verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["dependencies", "edit_context", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["seed"]
    })
}

fn ego_graph_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "seed": seed_schema(),
            "hops": hops_schema(),
            "edges": edges_schema(),
            "max_results": max_results_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["graph", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["seed"]
    })
}

fn module_deps_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "file": { "type": "string" },
            "max_results": max_results_schema(),
            "verbosity": verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["dependencies", "orientation", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["file"]
    })
}

fn repo_map_schema() -> serde_json::Value {
    json!({
        "type": "object",
            "additionalProperties": false,
        "properties": {
            "max_results": max_results_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["orientation", "graph", "audit"]),
            "snippets": snippets_schema(),
            "group_by": group_by_schema(),
            "max_view_bytes": max_view_bytes_schema()
        }
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::session::{CacheMode, ServerConfig, SessionProvider};
    use prism::navigation::NavigationSession;

    pub(crate) fn session(files: &[(&str, &str)]) -> NavigationSession {
        let dir = tempfile::tempdir().unwrap();
        for (name, source) in files {
            let path = dir.path().join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, source).unwrap();
        }
        let cfg = ServerConfig {
            repo_root: dir.path().to_path_buf(),
            cache: CacheMode::NoCache,
            refresh_policy: crate::RefreshPolicy::WarnOnly,
            startup: crate::StartupMode::Eager,
            first_call_wait: std::time::Duration::from_secs(20),
        };
        let provider = SessionProvider::bootstrap(&cfg).expect("bootstrap");
        NavigationSession {
            repo: provider.session().repo.clone(),
            index: provider.session().index.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nodes_at_ok() {
        let s = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let default_out = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"a.py","line":1}),
        );
        assert!(!default_out.is_error);
        assert!(default_out.content_text.starts_with("# Prism Evidence"));
        assert_eq!(
            default_out.meta["prism/content_text_format"],
            json!("agent_markdown")
        );

        let out = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"a.py","line":1,"format":"canonical_json"}),
        );
        assert!(!out.is_error);
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(v["query"], "nodes-at:a.py:1");
    }

    #[test]
    fn nodes_at_bad_line_iserror() {
        let s = test_support::session(&[("a.py", "x=1\n")]);
        let out = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"a.py","line":0}),
        );
        assert!(out.is_error);
    }

    #[test]
    fn symbol_spans_returns_dedicated_coordinates_and_strict_errors() {
        let s = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let registry = ToolRegistry::nav_v1();
        let tool = registry.get("nav_symbol_spans").unwrap();
        let out = (tool.handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"f","file":"a.py"}}),
        );
        assert!(!out.is_error);
        let value: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(value["schema_version"], "1.0");
        assert_eq!(value["symbol_span"]["file"], "a.py");
        assert!(value["name_span"]["start_byte"].is_number());
        assert!(value["body_span"]["end_byte"].is_number());
        assert!(!out.content_text.contains("return 1"));
        assert_eq!(out.structured.as_ref().unwrap(), &value);

        let missing = (tool.handler)(&ToolContext::for_test(&s), &json!({}));
        assert!(missing.is_error);
        let unknown = (tool.handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"f"},"extra":true}),
        );
        assert!(unknown.is_error);
        let escaping = (tool.handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"loc","file":"/etc/passwd","line":1}}),
        );
        assert!(escaping.is_error);
    }

    #[test]
    fn symbol_spans_respects_wire_cap_and_structured_content_mode() {
        let name = "f".repeat(15_000);
        let source = format!("def {name}():\n    return 1\n");
        let s = test_support::session(&[("a.py", source.as_str())]);
        let registry = ToolRegistry::nav_v1();
        let tool = registry.get("nav_symbol_spans").unwrap();
        let mode = crate::output::StructuredContentMode::OmitDefaultPath;
        let cap = crate::output::MAX_RESULT_CHARS_FLOOR;
        let ctx = ToolContext::new(
            &s,
            cap,
            crate::concise_shape::ConciseShapeMode::default(),
            mode,
        );
        let out = (tool.handler)(
            &ctx,
            &json!({"seed":{"kind":"symbol","name":name,"file":"a.py"}}),
        );
        assert!(
            out.wire_len(mode) <= crate::transport::payload_budget(cap),
            "custom result must fit the transport payload budget"
        );
        assert!(
            out.is_error,
            "an indivisible oversized coordinate result must fail closed"
        );

        let normal = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let normal_out = (tool.handler)(
            &ToolContext::for_test(&normal),
            &json!({"seed":{"kind":"symbol","name":"f","file":"a.py"}}),
        );
        assert!(normal_out
            .to_call_tool_result_value(crate::output::StructuredContentMode::Always)
            .get("structuredContent")
            .is_some());
        assert!(normal_out
            .to_call_tool_result_value(mode)
            .get("structuredContent")
            .is_none());
    }

    #[test]
    fn nodes_at_escaping_file_is_empty_skippedpath() {
        let s = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let out = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"/etc/passwd","line":1,"format":"canonical_json"}),
        );
        assert!(!out.is_error);
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert!(v["items"].as_array().unwrap().is_empty());
        assert!(v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["kind"] == "SkippedPath"));
    }

    #[test]
    fn callees_scoped_seed() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"run","file":"main.py"},"format":"canonical_json"}),
        );
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert!(v["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["symbol"]["Function"]["name"] == "helper"));
    }

    #[test]
    fn callers_ambiguous_seed_iserror() {
        let s = test_support::session(&[
            ("a.py", "def run():\n    return 1\n"),
            ("b.py", "def run():\n    return 2\n"),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"run"}}),
        );
        assert!(out.is_error);
    }

    #[test]
    fn ego_escaping_seed_iserror() {
        // M9 seed divergence
        let s = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let out = (ToolRegistry::nav_v1().get("nav_ego_graph").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"loc","file":"/etc/passwd","line":1}}),
        );
        assert!(out.is_error);
    }

    #[test]
    fn repo_map_graph_in_bounds() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_repo_map").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"max_results":1,"format":"canonical_json"}),
        );
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let n = v["graph"]["nodes"].as_array().unwrap().len();
        assert!(v["graph"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| (e["from"].as_u64().unwrap() as usize) < n
                && (e["to"].as_u64().unwrap() as usize) < n));
    }

    #[test]
    fn module_deps_lists_targets() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1()
            .get("nav_module_deps")
            .unwrap()
            .handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"main.py","format":"canonical_json"}),
        );
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let items = v["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i["location"]["file"] == "util.py"));
        assert!(items.iter().all(|item| item.get("code").is_none()));
    }

    #[test]
    fn agent_markdown_keeps_canonical_structured_content() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef one():\n    return target()\n\ndef two():\n    return target()\n",
        )]);
        let default = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "max_results":1
            }),
        );
        let agent = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "max_results":1,
                "format":"agent_markdown",
                "group_by":"file"
            }),
        );

        assert_eq!(agent.structured, default.structured);
        assert!(agent.content_text.starts_with("# Prism Evidence"));
        assert_eq!(
            agent.meta["prism/content_text_format"],
            json!("agent_markdown")
        );
        assert_eq!(agent.meta["prism/view_schema_version"], json!("0.4"));
        assert_eq!(
            agent.meta["prism/view_indexing_policy"],
            json!("code_role_v1")
        );
        assert_eq!(agent.meta["prism/schema_version"], json!("0.2"));
        assert!(agent.content_text.contains("## a.py (items="));
        assert!(agent.content_text.contains(" files=1 exact="));
        assert!(agent.content_text.contains("code: production="));
        assert!(agent.content_text.contains("production="));
        assert!(agent.content_text.contains("code=production"));
    }

    #[test]
    fn agent_json_view_is_json_content_text() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef caller():\n    return target()\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "format":"agent_json",
                "profile":"impact"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert_eq!(view["profile"], "impact");
        assert_eq!(out.meta["prism/content_text_format"], json!("agent_json"));
        assert_eq!(out.meta["prism/view_schema_version"], json!("0.4"));
        assert_eq!(
            out.meta["prism/view_indexing_policy"],
            json!("code_role_v1")
        );
        assert_eq!(out.meta["prism/schema_version"], json!("0.2"));
        assert_eq!(view["meta"]["schema_version"], json!("0.4"));
        assert_eq!(view["meta"]["indexing_policy"], json!("code_role_v1"));
        let item = &view["groups"][0]["items"][0];
        assert_eq!(item["location"]["display"], item["loc"]);
        assert_eq!(item["location"]["file"], "a.py");
        assert!(item["location"]["start_byte"].is_number());
        assert_eq!(item["symbol_ref"]["Function"]["name"], "caller");
        assert!(item["reasons"].as_array().unwrap().len() >= 1);
        assert_eq!(item["code"]["role"], "production");
        assert_eq!(item["code"]["is_test"], false);
        assert!(item["code"]["reasons"].as_array().unwrap().is_empty());
        assert_eq!(view["summary"]["production"], 1);
        assert_eq!(view["summary"]["test"], 0);
        assert_eq!(view["groups"][0]["code"]["production"], 1);
        assert_eq!(view["groups"][0]["code"]["test"], 0);
    }

    #[test]
    fn agent_json_code_counts_distinguish_production_and_test_callers() {
        let s = test_support::session(&[
            (
                "target.py",
                "def target():\n    return 1\n\ndef prod_caller():\n    return target()\n",
            ),
            (
                "tests/test_target.py",
                "from target import target\n\ndef test_caller():\n    return target()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"target.py"},
                "format":"agent_json",
                "profile":"impact",
                "group_by":"none"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let items = view["items"].as_array().unwrap();
        let prod = items
            .iter()
            .find(|item| item["location"]["file"] == "target.py")
            .expect("production caller");
        let test = items
            .iter()
            .find(|item| item["location"]["file"] == "tests/test_target.py")
            .expect("test caller");

        assert_eq!(prod["code"]["role"], "production");
        assert_eq!(prod["code"]["is_test"], false);
        assert_eq!(test["code"]["role"], "test");
        assert_eq!(test["code"]["is_test"], true);
        assert_eq!(
            test["code"]["reasons"],
            json!(["path_component:tests", "filename_prefix:test_"])
        );
        assert_eq!(view["summary"]["production"], 1);
        assert_eq!(view["summary"]["test"], 1);
    }

    #[test]
    fn impact_profile_groups_by_symbol_unless_group_by_none_is_explicit() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef one():\n    return target()\n\ndef two():\n    return target()\n",
        )]);
        let grouped = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "format":"agent_json",
                "profile":"impact"
            }),
        );
        let grouped_view: serde_json::Value = serde_json::from_str(&grouped.content_text).unwrap();
        assert!(grouped_view["groups"].as_array().unwrap().len() >= 2);
        assert_eq!(grouped_view["meta"]["group_by"], "symbol");
        let first_group = &grouped_view["groups"][0];
        assert!(first_group["file_count"].as_u64().unwrap() >= 1);
        assert!(first_group["trust"]["exact"].as_u64().unwrap() >= 1);
        assert!(!first_group["representative_locations"]
            .as_array()
            .unwrap()
            .is_empty());

        let ungrouped = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "format":"agent_json",
                "profile":"impact",
                "group_by":"none"
            }),
        );
        let ungrouped_view: serde_json::Value =
            serde_json::from_str(&ungrouped.content_text).unwrap();
        assert!(ungrouped_view.get("groups").is_none());
        assert!(ungrouped_view["items"].as_array().unwrap().len() >= 2);
        assert_eq!(ungrouped_view["meta"]["group_by"], "none");
    }

    #[test]
    fn module_deps_symbolless_resolved_target_is_exact_not_unresolved() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1()
            .get("nav_module_deps")
            .unwrap()
            .handler)(
            &ToolContext::for_test(&s),
            &json!({
                "file":"main.py",
                "format":"agent_json",
                "profile":"dependencies",
                "group_by":"none"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let util_item = view["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["loc"].as_str().unwrap().starts_with("util.py:"))
            .expect("resolved util.py dependency item");
        assert_eq!(util_item["trust"], "exact");
        assert_eq!(util_item["location"]["display"], util_item["loc"]);
        assert!(util_item.get("symbol_ref").is_none());
        assert!(view["summary"]["exact"].as_u64().unwrap() >= 1);
    }

    #[test]
    fn module_deps_next_queries_keep_call_site_on_source_file() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1()
            .get("nav_module_deps")
            .unwrap()
            .handler)(
            &ToolContext::for_test(&s),
            &json!({
                "file":"main.py",
                "format":"agent_json",
                "profile":"dependencies",
                "group_by":"none"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let queries = view["next_queries"].as_array().unwrap();
        assert!(queries.iter().any(|query| {
            query["tool"] == "nav_nodes_at"
                && query["reason"] == "call_site"
                && query["arguments"]["file"] == "main.py"
                && query["arguments"]["line"] == 4
        }));
        let call_site = queries
            .iter()
            .find(|query| {
                query["tool"] == "nav_nodes_at"
                    && query["reason"] == "call_site"
                    && query["arguments"]["file"] == "main.py"
                    && query["arguments"]["line"] == 4
            })
            .expect("source-file call-site hint");
        assert_eq!(call_site["source_location"]["kind"], "call_site");
        assert_eq!(call_site["source_location"]["file"], "main.py");
        assert_eq!(call_site["source_location"]["line"], 4);
        assert!(call_site["source_location"].get("start_byte").is_none());
        let dependency_target = queries
            .iter()
            .find(|query| {
                query["tool"] == "nav_nodes_at"
                    && query["reason"] == "dependency_target"
                    && query["arguments"]["file"] == "util.py"
                    && query["arguments"]["line"] == 1
            })
            .expect("dependency target hint");
        assert!(dependency_target["source_location"]["start_byte"].is_number());
        assert_eq!(dependency_target["source_location"]["kind"], "item");
        assert!(queries.iter().any(|query| {
            query["tool"] == "nav_nodes_at"
                && query["reason"] == "dependency_target"
                && query["arguments"]["file"] == "util.py"
                && query["arguments"]["line"] == 1
        }));
        assert!(!queries.iter().any(|query| {
            query["reason"] == "call_site"
                && query["arguments"]["file"] == "util.py"
                && query["arguments"]["line"] == 4
        }));
    }

    #[test]
    fn transitive_exact_score_discount_is_not_fallback() {
        let s = test_support::session(&[(
            "a.py",
            "def a():\n    return b()\n\ndef b():\n    return c()\n\ndef c():\n    return 1\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"a","file":"a.py"},
                "depth":2,
                "format":"agent_json",
                "profile":"dependencies",
                "group_by":"none"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let discounted = view["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["score"].as_f64().unwrap() < 1.0)
            .expect("transitive discounted item");
        assert_eq!(discounted["trust"], "exact");
        assert_eq!(view["summary"]["fallback"], 0);
    }

    #[test]
    fn callees_next_queries_keep_call_site_on_seed_file() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"run","file":"main.py"},
                "format":"agent_json",
                "profile":"dependencies"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let queries = view["next_queries"].as_array().unwrap();
        assert!(queries.iter().any(|query| {
            query["tool"] == "nav_nodes_at"
                && query["reason"] == "call_site"
                && query["arguments"]["file"] == "main.py"
                && query["arguments"]["line"] == 4
        }));
        let call_site = queries
            .iter()
            .find(|query| {
                query["tool"] == "nav_nodes_at"
                    && query["reason"] == "call_site"
                    && query["arguments"]["file"] == "main.py"
                    && query["arguments"]["line"] == 4
            })
            .expect("seed-file call-site hint");
        assert_eq!(call_site["source_location"]["kind"], "call_site");
        assert_eq!(call_site["source_location"]["file"], "main.py");
        assert!(call_site["source_location"].get("start_byte").is_none());
        assert!(queries.iter().any(|query| {
            query["tool"] == "nav_nodes_at"
                && query["reason"] == "callee_definition"
                && query["arguments"]["file"] == "util.py"
                && query["arguments"]["line"] == 1
        }));
        let callee_definition = queries
            .iter()
            .find(|query| {
                query["tool"] == "nav_nodes_at"
                    && query["reason"] == "callee_definition"
                    && query["arguments"]["file"] == "util.py"
                    && query["arguments"]["line"] == 1
            })
            .expect("callee definition hint");
        assert_eq!(callee_definition["source_location"]["kind"], "item");
        assert!(callee_definition["source_location"]["start_byte"].is_number());
        assert!(!queries.iter().any(|query| {
            query["reason"] == "call_site"
                && query["arguments"]["file"] == "util.py"
                && query["arguments"]["line"] == 4
        }));
    }

    #[test]
    fn repo_map_orientation_hints_modules_without_node_trust() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "from util import helper\n\ndef run():\n    return helper()\n",
            ),
            (
                "tests/test_main.py",
                "from main import run\n\ndef test_run():\n    return run()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_repo_map").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "format":"agent_json",
                "profile":"orientation"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        assert!(view["next_queries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|query| {
                query["tool"] == "nav_module_deps" && query["reason"] == "inspect_module"
            }));
        let inspect_module = view["next_queries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|query| query["tool"] == "nav_module_deps" && query["reason"] == "inspect_module")
            .expect("repo-map inspect-module hint");
        assert_eq!(inspect_module["source_location"]["kind"], "graph_node");
        assert!(inspect_module["source_location"]["start_byte"].is_number());
        assert!(view["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|node| {
                node.get("trust").is_none()
                    && node.get("location").is_some()
                    && node.get("code").is_some()
            }));
        let test_node = view["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["location"]["file"] == "tests/test_main.py")
            .expect("test graph node");
        assert_eq!(test_node["code"]["role"], "test");
        assert_eq!(
            test_node["code"]["reasons"],
            json!(["path_component:tests", "filename_prefix:test_"])
        );
        let graph_nodes = view["graph"]["nodes"].as_array().unwrap();
        let production_nodes = graph_nodes
            .iter()
            .filter(|node| node["code"]["role"] == "production")
            .count() as u64;
        let test_nodes = graph_nodes
            .iter()
            .filter(|node| node["code"]["role"] == "test")
            .count() as u64;
        assert!(production_nodes >= 1);
        assert!(test_nodes >= 1);
        assert_eq!(view["summary"]["production"], production_nodes);
        assert_eq!(view["summary"]["test"], test_nodes);
        assert_eq!(view["summary"]["exact"], 0);
    }

    #[test]
    fn repo_map_markdown_labels_graph_nodes() {
        let s = test_support::session(&[
            ("main.py", "def run():\n    return 1\n"),
            (
                "tests/test_main.py",
                "from main import run\n\ndef test_run():\n    return run()\n",
            ),
        ]);
        let out = (ToolRegistry::nav_v1().get("nav_repo_map").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "format":"agent_markdown",
                "profile":"orientation"
            }),
        );
        assert!(out.content_text.contains("code: production="));
        assert!(out.content_text.contains("main.py"));
        assert!(out.content_text.contains("code=production"));
        assert!(out.content_text.contains("tests/test_main.py"));
        assert!(out.content_text.contains("code=test"));
    }

    #[test]
    fn callers_line_snippet_uses_call_site_line() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef caller():\n    return target()\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "format":"agent_json",
                "profile":"impact",
                "snippets":"line"
            }),
        );
        let view: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let item = &view["groups"][0]["items"][0];
        assert_eq!(item["snippet"], "5:     return target()");
        let queries = view["next_queries"].as_array().unwrap();
        let call_site = queries
            .iter()
            .find(|query| {
                query["tool"] == "nav_nodes_at"
                    && query["reason"] == "call_site"
                    && query["arguments"]["file"] == "a.py"
                    && query["arguments"]["line"] == 5
            })
            .expect("caller call-site hint");
        assert_eq!(call_site["source_location"]["kind"], "call_site");
        assert_eq!(call_site["source_location"]["file"], "a.py");
        assert_eq!(call_site["source_location"]["line"], 5);
        assert!(call_site["source_location"].get("start_byte").is_none());
    }

    #[test]
    fn callees_line_snippet_is_omitted_for_transitive_depth() {
        let s = test_support::session(&[(
            "a.py",
            "def a():\n    return b()\n\ndef b():\n    return c()\n\ndef c():\n    return 1\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"a","file":"a.py"},
                "depth":2,
                "format":"agent_markdown",
                "snippets":"line"
            }),
        );
        assert!(!out.content_text.contains("return b()"));
        assert!(!out.content_text.contains("return c()"));
    }

    #[test]
    fn max_view_bytes_clips_only_agent_view() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef one():\n    return target()\n\ndef two():\n    return target()\n\ndef three():\n    return target()\n",
        )]);
        let default = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"}
            }),
        );
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({
                "seed":{"kind":"symbol","name":"target","file":"a.py"},
                "format":"agent_markdown",
                "max_view_bytes":1
            }),
        );
        assert!(out.content_text.len() <= 1);
        assert_eq!(out.structured, default.structured);
        assert_eq!(
            out.meta["prism/content_text_format"],
            json!("agent_markdown")
        );
        assert_eq!(out.meta["prism/view_schema_version"], json!("0.4"));
        assert_eq!(out.meta["prism/view_profile"], json!("impact"));
        assert_eq!(
            out.meta["prism/view_indexing_policy"],
            json!("code_role_v1")
        );
        assert_eq!(out.meta["prism/view_clipped"], json!(true));
    }

    fn ctx_with_concise_shape(
        session: &prism::navigation::NavigationSession,
        mode: crate::concise_shape::ConciseShapeMode,
    ) -> ToolContext<'_> {
        ToolContext::new(
            session,
            crate::output::resolve_cap(),
            mode,
            crate::output::StructuredContentMode::default(),
        )
    }

    #[test]
    fn default_path_slim_mode_slims_default_concise_items() {
        // S3: default verbosity is Concise (no `verbosity` argument), and the canonical_json
        // response is what `PRISM_MCP_CONCISE_SHAPE=slim` transforms.
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef caller():\n    return target()\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ctx_with_concise_shape(&s, crate::concise_shape::ConciseShapeMode::Slim),
            &json!({"seed":{"kind":"symbol","name":"target","file":"a.py"},"format":"canonical_json"}),
        );
        assert!(!out.is_error);
        let v: serde_json::Value = serde_json::from_str(&out.content_text).unwrap();
        let item = &v["items"][0];
        assert!(item["symbol"]["Function"].get("start_byte").is_none());
        assert!(item["symbol"]["Function"].get("ordinal").is_none());
        assert!(
            item.get("location").is_none(),
            "location duplicating the symbol span must be dropped: {item}"
        );
        assert!(!item.as_object().unwrap().contains_key("snippet"));
        assert!(!item["why"].as_array().unwrap().is_empty());
        // Structured (when present) mirrors the same slim projection.
        assert_eq!(out.structured.as_ref(), Some(&v));
    }

    #[test]
    fn default_path_legacy_mode_is_byte_unchanged() {
        // Explicit Legacy (the opt-out value; live env default is slim since 2026-07-03) —
        // must be byte-identical to a ToolContext that never mentions the mode at all
        // (`for_test`'s default, which deliberately stays Legacy).
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef caller():\n    return target()\n",
        )]);
        let args = json!({"seed":{"kind":"symbol","name":"target","file":"a.py"},"format":"canonical_json"});
        let default_ctx_out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &args,
        );
        let explicit_legacy_out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ctx_with_concise_shape(&s, crate::concise_shape::ConciseShapeMode::Legacy),
            &args,
        );
        assert_eq!(
            default_ctx_out.content_text,
            explicit_legacy_out.content_text
        );
    }

    #[test]
    fn agent_view_structured_content_is_unaffected_by_slim_mode() {
        // Regression guard for the leakage risk identified during design: `nav_callers`'s default
        // verbosity is Concise, and agent-view composition (`clone_like`) reuses the pre-transform
        // canonical result's `structured` field. If the slim transform were ever applied BEFORE the
        // agent-view branch (instead of only on the early non-agent-view return), the agent view's
        // structuredContent would leak the slim shape — which must never happen (codex-adjudicated:
        // agent views stay unchanged regardless of PRISM_MCP_CONCISE_SHAPE).
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef caller():\n    return target()\n",
        )]);
        let args = json!({
            "seed":{"kind":"symbol","name":"target","file":"a.py"},
            "format":"agent_json",
            "profile":"impact"
        });
        let legacy = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ctx_with_concise_shape(&s, crate::concise_shape::ConciseShapeMode::Legacy),
            &args,
        );
        let slim = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ctx_with_concise_shape(&s, crate::concise_shape::ConciseShapeMode::Slim),
            &args,
        );
        assert_eq!(
            legacy.structured, slim.structured,
            "agent-view structuredContent must be identical regardless of PRISM_MCP_CONCISE_SHAPE"
        );
        // And it must still carry the FULL (non-slim) item shape: byte fields present.
        let structured = slim.structured.as_ref().unwrap();
        let item = &structured["items"][0];
        assert!(item["symbol"]["Function"]["start_byte"].is_number());
        assert!(item["location"].is_object());
    }

    #[test]
    fn view_controls_require_agent_format() {
        let s = test_support::session(&[("a.py", "def f():\n    return 1\n")]);
        let implicit_default = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"a.py","line":1,"snippets":"line"}),
        );
        assert!(!implicit_default.is_error);
        assert_eq!(
            implicit_default.meta["prism/content_text_format"],
            json!("agent_markdown")
        );

        let out = (ToolRegistry::nav_v1().get("nav_nodes_at").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"file":"a.py","line":1,"format":"canonical_json","snippets":"line"}),
        );
        assert!(out.is_error);
        assert!(out.content_text.contains("agent_markdown"));
    }

    #[test]
    fn schemas_expose_view_controls() {
        let registry = ToolRegistry::nav_v1();
        let schema = &registry.get("nav_callers").unwrap().input_schema;
        assert_eq!(
            schema["properties"]["format"]["enum"],
            json!(["canonical_json", "agent_markdown", "agent_json"])
        );
        assert_eq!(
            schema["properties"]["profile"]["enum"],
            json!(["impact", "edit_context", "audit"])
        );
        // S1: the agent_json shape detail (mentioning symbol_ref) moved from the per-tool
        // description into `initialize`'s `instructions` (see `VIEW_NOTICE`); the description
        // itself now only hedges to it.
        assert!(VIEW_NOTICE.contains("symbol_ref"));
        assert!(registry
            .get("nav_callers")
            .unwrap()
            .description
            .contains("see server instructions"));
    }

    #[test]
    fn default_ego_and_repo_map_render_graph_edges_and_respect_max_results() {
        let s = test_support::session(&[
            ("util.py", "def helper():\n    return 1\n"),
            (
                "main.py",
                "import util\n\ndef run():\n    return util.helper()\n",
            ),
        ]);
        let ego = (ToolRegistry::nav_v1().get("nav_ego_graph").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"run","file":"main.py"},"hops":1,"edges":["Call"]}),
        );
        assert!(!ego.is_error);
        assert!(
            ego.content_text.contains("### Edges\n"),
            "{}",
            ego.content_text
        );
        assert!(
            ego.content_text.contains("->") && ego.content_text.contains("(Call)"),
            "{}",
            ego.content_text
        );

        let repo_map = (ToolRegistry::nav_v1().get("nav_repo_map").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({}),
        );
        assert!(!repo_map.is_error);
        assert!(
            repo_map.content_text.contains("### Edges\n")
                && repo_map.content_text.contains("(ModuleDep)"),
            "{}",
            repo_map.content_text
        );

        let clipped_map = (ToolRegistry::nav_v1().get("nav_repo_map").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"max_results":1}),
        );
        assert!(
            clipped_map
                .content_text
                .contains("nodes: 1 of 2, edges: 0 of 1"),
            "{}",
            clipped_map.content_text
        );
        assert!(clipped_map.content_text.contains("truncated: true"));
    }

    #[test]
    fn default_markdown_distinguishes_name_only_trust_and_prints_resolution_kind() {
        let s = test_support::session(&[(
            "app.py",
            "class Worker:\n    def execute_job(self):\n        return 1\n\ndef dispatch(w):\n    return w.execute_job()\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"dispatch","file":"app.py"}}),
        );
        assert!(!out.is_error);
        assert!(
            out.content_text.contains("trust: exact=0 name_only=1"),
            "{}",
            out.content_text
        );
        assert!(
            out.content_text.contains("trust=name_only"),
            "{}",
            out.content_text
        );
        assert!(
            out.content_text.contains("(r6_single_owner)"),
            "{}",
            out.content_text
        );
    }

    #[test]
    fn default_markdown_respects_max_results_cap_on_flat_queries() {
        let s = test_support::session(&[(
            "a.py",
            "def target():\n    return 1\n\ndef one():\n    return target()\n\ndef two():\n    return target()\n",
        )]);
        let out = (ToolRegistry::nav_v1().get("nav_callers").unwrap().handler)(
            &ToolContext::for_test(&s),
            &json!({"seed":{"kind":"symbol","name":"target","file":"a.py"},"max_results":1,"group_by":"none"}),
        );
        assert!(!out.is_error);
        assert!(
            out.content_text.contains("items: 1 of 2\n"),
            "{}",
            out.content_text
        );
        assert!(
            out.content_text.contains("truncated: true\n"),
            "{}",
            out.content_text
        );
        let bullet_count = out
            .content_text
            .lines()
            .filter(|line| line.starts_with("- `a.py:"))
            .count();
        assert_eq!(bullet_count, 1, "{}", out.content_text);
    }

    #[test]
    fn agent_markdown_serves_item_fitting_final_wire_budget_when_double_json_would_overflow() {
        let pad = "x".repeat(40);
        let mut util_src = String::new();
        let mut main_src = String::from("import util\n\ndef run():\n");
        for idx in 0..16 {
            util_src.push_str(&format!(
                "def helper_fn_{idx:02}():  # {pad}\n    return {idx}\n"
            ));
            main_src.push_str(&format!("    util.helper_fn_{idx:02}()\n"));
        }
        let s = test_support::session(&[("util.py", &util_src), ("main.py", &main_src)]);
        let cap = 12_000;
        let ctx = ToolContext::new(
            &s,
            cap,
            crate::concise_shape::ConciseShapeMode::Legacy,
            crate::output::StructuredContentMode::Always,
        );

        let canonical = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ctx,
            &json!({
                "seed": {"kind": "symbol", "name": "run", "file": "main.py"},
                "format": "canonical_json",
                "verbosity": "detailed"
            }),
        );
        assert!(!canonical.is_error);
        let canonical_items = canonical.structured.as_ref().unwrap()["items"]
            .as_array()
            .unwrap()
            .len();
        assert!(
            canonical_items < 16,
            "2x pretty+structured canonical JSON must clip below 16 items under 12 KB cap; got {canonical_items}"
        );

        let markdown = (ToolRegistry::nav_v1().get("nav_callees").unwrap().handler)(
            &ctx,
            &json!({
                "seed": {"kind": "symbol", "name": "run", "file": "main.py"},
                "verbosity": "detailed",
                "group_by": "none"
            }),
        );
        assert!(!markdown.is_error, "{}", markdown.content_text);
        let markdown_structured_items = markdown.structured.as_ref().unwrap()["items"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(
            markdown_structured_items, 16,
            "agent_markdown carrier must not double-charge discarded pretty JSON"
        );
        assert!(
            markdown.content_text.contains("items: 16 of 16\n"),
            "{}",
            markdown.content_text
        );
        assert!(
            markdown.wire_len(crate::output::StructuredContentMode::Always)
                <= crate::transport::payload_budget(cap)
        );
    }
}
