//! Delta Slice — minimal changes causing behavioral difference between versions.
//!
//! Compares the data flow graphs of old and new versions of changed files.
//! Identifies statements that participate in changed data flow paths —
//! new edges, removed edges, and modified assignments.

use anyhow::Result;
use prism::ast::ParsedFile;
use prism::cpg::{CodePropertyGraph, CpgContext};
use prism::diff::{DiffBlock, DiffInput, ModifyType};
use prism::languages::Language;
use prism::slice::{SliceResult, SlicingAlgorithm};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub fn slice(ctx: &CpgContext, diff: &DiffInput, old_repo: &Path) -> Result<SliceResult> {
    let mut result = SliceResult::new(SlicingAlgorithm::DeltaSlice);

    // Parse old versions of changed files
    let mut old_files: BTreeMap<String, ParsedFile> = BTreeMap::new();
    for diff_info in &diff.files {
        let old_path = old_repo.join(&diff_info.file_path);
        if let Ok(source) = fs::read_to_string(&old_path) {
            if let Some(lang) = Language::detect(&diff_info.file_path, &source) {
                if let Ok(parsed) = ParsedFile::parse(&diff_info.file_path, &source, lang) {
                    old_files.insert(diff_info.file_path.clone(), parsed);
                }
            }
        }
    }

    // Build CPG for the old version with the same type enrichment as the new version
    let mut old_cpg = CodePropertyGraph::build_enriched(&old_files, ctx.type_db());
    // P15a-fix2: this is a CPG-only build (no CpgContext consumes it) — drop
    // the stashed plain Go provider so the old-version graph never pins Go
    // type data; only its DFG edges are read below.
    drop(old_cpg.call_graph.shared_plain_go_provider.take());

    // Find edges that differ between versions
    let old_edges: BTreeSet<(String, usize, String, usize)> = old_cpg
        .dfg
        .edges()
        .iter()
        .map(|e| {
            (
                e.from.file.clone(),
                e.from.line,
                e.to.file.clone(),
                e.to.line,
            )
        })
        .collect();

    let new_edges: BTreeSet<(String, usize, String, usize)> = ctx
        .cpg
        .dfg
        .edges()
        .iter()
        .map(|e| {
            (
                e.from.file.clone(),
                e.from.line,
                e.to.file.clone(),
                e.to.line,
            )
        })
        .collect();

    // New edges (added data flow)
    let added: BTreeSet<_> = new_edges.difference(&old_edges).collect();
    // Removed edges
    let removed: BTreeSet<_> = old_edges.difference(&new_edges).collect();

    // Collect all lines participating in changed data flow
    let mut changed_lines: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut diff_lines_set: BTreeSet<(String, usize)> = BTreeSet::new();

    for diff_info in &diff.files {
        for &line in &diff_info.diff_lines {
            diff_lines_set.insert((diff_info.file_path.clone(), line));
        }
    }

    for edge in &added {
        changed_lines
            .entry(edge.0.clone())
            .or_default()
            .insert(edge.1);
        changed_lines
            .entry(edge.2.clone())
            .or_default()
            .insert(edge.3);
    }
    for edge in &removed {
        changed_lines
            .entry(edge.0.clone())
            .or_default()
            .insert(edge.1);
        changed_lines
            .entry(edge.2.clone())
            .or_default()
            .insert(edge.3);
    }

    // Build output blocks
    let mut block_id = 0;
    for (file, lines) in &changed_lines {
        let mut block = DiffBlock::new(block_id, file.clone(), ModifyType::Modified);
        for &line in lines {
            let is_diff = diff_lines_set.contains(&(file.clone(), line));
            block.add_line(file, line, is_diff);
        }
        result.blocks.push(block);
        block_id += 1;
    }

    Ok(result)
}
