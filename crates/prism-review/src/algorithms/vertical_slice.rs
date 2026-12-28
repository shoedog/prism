//! Vertical Slice — end-to-end feature path tracing.
//!
//! Traces the complete path from user input to persistent output for the
//! feature being modified. Shows every architectural layer a request touches:
//! handler → service → model → database.

use crate::output::mermaid::safe_node_id;
use anyhow::Result;
use petgraph::{graph::NodeIndex, visit::EdgeRef};
use prism::ast::ParsedFile;
use prism::cpg::query::ConfidenceFilter;
use prism::cpg::{CpgContext, CpgEdge};
use prism::diff::{DiffBlock, DiffInput, ModifyType};
use prism::resolution::ResolutionConfidence;
use prism::slice::{
    EdgeStyle, GraphEdge, GraphNode, GraphShape, NodeCluster, NodeKind, SliceGraph, SliceResult,
    SlicingAlgorithm,
};
use std::collections::{BTreeMap, BTreeSet};

/// Heuristic layer patterns for directory-based layer detection.
const LAYER_PATTERNS: &[(&str, &str)] = &[
    ("handler", "Handler"),
    ("controller", "Controller"),
    ("route", "Route"),
    ("api", "API"),
    ("view", "View"),
    ("service", "Service"),
    ("usecase", "UseCase"),
    ("domain", "Domain"),
    ("model", "Model"),
    ("entity", "Entity"),
    ("repository", "Repository"),
    ("dao", "DAO"),
    ("db", "Database"),
    ("store", "Store"),
    ("migration", "Migration"),
    ("middleware", "Middleware"),
    ("util", "Utility"),
    ("helper", "Helper"),
    ("cmd", "Command"),
    ("pkg", "Package"),
];

/// Configuration for vertical slicing.
#[derive(Debug, Clone)]
pub struct VerticalConfig {
    /// Explicit layer ordering (highest to lowest). If empty, auto-detect.
    pub layers: Vec<String>,
}

impl Default for VerticalConfig {
    fn default() -> Self {
        Self { layers: Vec::new() }
    }
}

/// A layer in the vertical slice.
#[derive(Debug, Clone)]
pub struct LayerEntry {
    pub layer_name: String,
    pub file: String,
    pub function_name: String,
    pub start_line: usize,
    pub end_line: usize,
}

pub fn slice(
    ctx: &CpgContext,
    diff: &DiffInput,
    vertical_config: &VerticalConfig,
) -> Result<SliceResult> {
    let mut result = SliceResult::new(SlicingAlgorithm::VerticalSlice);

    // Detect layers for each file
    let file_layers: BTreeMap<String, String> = if vertical_config.layers.is_empty() {
        detect_layers(ctx.files)
    } else {
        assign_layers(ctx.files, &vertical_config.layers)
    };

    let mut diagram_functions = Vec::new();
    let mut seen_nodes = BTreeSet::new();

    // For each diff function, trace upward and downward through layers.
    let mut block_id = 0;
    for diff_info in &diff.files {
        for &line in &diff_info.diff_lines {
            if let Some((idx, func_id)) = ctx.cpg.function_at(&diff_info.file_path, line) {
                let mut functions = ctx
                    .cpg
                    .callers_of_node(idx, 10, ConfidenceFilter::ExactOnly);
                functions.reverse();
                functions.push((idx, 0));
                functions.extend(
                    ctx.cpg
                        .callees_of_node(idx, 10, ConfidenceFilter::ExactOnly),
                );

                let mut path = Vec::new();
                let mut seen = BTreeSet::new();
                for (node, _) in functions {
                    let Some(id) = ctx.cpg.to_function_id(node) else {
                        continue;
                    };
                    let entry = LayerEntry {
                        layer_name: file_layers
                            .get(&id.file)
                            .cloned()
                            .unwrap_or_else(|| "Unknown".to_string()),
                        file: id.file,
                        function_name: id.name,
                        start_line: id.start_line,
                        end_line: id.end_line,
                    };
                    if seen_nodes.insert(node) {
                        diagram_functions.push((node, entry.clone()));
                    }
                    // Keep the existing block deduplication separate from diagram identity.
                    if seen.insert(format!(
                        "{}:{}:{}",
                        entry.file, entry.function_name, entry.start_line
                    )) {
                        path.push(entry);
                    }
                }

                // Build block
                if !path.is_empty() {
                    let mut block =
                        DiffBlock::new(block_id, diff_info.file_path.clone(), ModifyType::Modified);

                    for entry in &path {
                        block.add_line(&entry.file, entry.start_line, false);
                        block.add_line(&entry.file, entry.end_line, false);
                        // For the diff function, include actual diff lines
                        if entry.file == diff_info.file_path
                            && entry.function_name == func_id.name
                            && entry.start_line == func_id.start_line
                        {
                            for &dl in &diff_info.diff_lines {
                                if dl >= entry.start_line && dl <= entry.end_line {
                                    block.add_line(&entry.file, dl, true);
                                }
                            }
                        }
                    }

                    result.blocks.push(block);
                    block_id += 1;
                }
            }
        }
    }

    if !diagram_functions.is_empty() {
        result
            .diagrams
            .push(layered_diagram(ctx, &diagram_functions));
    }

    Ok(result)
}

