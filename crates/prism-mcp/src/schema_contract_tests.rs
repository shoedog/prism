use crate::{input::*, registry::ToolRegistry};
use serde_json::{json, Value};

fn visit_properties(schema: &Value, path: &str, check: &mut impl FnMut(&str, &Value)) {
    if let Some(properties) = schema["properties"].as_object() {
        for (name, property) in properties {
            let path = format!("{path}.{name}");
            check(&path, property);
            visit_properties(property, &path, check);
        }
    }
    if let Some(variants) = schema["oneOf"].as_array() {
        for (index, variant) in variants.iter().enumerate() {
            visit_properties(variant, &format!("{path}.oneOf[{index}]"), check);
        }
    }
    if let Some(items) = schema.get("items") {
        visit_properties(items, &format!("{path}.items"), check);
    }
}

#[test]
fn every_property_has_a_one_line_description() {
    let mut missing = Vec::new();
    let mut count = 0;
    for tool in ToolRegistry::all_v1().list() {
        visit_properties(&tool.input_schema, tool.name, &mut |path, property| {
            count += 1;
            if !property["description"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && !s.contains(['\r', '\n']))
            {
                missing.push(path.to_owned());
            }
        });
    }
    assert_eq!(count, 96, "include nested properties");
    assert!(missing.is_empty(), "missing descriptions: {missing:?}");
}

fn with_view_defaults(view: ViewOptions, mut defaults: Value) -> Value {
    defaults["format"] = json!(view.format.as_str());
    defaults["profile"] = json!(view.profile.as_str());
    defaults["snippets"] = json!(view.snippets.as_str());
    defaults["max_view_bytes"] = json!(view.max_view_bytes);
    // Omitted grouping depends on the profile and evidence.
    assert!(!view.group_by_explicit);
    defaults
}

fn verbosity(value: Verbosity) -> &'static str {
    match value {
        Verbosity::Concise => "concise",
        Verbosity::Detailed => "detailed",
    }
}

fn parser_defaults(tool: &str) -> Value {
    let seed = json!({"kind":"loc", "file":"a.py", "line":1});
    let seeded = json!({"seed":seed});
    match tool {
        "nav_nodes_at" => {
            let input = parse_nodes_at(&json!({"file":"a.py", "line":1})).unwrap();
            with_view_defaults(input.view, json!({"verbosity":verbosity(input.verbosity)}))
        }
        "nav_callers" => {
            let input = parse_callers(&seeded).unwrap();
            with_view_defaults(
                input.view,
                json!({
                    "depth":input.depth, "max_results":input.max_results,
                    "verbosity":verbosity(input.verbosity), "confidence":input.confidence.as_str()
                }),
            )
        }
        "nav_callees" => {
            let input = parse_callees(&seeded).unwrap();
            with_view_defaults(
                input.view,
                json!({
                    "depth":input.depth, "max_results":input.max_results,
                    "verbosity":verbosity(input.verbosity), "confidence":input.confidence.as_str()
                }),
            )
        }
        "nav_ego_graph" => {
            let input = parse_ego(&seeded).unwrap();
            with_view_defaults(
                input.view,
                json!({
                    "edges":input.edges, "hops":input.hops, "max_results":input.max_results
                }),
            )
        }
        "nav_module_deps" => {
            let input = parse_module_deps(&json!({"file":"a.py"})).unwrap();
            with_view_defaults(
                input.view,
                json!({
                    "max_results":input.max_results, "verbosity":verbosity(input.verbosity)
                }),
            )
        }
        "nav_repo_map" => {
            let input = parse_repo_map(&json!({})).unwrap();
            with_view_defaults(input.view, json!({"max_results":input.max_results}))
        }
        "nav_onboard" => {
            let view = parse_onboard(&json!({})).unwrap();
            json!({"format":view.format.as_str(), "max_view_bytes":view.max_view_bytes})
        }
        "taint_reaches" => {
            let input = parse_taint_reaches(&json!({"sources":[seed]})).unwrap();
            assert!(input.sinks.is_none());
            json!({
                "max_results":input.max_results, "verbosity":verbosity(input.verbosity),
                "format":input.view.format.as_str(), "max_view_bytes":input.view.max_view_bytes
            })
        }
        "nav_symbol_spans" | "refresh_index" => json!({}),
        _ => panic!("add parser coverage for {tool}"),
    }
}

#[test]
fn schema_defaults_match_parser_defaults() {
    let mut mismatches = Vec::new();
    for tool in ToolRegistry::all_v1().list() {
        let mut expected = parser_defaults(tool.name).as_object().unwrap().clone();
        let prefix = format!("{}.", tool.name);
        visit_properties(&tool.input_schema, tool.name, &mut |path, property| {
            let name = path.strip_prefix(&prefix).unwrap();
            let default = expected.remove(name);
            if property.get("default") != default.as_ref() {
                mismatches.push(format!("{path}: expected {default:?}"));
            }
        });
        mismatches.extend(
            expected
                .keys()
                .map(|key| format!("{prefix}{key}: missing property")),
        );
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}
