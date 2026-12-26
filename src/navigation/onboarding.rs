use crate::cpg::CpgNode;
use crate::languages::Language;
use crate::navigation::{module_graph, queries, NavigationSession};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;

pub const MAX_CONNECTED_MODULES: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectOverview {
    pub schema_version: String,
    pub project: String,
    pub inventory: InventoryOverview,
    pub modules: ModuleOverview,
    pub calls: CallOverview,
    pub warnings: Vec<String>,
    pub next_commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InventoryOverview {
    pub indexed_files: usize,
    pub skipped_files: usize,
    pub functions: usize,
    pub languages: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleOverview {
    pub nodes: usize,
    pub edges: usize,
    pub isolated_files: usize,
    pub connected: Vec<ConnectedModule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectedModule {
    pub file: String,
    pub dependencies: usize,
    pub dependents: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallOverview {
    pub total_sites: usize,
    pub exact_edges: usize,
    pub name_only_edges: usize,
    pub demoted_edges: usize,
    pub dropped_multi_owner: usize,
    pub dropped_external_receiver: usize,
    pub dropped_import_external: usize,
    pub unresolved_unknown_name: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub js_new: Option<JsNewOverview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JsNewOverview {
    pub sites: usize,
    pub linked: usize,
}

pub fn build_report(session: &NavigationSession) -> Result<ProjectOverview> {
    // repo_map initializes the same resolved-call-edge index and warm sidecar used
    // by module-deps/caller queries. The report consumes its public projection;
    // it does not add a second resolver or graph interpretation.
    let repo_map = module_graph::repo_map(session);
    let graph = repo_map
        .graph
        .as_ref()
        .context("repo-map did not return its required graph payload")?;

    let modules = summarize_modules(graph)?;
    let stats = queries::call_stats(session.index.call_graph());
    let js_new = match stats.get("js_new") {
        Some(counts) => Some(JsNewOverview {
            sites: required_usize(counts, "sites")?,
            linked: required_usize(counts, "linked")?,
        }),
        None => None,
    };
    // `total_sites` has no constructor sites, so their links are not counted here either.
    let constructor_links = js_new.as_ref().map_or(0, |new| new.linked);
    let calls = CallOverview {
        total_sites: required_usize(&stats, "total_call_sites")?,
        exact_edges: sum_counter_map(&stats, "kind_exact")?.saturating_sub(constructor_links),
        name_only_edges: sum_counter_map(&stats, "kind_nameonly")?,
        demoted_edges: required_usize(&stats, "demoted_edges")?,
        dropped_multi_owner: required_usize(&stats, "dropped_multi_owner")?,
        dropped_external_receiver: required_usize(&stats, "dropped_external_receiver")?,
        dropped_import_external: required_usize(&stats, "dropped_import_external")?,
        unresolved_unknown_name: required_usize(&stats, "unresolved_unknown_name")?,
        js_new,
    };

    let mut languages = BTreeMap::new();
    for parsed in session.repo.files.values() {
        *languages
            .entry(language_label(parsed.language).to_string())
            .or_default() += 1;
    }
    let functions = session
        .index
        .cpg()
        .graph
        .node_weights()
        .filter(|node| {
            matches!(node, CpgNode::Function { name, .. }
                if !crate::anon_owner::is_anonymous_owner_name(name))
        })
        .count();

    let mut warnings: Vec<String> = repo_map
        .warnings
        .iter()
        .map(|warning| warning.message.clone())
        .collect();
    if !session.repo.skipped.is_empty() {
        warnings.push(format!(
            "{} source file(s) were skipped during repository loading",
            session.repo.skipped.len()
        ));
    }
    warnings.sort();
    warnings.dedup();

    let canonical_root = session.repo.root.canonicalize().with_context(|| {
        format!(
            "failed to canonicalize repository root {}",
            session.repo.root.display()
        )
    })?;
    let project = canonical_root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| canonical_root.display().to_string());

    Ok(ProjectOverview {
        schema_version: "1.0".to_string(),
        project,
        inventory: InventoryOverview {
            indexed_files: session.repo.files.len(),
            skipped_files: session.repo.skipped.len(),
            functions,
            languages,
        },
        modules,
        calls,
        warnings,
        next_commands: vec![
            "prism nav repo-map --repo <repo> --format json".to_string(),
            "prism nav module-deps --repo <repo> --file <file> --format json".to_string(),
            "prism nav call-stats --repo <repo>".to_string(),
        ],
    })
}

fn summarize_modules(graph: &crate::navigation::types::GraphPayload) -> Result<ModuleOverview> {
    let mut outgoing = vec![0usize; graph.nodes.len()];
    let mut incoming = vec![0usize; graph.nodes.len()];
    for edge in &graph.edges {
        let Some(from) = outgoing.get_mut(edge.from) else {
            return Err(anyhow!(
                "repo-map edge source {} exceeds {} nodes",
                edge.from,
                graph.nodes.len()
            ));
        };
        *from += 1;
        let Some(to) = incoming.get_mut(edge.to) else {
            return Err(anyhow!(
                "repo-map edge target {} exceeds {} nodes",
                edge.to,
                graph.nodes.len()
            ));
        };
        *to += 1;
    }

    let isolated_files = outgoing
        .iter()
        .zip(&incoming)
        .filter(|(out, incoming)| **out == 0 && **incoming == 0)
        .count();
    let mut connected: Vec<ConnectedModule> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| outgoing[*index] + incoming[*index] > 0)
        .map(|(index, node)| ConnectedModule {
            file: node.location.file.clone(),
            dependencies: outgoing[index],
            dependents: incoming[index],
        })
        .collect();
    connected.sort_by(|left, right| {
        let left_degree = left.dependencies + left.dependents;
        let right_degree = right.dependencies + right.dependents;
        right_degree
            .cmp(&left_degree)
            .then_with(|| left.file.cmp(&right.file))
    });
    connected.truncate(MAX_CONNECTED_MODULES);

    Ok(ModuleOverview {
        nodes: graph.nodes.len(),
        edges: graph.edges.len(),
        isolated_files,
        connected,
    })
}

fn required_usize(stats: &Value, key: &str) -> Result<usize> {
    stats
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| anyhow!("call-stats field {key:?} is missing or not a usize"))
}

fn sum_counter_map(stats: &Value, key: &str) -> Result<usize> {
    let counters = stats
        .get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("call-stats field {key:?} is missing or not an object"))?;
    counters.values().try_fold(0usize, |total, value| {
        let count = value
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
            .ok_or_else(|| anyhow!("call-stats field {key:?} contains a non-usize counter"))?;
        total
            .checked_add(count)
            .ok_or_else(|| anyhow!("call-stats field {key:?} overflows usize"))
    })
}

fn language_label(language: Language) -> &'static str {
    match language {
        Language::Python => "python",
        Language::JavaScript => "javascript",
        Language::TypeScript => "typescript",
        Language::Go => "go",
        Language::Java => "java",
        Language::C => "c",
        Language::Cpp => "cpp",
        Language::Rust => "rust",
        Language::Lua => "lua",
        Language::Terraform => "terraform",
        Language::Tsx => "tsx",
        Language::Bash => "bash",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn telemetry_extractors_reject_missing_wrong_and_overflowing_values() {
        let stats = json!({"present": 2, "map": {"a": 1, "b": 2}});
        assert_eq!(required_usize(&stats, "present").unwrap(), 2);
        assert_eq!(sum_counter_map(&stats, "map").unwrap(), 3);
        assert!(required_usize(&stats, "missing").is_err());
        assert!(required_usize(&json!({"bad": "2"}), "bad").is_err());
        assert!(sum_counter_map(&json!({"bad": {"a": "1"}}), "bad").is_err());
        assert!(sum_counter_map(&json!({"bad": []}), "bad").is_err());
        assert!(sum_counter_map(&json!({"bad": {"a": u64::MAX, "b": 1}}), "bad").is_err());
    }

    #[test]
    fn malformed_graph_edge_is_rejected() {
        let graph = crate::navigation::types::GraphPayload {
            nodes: vec![],
            edges: vec![crate::navigation::types::GraphEdge {
                from: 0,
                to: 0,
                kind: "ModuleDep".to_string(),
            }],
        };
        assert!(summarize_modules(&graph).is_err());

        let graph = crate::navigation::types::GraphPayload {
            nodes: vec![crate::navigation::types::GraphNode {
                symbol: None,
                location: crate::navigation::types::Location {
                    file: "only.rs".to_string(),
                    start_line: 1,
                    end_line: 1,
                    start_byte: 0,
                    end_byte: 0,
                },
            }],
            edges: vec![crate::navigation::types::GraphEdge {
                from: 0,
                to: 1,
                kind: "ModuleDep".to_string(),
            }],
        };
        assert!(summarize_modules(&graph).is_err());
    }
}

pub fn render(report: &ProjectOverview, format: &str) -> Result<String> {
    match format {
        "json" => Ok(format!("{}\n", serde_json::to_string_pretty(report)?)),
        "markdown" => Ok(render_markdown(report, report.modules.connected.len())),
        other => bail!("unsupported onboarding format {other:?}"),
    }
}

/// Render the overview with at most the requested number of connected modules.
pub fn render_markdown(report: &ProjectOverview, connected_limit: usize) -> String {
    render_overview(report, connected_limit, true)
}

#[doc(hidden)]
pub fn render_overview(
    report: &ProjectOverview,
    connected_limit: usize,
    cli_commands: bool,
) -> String {
    let mut output = String::new();
    writeln!(output, "# Prism project overview").unwrap();
    writeln!(output).unwrap();
    writeln!(output, "- Schema: `{}`", report.schema_version).unwrap();
    writeln!(output, "- Project: {}", inline_code(&report.project)).unwrap();
    writeln!(output).unwrap();

    writeln!(output, "## Inventory").unwrap();
    writeln!(output).unwrap();
    writeln!(
        output,
        "- Indexed files: {}",
        report.inventory.indexed_files
    )
    .unwrap();
    writeln!(
        output,
        "- Skipped files: {}",
        report.inventory.skipped_files
    )
    .unwrap();
    writeln!(output, "- Functions: {}", report.inventory.functions).unwrap();
    if report.inventory.languages.is_empty() {
        writeln!(output, "- Languages: none").unwrap();
    } else {
        writeln!(output, "- Languages:").unwrap();
        for (language, count) in &report.inventory.languages {
            writeln!(output, "  - {language}: {count}").unwrap();
        }
    }
    writeln!(output).unwrap();

    writeln!(output, "## Module architecture").unwrap();
    writeln!(output).unwrap();
    writeln!(output, "- Nodes: {}", report.modules.nodes).unwrap();
    writeln!(output, "- Edges: {}", report.modules.edges).unwrap();
    writeln!(
        output,
        "- Isolated files: {}",
        report.modules.isolated_files
    )
    .unwrap();
    let connected = report.modules.nodes - report.modules.isolated_files;
    if !cli_commands && connected > report.modules.connected.len() {
        writeln!(output, "- Connected modules: {connected}").unwrap();
    }
    if report.modules.connected.is_empty() {
        writeln!(output, "- Connected modules: none").unwrap();
    } else if connected_limit > 0 {
        writeln!(output, "- Highest-connectivity modules:").unwrap();
        for module in report.modules.connected.iter().take(connected_limit) {
            writeln!(
                output,
                "  - {}: {} dependencies, {} dependents",
                inline_code(&module.file),
                module.dependencies,
                module.dependents
            )
            .unwrap();
        }
    }
    writeln!(output).unwrap();

    writeln!(output, "## Call resolution").unwrap();
    writeln!(output).unwrap();
    writeln!(output, "- Total sites: {}", report.calls.total_sites).unwrap();
    writeln!(output, "- Exact edges: {}", report.calls.exact_edges).unwrap();
    if let Some(JsNewOverview { sites, linked }) = &report.calls.js_new {
        writeln!(
            output,
            "- JS/TS constructor sites: {sites} ({linked} linked)"
        )
        .unwrap();
    }
    writeln!(output, "- NameOnly edges: {}", report.calls.name_only_edges).unwrap();
    writeln!(output, "- Demoted edges: {}", report.calls.demoted_edges).unwrap();
    writeln!(
        output,
        "- Dropped multi-owner: {}",
        report.calls.dropped_multi_owner
    )
    .unwrap();
    writeln!(
        output,
        "- Dropped external receiver: {}",
        report.calls.dropped_external_receiver
    )
    .unwrap();
    writeln!(
        output,
        "- Dropped external import: {}",
        report.calls.dropped_import_external
    )
    .unwrap();
    writeln!(
        output,
        "- Unresolved unknown name: {}",
        report.calls.unresolved_unknown_name
    )
    .unwrap();
    writeln!(output).unwrap();

    writeln!(output, "## Warnings").unwrap();
    writeln!(output).unwrap();
    if report.warnings.is_empty() {
        writeln!(output, "- None").unwrap();
    } else {
        for warning in &report.warnings {
            writeln!(output, "- {}", inline_code(warning)).unwrap();
        }
    }
    writeln!(output).unwrap();

    if cli_commands {
        writeln!(output, "## Next commands").unwrap();
        writeln!(output).unwrap();
        for command in &report.next_commands {
            writeln!(output, "- {}", inline_code(command)).unwrap();
        }
    }
    output
}

#[doc(hidden)]
pub fn inline_code(value: &str) -> String {
    let mut escaped = value
        .replace('\\', "\\\\")
        .replace('\r', "\\r")
        .replace('\n', "\\n");
    if escaped.is_empty() {
        return "`\"\"`".to_string();
    }
    if escaped.chars().all(|character| character == ' ') {
        escaped = escaped.chars().map(|_| "\\x20").collect();
    }
    let mut current_run = 0usize;
    let mut longest_run = 0usize;
    for character in escaped.chars() {
        if character == '`' {
            current_run += 1;
            longest_run = longest_run.max(current_run);
        } else {
            current_run = 0;
        }
    }
    let fence = "`".repeat(longest_run + 1);
    if escaped.starts_with(['`', ' ']) || escaped.ends_with(['`', ' ']) {
        format!("{fence} {escaped} {fence}")
    } else {
        format!("{fence}{escaped}{fence}")
    }
}

#[cfg(test)]
mod render_tests {
    use super::{
        inline_code, render, CallOverview, InventoryOverview, ModuleOverview, ProjectOverview,
    };
    use std::collections::BTreeMap;

    #[test]
    fn markdown_escapes_untrusted_project_and_warning_lines() {
        let report = ProjectOverview {
            schema_version: "1.0".to_string(),
            project: "bad\n`name`".to_string(),
            inventory: InventoryOverview {
                indexed_files: 0,
                skipped_files: 0,
                functions: 0,
                languages: BTreeMap::new(),
            },
            modules: ModuleOverview {
                nodes: 0,
                edges: 0,
                isolated_files: 0,
                connected: vec![],
            },
            calls: CallOverview {
                total_sites: 0,
                exact_edges: 0,
                name_only_edges: 0,
                demoted_edges: 0,
                dropped_multi_owner: 0,
                dropped_external_receiver: 0,
                dropped_import_external: 0,
                unresolved_unknown_name: 0,
                js_new: None,
            },
            warnings: vec!["line\nbreak".to_string()],
            next_commands: vec![],
        };
        let rendered = render(&report, "markdown").unwrap();
        assert!(
            rendered.contains("`` bad\\n`name` ``"),
            "embedded backticks require a longer CommonMark code-span fence: {rendered}"
        );
        assert!(rendered.contains("`line\\nbreak`"));
        assert!(!rendered.contains("bad\n`name`"));
        assert!(render(&report, "text").is_err());
        assert_eq!(inline_code(" edge "), "`  edge  `");
        assert_eq!(inline_code("a``b"), "```a``b```");
        assert_eq!(inline_code("  "), "`\\x20\\x20`");
        assert_eq!(inline_code(""), "`\"\"`");
    }
}