fn layered_diagram(ctx: &CpgContext, functions: &[(NodeIndex, LayerEntry)]) -> SliceGraph {
    let mut by_base_id: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (node, entry) in functions {
        by_base_id
            .entry(safe_node_id(&entry.file, entry.start_line))
            .or_default()
            .push((*node, entry));
    }
    let mut node_ids = BTreeMap::new();
    for (base, mut group) in by_base_id {
        if let [(node, _)] = group.as_slice() {
            node_ids.insert(*node, base);
        } else {
            group.sort_by_key(|(node, entry)| {
                (
                    &entry.file,
                    entry.start_line,
                    &entry.function_name,
                    entry.end_line,
                    *node,
                )
            });
            for (ordinal, (node, _)) in group.into_iter().enumerate() {
                // The suffix cannot collide with a base ID, which ends in an underscore and line number.
                node_ids.insert(node, format!("{base}_fn{}", ordinal + 1));
            }
        }
    }

    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut clusters: Vec<NodeCluster> = Vec::new();
    let mut layer_indices = BTreeMap::new();
    for (node, entry) in functions {
        let id = &node_ids[node];
        nodes.push(GraphNode {
            id: id.clone(),
            label: format!(
                "{}:{}\n{}",
                entry.file, entry.start_line, entry.function_name
            ),
            kind: NodeKind::Step,
            file: Some(entry.file.clone()),
            line: Some(entry.start_line),
        });
        let cluster = *layer_indices.entry(&entry.layer_name).or_insert_with(|| {
            clusters.push(NodeCluster {
                label: entry.layer_name.clone(),
                node_ids: Vec::new(),
            });
            clusters.len() - 1
        });
        clusters[cluster].node_ids.push(id.clone());

        let mut seen_targets = BTreeSet::new();
        for edge in ctx.cpg.graph.edges(*node) {
            if !matches!(edge.weight(), CpgEdge::Call(ResolutionConfidence::Exact)) {
                continue;
            }
            if let Some(target) = node_ids.get(&edge.target()) {
                if seen_targets.insert(edge.target()) {
                    edges.push(GraphEdge {
                        from: id.clone(),
                        to: target.clone(),
                        label: None,
                        style: EdgeStyle::Solid,
                    });
                }
            }
        }
    }

    SliceGraph {
        title: Some("Layered call graph".to_string()),
        shape: GraphShape::Layered,
        nodes,
        edges,
        clusters,
        mermaid: String::new(),
    }
}

fn detect_layers(files: &BTreeMap<String, ParsedFile>) -> BTreeMap<String, String> {
    let mut layers = BTreeMap::new();

    for file_path in files.keys() {
        let path_lower = file_path.to_lowercase();
        let mut matched = false;

        for (pattern, layer_name) in LAYER_PATTERNS {
            if path_lower.contains(pattern) {
                layers.insert(file_path.clone(), layer_name.to_string());
                matched = true;
                break;
            }
        }

        if !matched {
            layers.insert(file_path.clone(), "Application".to_string());
        }
    }

    layers
}

fn assign_layers(
    files: &BTreeMap<String, ParsedFile>,
    layer_order: &[String],
) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();

    for file_path in files.keys() {
        let path_lower = file_path.to_lowercase();
        let mut matched = false;

        for layer in layer_order {
            if path_lower.contains(&layer.to_lowercase()) {
                result.insert(file_path.clone(), layer.clone());
                matched = true;
                break;
            }
        }

        if !matched {
            result.insert(file_path.clone(), "Unknown".to_string());
        }
    }

    result
}
