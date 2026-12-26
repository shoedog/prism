use super::*;

pub(super) fn nav_callers(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callers(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let (symbol, file, location) = input.seed.to_triple();
    let (mut evidence, mut sites, filtered) = match queries::callers_with_sites(
        ctx.session,
        symbol,
        file,
        location.as_deref(),
        input.depth,
        input.confidence == CallConfidence::Exact,
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let raw = (input.view.format == crate::input::ViewFormat::AgentMarkdown
        && input.view.profile != crate::input::EvidenceProfile::Audit)
        .then(|| evidence.clone());
    if raw.is_some() {
        crate::evidence_view::dedup_callers(&mut evidence.items, &mut sites);
    }
    let raw_clipped = raw
        .as_ref()
        .map(|raw| clip_flat(raw.clone(), input.max_results));
    let (canonical, total, max_results_clipped) = clip_flat(evidence.clone(), input.max_results);
    shape_navigation_result_with_reserve(
        ctx.session,
        &evidence,
        canonical,
        total,
        0,
        max_results_clipped,
        output_verbosity(input.verbosity),
        ctx.cap,
        input.view,
        NavigationViewKind::Callers {
            depth: input.depth,
            confidence: input.confidence,
        },
        ctx.concise_shape_mode,
        ctx.structured_content_mode,
        ctx.view_text_reserve,
        ViewDetails::Calls {
            sites: &sites,
            filtered,
            wire: raw.as_ref().zip(raw_clipped.as_ref()),
        },
    )
}

pub(super) fn nav_callees(ctx: &ToolContext<'_>, args: &serde_json::Value) -> McpToolResult {
    let input = match parse_callees(args) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let view_kind = NavigationViewKind::Callees {
        depth: input.depth,
        seed_file: seed_file(&input.seed),
        confidence: input.confidence,
    };
    let (symbol, file, location) = input.seed.to_triple();
    let (evidence, sites, filtered) = match queries::callees_with_sites(
        ctx.session,
        symbol,
        file,
        location.as_deref(),
        input.depth,
        input.confidence == CallConfidence::Exact,
    ) {
        Ok(evidence) => evidence,
        Err(error) => return query_error_result(error),
    };
    let (canonical, total, max_results_clipped) = clip_flat(evidence.clone(), input.max_results);
    shape_navigation_result_with_reserve(
        ctx.session,
        &evidence,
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
        ViewDetails::Calls {
            sites: &sites,
            filtered,
            wire: None,
        },
    )
}

#[cfg(test)]
mod constructor_tests {
    use super::*;
    use crate::tools::test_support;
    use serde_json::json;

    #[test]
    fn constructor_callers_names_the_target_class_at_each_depth() {
        let s = test_support::session(&[
            ("model.py", "class Model:\n    def __init__(self): pass\n"),
            ("app.py", "from model import Model as Alias\nclass Caller:\n    def __init__(self): Alias()\ndef start(): Caller()\n"),
        ]);
        let registry = ToolRegistry::nav_v1();
        let handler = &registry.get("nav_callers").unwrap().handler;
        for depth in [1, 2] {
            let output = |format| {
                handler(
                    &ToolContext::for_test(&s),
                    &json!({
                        "seed":{"kind":"symbol","name":"__init__","file":"model.py"},
                        "format":format,
                        "depth":depth,
                        "group_by":"none"
                    }),
                )
                .content_text
            };
            let markdown = output("agent_markdown");
            assert!(markdown.contains("constructor of Model"), "{markdown}");
            assert_eq!(
                markdown.contains("constructor of Caller"),
                depth == 2,
                "{markdown}"
            );
            let view: serde_json::Value = serde_json::from_str(&output("agent_json")).unwrap();
            let classes: Vec<_> = view["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|item| item["constructor_class"].as_str())
                .collect();
            assert_eq!(
                classes,
                if depth == 1 {
                    vec!["Model"]
                } else {
                    vec!["Model", "Caller"]
                }
            );
        }
    }

    #[test]
    fn js_constructor_callers_and_callees_name_the_class_at_each_depth() {
        let s = test_support::session(&[
            (
                "model.mjs",
                "export class Model {\n  constructor() {}\n}\n",
            ),
            (
                "app.mjs",
                "import { Model as Alias } from './model.mjs';\nclass Caller {\n  constructor() { new Alias(); }\n}\nfunction start() { return new Caller(); }\n",
            ),
        ]);
        let registry = ToolRegistry::nav_v1();
        for (tool, seed) in [
            ("nav_callers", ("constructor", "model.mjs")),
            ("nav_callees", ("start", "app.mjs")),
        ] {
            let handler = &registry.get(tool).unwrap().handler;
            for depth in [1, 2] {
                let output = |format| {
                    handler(
                        &ToolContext::for_test(&s),
                        &json!({
                            "seed":{"kind":"symbol","name":seed.0,"file":seed.1},
                            "format":format,
                            "depth":depth,
                            "group_by":"none"
                        }),
                    )
                    .content_text
                };
                // The declared name, not the import alias.
                let near = if tool == "nav_callers" {
                    "Model"
                } else {
                    "Caller"
                };
                let far = if tool == "nav_callers" {
                    "Caller"
                } else {
                    "Model"
                };
                let markdown = output("agent_markdown");
                assert!(
                    markdown.contains(&format!("constructor of {near}")),
                    "{markdown}"
                );
                assert_eq!(
                    markdown.contains(&format!("constructor of {far}")),
                    depth == 2,
                    "{markdown}"
                );
                let view: serde_json::Value = serde_json::from_str(&output("agent_json")).unwrap();
                let classes: Vec<_> = view["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|item| item["constructor_class"].as_str())
                    .collect();
                assert_eq!(
                    classes,
                    if depth == 1 {
                        vec![near]
                    } else {
                        vec![near, far]
                    },
                    "{tool} depth {depth}"
                );
            }
        }
    }
}
