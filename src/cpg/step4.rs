//! Ordered DataFlow materialization using the DFG's existing occurrence IDs.
use super::*;
use crate::data_flow::{AssemblyId, AssemblyView};
use crate::languages::Language;

// The refusal identity intentionally omits line and access kind, just like
// ExactFlowEdge::binding_key. Do not substitute an occurrence ID for this key.
fn binding(loc: &VarLocation) -> (&str, &str, usize, &AccessPath, usize, usize) {
    (
        &loc.file,
        &loc.function,
        loc.function_start_line,
        &loc.path,
        loc.start_byte,
        loc.end_byte,
    )
}

struct Endpoints<'a> {
    view: AssemblyView<'a>,
    nodes: Vec<Option<Option<NodeIndex>>>,
}
impl Endpoints<'_> {
    fn get(
        &mut self,
        id: AssemblyId,
        files: &BTreeMap<String, ParsedFile>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Option<NodeIndex> {
        *self.nodes[id.slot()].get_or_insert_with(|| {
            let loc = self.view.location(id);
            let access = match loc.kind {
                VarAccessKind::Def => VarAccess::Def,
                VarAccessKind::Use => VarAccess::Use,
            };
            CodePropertyGraph::dfg_endpoint_node(
                loc,
                access,
                files,
                var_index,
                exact_var_index,
                graph,
            )
        })
    }
}

impl CodePropertyGraph {
    /// Preserve the first ordinary read and the other reads within a literal store.
    pub(super) fn literal_store_reads(
        loc: &VarLocation,
        files: &BTreeMap<String, ParsedFile>,
        exact: &ExactVarIndex,
    ) -> Vec<NodeIndex> {
        let span = (loc.start_byte, loc.end_byte);
        if loc.kind != VarAccessKind::Use || span.0 >= span.1 {
            return Vec::new();
        }
        let Some(parsed) = files.get(&loc.file).filter(|p| p.language == Language::Go) else {
            return Vec::new();
        };
        if !parsed.go_literal_assignments().contains(span.0, span.1) {
            return Vec::new();
        }
        let key = Self::legacy_var_key(loc, VarAccess::Use);
        let Some(spans) = exact
            .get(&key)
            .filter(|s| s.len() > 1 && s.contains_key(&span))
        else {
            return Vec::new();
        };
        let root = parsed.tree.root_node();
        let store = |(start, end)| {
            std::iter::successors(
                root.descendant_for_byte_range(start, end),
                tree_sitter::Node::parent,
            )
            .take_while(|n| n.kind() != "func_literal")
            .find(|n| n.kind() == "assignment_statement")
        };
        let Some(assignment) = store(span) else {
            return Vec::new();
        };
        let on_left = |occurrence: (usize, usize)| {
            store(occurrence)
                .filter(|node| {
                    node.child_by_field_name("operator")
                        .is_some_and(|op| op.kind() == "=")
                })
                .and_then(|node| node.child_by_field_name("left"))
                .is_some_and(|left| occurrence.1 <= left.end_byte())
        };
        let ordinary = on_left(span)
            .then(|| spans.keys().copied().find(|&other| !on_left(other)))
            .flatten();
        spans
            .iter()
            .filter(|&(&other, _)| {
                other != span && (store(other) == Some(assignment) || ordinary == Some(other))
            })
            .flat_map(|(_, nodes)| nodes.iter().copied())
            .collect()
    }

