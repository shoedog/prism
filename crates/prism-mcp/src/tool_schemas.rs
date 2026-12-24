use super::input::{
    DEFAULT_EDGES, DEPTH_DEFAULT, DEPTH_MAX, HOPS_DEFAULT, HOPS_MAX, MAX_RESULTS_CAP,
    MAX_RESULTS_DEFAULT, MAX_VIEW_BYTES_CAP, MAX_VIEW_BYTES_DEFAULT, VALID_EDGES,
};
use serde_json::{json, Value};

fn seed_schema(description: &str) -> Value {
    json!({
        "description": description,
        "oneOf": [
            {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "kind": { "const": "symbol", "description": "By name." },
                    "name": { "type": "string", "description": "Callable name." },
                    "file": { "type": "string", "description": "Optional file scope." }
                },
                "required": ["kind", "name"]
            },
            {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "kind": { "const": "loc", "description": "By shown file and line." },
                    "file": file_schema(),
                    "line": line_schema()
                },
                "required": ["kind", "file", "line"]
            }
        ]
    })
}

fn file_schema() -> Value {
    json!({ "type": "string", "description": "Repo-relative path." })
}

fn line_schema() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "1-based line." })
}

fn verbosity_schema(description: &str) -> Value {
    json!({ "enum": ["concise", "detailed"], "default": "concise", "description": description })
}

fn nav_verbosity_schema() -> Value {
    verbosity_schema("Controls canonical JSON detail.")
}

fn format_schema() -> Value {
    json!({
        "enum": ["canonical_json", "agent_markdown"],
        "default": "agent_markdown",
        "description": "Leave out. The default, Markdown, is the one to read. canonical_json is for programs that parse the answer."
    })
}

fn profile_schema(values: &[&str]) -> Value {
    json!({ "enum": values, "default": values[0], "description": "View layout and follow-ups." })
}

fn snippets_schema(description: &str) -> Value {
    json!({
        "enum": ["none", "line", "symbol_header"],
        "default": "none",
        "description": description
    })
}

fn group_by_schema(description: &str) -> Value {
    json!({
        "enum": ["none", "file", "symbol"],
        "description": description
    })
}

fn integer_option(minimum: usize, maximum: usize, default: usize, description: &str) -> Value {
    json!({
        "type": "integer", "minimum": minimum, "maximum": maximum,
        "default": default, "description": description
    })
}

fn max_view_bytes_schema() -> Value {
    integer_option(
        1,
        MAX_VIEW_BYTES_CAP,
        MAX_VIEW_BYTES_DEFAULT,
        "Leave out unless an answer says that it was clipped.",
    )
}

fn max_results_schema(description: &str) -> Value {
    integer_option(1, MAX_RESULTS_CAP, MAX_RESULTS_DEFAULT, description)
}

fn depth_schema() -> Value {
    integer_option(
        0,
        DEPTH_MAX,
        DEPTH_DEFAULT,
        "1 = direct callers or callees only.",
    )
}

fn edges_schema() -> Value {
    json!({
        "type": "array",
        "description": "Edge types to follow.",
        "default": DEFAULT_EDGES,
        "items": { "enum": VALID_EDGES }
    })
}

pub(crate) fn nodes_at_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "file": file_schema(),
            "line": line_schema(),
            "verbosity": nav_verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["seed", "edit_context", "audit"]),
            "snippets": snippets_schema("Attach the source line at the item location."),
            "group_by": group_by_schema("Omit for profile grouping. none disables it."),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["file", "line"]
    })
}

pub(crate) fn symbol_spans_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "seed": seed_schema("Callable name or location.")
        },
        "required": ["seed"]
    })
}

pub(crate) fn callers_schema() -> Value {
    calls_schema(
        &["impact", "edit_context", "audit"],
        "Attach the call-site line or caller definition header.",
    )
}

pub(crate) fn callees_schema() -> Value {
    calls_schema(&["dependencies", "edit_context", "audit"], "line attaches the call site at depth 1 with a file-scoped seed. symbol_header attaches the item header.")
}

fn calls_schema(profiles: &[&str], snippets: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "seed": seed_schema("Callable name or location."),
            "depth": depth_schema(),
            "max_results": max_results_schema("Match limit before byte cap. A site can match more than one target."),
            "verbosity": nav_verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(profiles),
            "snippets": snippets_schema(snippets),
            "group_by": group_by_schema("Grouping in the audit profile."),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["seed"]
    })
}

pub(crate) fn ego_graph_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "seed": seed_schema("Symbol or location."),
            "hops": integer_option(0, HOPS_MAX, HOPS_DEFAULT, "Edges from seed. 0 keeps the seed."),
            "edges": edges_schema(),
            "max_results": max_results_schema("Node limit before byte cap."),
            "format": format_schema(),
            "profile": profile_schema(&["graph", "audit"]),
            "snippets": snippets_schema("Graph nodes have no snippets."),
            "group_by": group_by_schema("Graph nodes are listed together."),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["seed"]
    })
}

pub(crate) fn module_deps_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "file": file_schema(),
            "max_results": max_results_schema("Item limit before byte cap."),
            "verbosity": nav_verbosity_schema(),
            "format": format_schema(),
            "profile": profile_schema(&["dependencies", "orientation", "audit"]),
            "snippets": snippets_schema("Attach the first source line of the dependency item file."),
            "group_by": group_by_schema("Omit for profile grouping. none disables it."),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["file"]
    })
}

pub(crate) fn repo_map_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "max_results": max_results_schema("Node limit before byte cap."),
            "format": format_schema(),
            "profile": profile_schema(&["orientation", "graph", "audit"]),
            "snippets": snippets_schema("Graph nodes have no snippets."),
            "group_by": group_by_schema("Graph nodes are listed together."),
            "max_view_bytes": max_view_bytes_schema()
        }
    })
}

pub(crate) fn onboard_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "format": format_schema(),
            "max_view_bytes": max_view_bytes_schema()
        }
    })
}

pub(crate) fn taint_reaches_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "sources": {
                "type": "array", "minItems": 1,
                "description": "At least one source seed must resolve.",
                "items": seed_schema("Function parameters or variables at a line.")
            },
            "sinks": {
                "type": "array", "minItems": 1,
                "description": "All sink seeds must resolve. Omit for frontier mode.",
                "items": seed_schema("Function parameters or variables at a line.")
            },
            "max_results": max_results_schema("Max sinks or frontier items before byte cap."),
            "verbosity": verbosity_schema("Detailed adds witness edges and item metadata."),
            "format": format_schema(),
            "max_view_bytes": max_view_bytes_schema()
        },
        "required": ["sources"]
    })
}

pub(crate) fn refresh_index_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}