    pub(super) fn assemble_step4(
        dfg: &mut DataFlowGraph,
        files: &BTreeMap<String, ParsedFile>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
    ) -> DfgLabelStats {
        #[cfg(test)]
        if step4_reference::enabled() {
            return Self::assemble_step4_reference(dfg, files, var_index, exact_var_index, graph);
        }
        let mut stats = DfgLabelStats::default();
        let mut go_cycles = super::super::go_loop_cycles::GoLoopCycles::default();
        let mut without_cfg = BTreeSet::new();
        {
            let view = dfg.assembly_view();
            let mut signature_labels = BTreeMap::new();
            // Probe the supplemental map with existing IDs rather than building
            // an owned ExactFlowEdge map over every legacy edge.
            let conflicts: BTreeSet<_> = view
                .edges()
                .filter_map(|(f, t)| {
                    let exact = view.exact_label(f, t)?;
                    let legacy = view
                        .label(f, t)
                        .unwrap_or(FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete));
                    if legacy == exact {
                        return None;
                    }
                    let from = view.location(f);
                    if exact == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)
                        && files.get(&from.file).is_some_and(|file| {
                            crate::data_flow::is_s1_signature_pair(file, from, view.location(t))
                        })
                    {
                        signature_labels.insert((f, t), exact);
                        return None;
                    }
                    Some(binding(from))
                })
                .collect();
            if !conflicts.is_empty() {
                eprintln!(
                    "prism: refused {} conflicting exact producer binding(s) during CPG assembly",
                    conflicts.len()
                );
            }
            let mut endpoints = Endpoints {
                nodes: vec![None; view.len()],
                view: dfg.assembly_view(),
            };
            let mut materialized = BTreeSet::new();
            let mut legacy_labels = BTreeMap::new();
            for (f, t) in view.edges() {
                if let (Some(from), Some(to)) = (
                    endpoints.get(f, files, var_index, exact_var_index, graph),
                    endpoints.get(t, files, var_index, exact_var_index, graph),
                ) {
                    let from_loc = view.location(f);
                    let confidence = signature_labels
                        .get(&(f, t))
                        .copied()
                        .or_else(|| view.label(f, t))
                        .unwrap_or_else(|| {
                            without_cfg.insert((
                                from_loc.file.clone(),
                                from_loc.function.clone(),
                                from_loc.function_start_line,
                            ));
                            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)
                        });
                    let peers = Self::literal_store_reads(view.location(t), files, exact_var_index);
                    for to in std::iter::once(to).chain(peers) {
                        if !materialized.insert((from, to, confidence)) {
                            continue;
                        }
                        legacy_labels
                            .entry((from, to))
                            .and_modify(|stored: &mut FlowConfidence| {
                                *stored = stored.worst(confidence)
                            })
                            .or_insert(confidence);
                        stats.record_label(confidence);
                        if confidence.is_exact()
                            && go_cycles.is_loop_carried(
                                files,
                                &from_loc.file,
                                from_loc.function_start_line,
                                from_loc.line,
                                view.location(t).line,
                            )
                        {
                            stats.dfg_label_loop_carried += 1;
                        }
                        graph.add_edge(from, to, CpgEdge::DataFlow(confidence));
                    }
                }
            }
            for (f, t, confidence) in view.exact_labels() {
                let from_loc = view.location(f);
                let to_loc = view.location(t);
                if conflicts.contains(&binding(from_loc))
                    || from_loc.kind != VarAccessKind::Def
                    || to_loc.kind != VarAccessKind::Use
                    || from_loc.file != to_loc.file
                    || from_loc.function != to_loc.function
                    || from_loc.function_start_line != to_loc.function_start_line
                    || from_loc.path != to_loc.path
                    || !from_loc.path.is_simple()
                    || !Self::exact_occurrence_language(files, &from_loc.file)
                    || from_loc.start_byte >= from_loc.end_byte
                    || to_loc.start_byte >= to_loc.end_byte
                {
                    continue;
                }
                let (Some(from), Some(to)) = (
                    endpoints.get(f, files, var_index, exact_var_index, graph),
                    endpoints.get(t, files, var_index, exact_var_index, graph),
                ) else {
                    continue;
                };
                if let Some(legacy) = legacy_labels.get(&(from, to)) {
                    debug_assert_eq!(legacy, &confidence);
                    continue;
                }
                if materialized.insert((from, to, confidence)) {
                    stats.record_label(confidence);
                    if confidence.is_exact()
                        && go_cycles.is_loop_carried(
                            files,
                            &from_loc.file,
                            from_loc.function_start_line,
                            from_loc.line,
                            to_loc.line,
                        )
                    {
                        stats.dfg_label_loop_carried += 1;
                    }
                    graph.add_edge(from, to, CpgEdge::DataFlow(confidence));
                }
            }
        }
        for (file, function, start_line) in without_cfg {
            dfg.rd_function_stats_mut()
                .entry(file)
                .or_default()
                .record_without_cfg(function, start_line);
        }
        stats.record_rd_stats(dfg);
        stats
    }
}
