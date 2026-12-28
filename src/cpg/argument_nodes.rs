use super::{CodePropertyGraph, CpgEdge, CpgNode, ExactVarIndex, VarAccess, VarIndex};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::FunctionId;
use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::BTreeSet;

impl CodePropertyGraph {
    pub(super) fn argument_nodes(
        caller_id: &FunctionId,
        caller_parsed: &ParsedFile,
        arg_text: &str,
        arg_span: &std::ops::Range<usize>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Vec<NodeIndex> {
        // Field-sensitive arg binding (from PR #113): prefer the full access path
        // (e.g. `o.data`) so interproc taint flows from the specific field, falling
        // back to the base (`o`) — the pre-change behavior — when no field-path var
        // node exists (recall-preserving).
        let full_arg_path = caller_parsed
            .bounded_argument_member_path_at(arg_span.start, arg_span.end)
            .unwrap_or_else(|| AccessPath::from_expr(arg_text));
        let mut arg_paths = vec![full_arg_path.clone()];
        let base_arg_path = AccessPath::simple(&full_arg_path.base);
        if base_arg_path != full_arg_path {
            arg_paths.push(base_arg_path);
        }
        // Supplement, not replace: emit an edge from EACH resolved arg node (the
        // field path AND the base) so both field-rooted and whole-object taint cross
        // the boundary. prism's DFG does not propagate base taint into field nodes, so
        // binding only the field would drop object-level taint the base edge carries.
        arg_paths
            .into_iter()
            .filter_map(|arg_path| {
                Self::argument_var_node_in_span_with_exact(
                    caller_id,
                    caller_parsed,
                    &arg_path,
                    arg_span,
                    var_index,
                    exact_var_index,
                    graph,
                )
            })
            .collect()
    }

    /// Select the caller variable occurrence for one call argument. JavaScript,
    /// TypeScript, and TSX use byte-distinct occurrences. C++ template headers
    /// supplement the first-wins line key with byte-distinct Uses.
    #[cfg(test)]
    pub(in crate::cpg) fn argument_var_node_in_span(
        caller_id: &FunctionId,
        caller_parsed: &ParsedFile,
        arg_path: &AccessPath,
        arg_span: &std::ops::Range<usize>,
        var_index: &VarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Option<NodeIndex> {
        let exact_var_index = Self::exact_var_index_from_graph(graph);
        Self::argument_var_node_in_span_with_exact(
            caller_id,
            caller_parsed,
            arg_path,
            arg_span,
            var_index,
            &exact_var_index,
            graph,
        )
    }

    pub(in crate::cpg) fn argument_var_node_in_span_with_exact(
        caller_id: &FunctionId,
        caller_parsed: &ParsedFile,
        arg_path: &AccessPath,
        arg_span: &std::ops::Range<usize>,
        var_index: &VarIndex,
        exact_var_index: &ExactVarIndex,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Option<NodeIndex> {
        if arg_span.start >= arg_span.end {
            return None;
        }
        let first_line = caller_parsed.line_for_byte(arg_span.start);
        let last_line = caller_parsed.line_for_byte(arg_span.end - 1);
        let contains_arg_occurrence = |idx: NodeIndex| {
            matches!(
                &graph[idx],
                CpgNode::Variable {
                    start_byte,
                    end_byte,
                    ..
                } if arg_span.start <= *start_byte && *end_byte <= arg_span.end
            )
        };
        if matches!(
            caller_parsed.language,
            crate::languages::Language::JavaScript
                | crate::languages::Language::TypeScript
                | crate::languages::Language::Tsx
        ) {
            let candidates_for_access = |access| {
                let mut candidates = BTreeSet::new();
                for line in first_line..=last_line {
                    let key = (
                        caller_id.file.clone(),
                        caller_id.name.clone(),
                        caller_id.start_line,
                        line,
                        arg_path.clone(),
                        access,
                    );
                    for idx in Self::validated_exact_nodes(exact_var_index, &key, graph) {
                        if contains_arg_occurrence(idx) {
                            candidates.insert(idx);
                        }
                    }
                }
                candidates
            };
            let uses = candidates_for_access(VarAccess::Use);
            if !uses.is_empty() {
                return (uses.len() == 1).then(|| *uses.first().unwrap());
            }
            let defs = candidates_for_access(VarAccess::Def);
            return (defs.len() == 1).then(|| *defs.first().unwrap());
        }

        let cpp_header =
            caller_parsed.cpp_template_header_at(&caller_id.name, caller_id.start_line, arg_span);
        let mut candidates = Vec::new();
        let mut header_reads = BTreeSet::new();
        for line in first_line..=last_line {
            let key = |access| {
                (
                    caller_id.file.clone(),
                    caller_id.name.clone(),
                    caller_id.start_line,
                    line,
                    arg_path.clone(),
                    access,
                )
            };
            let use_key = key(VarAccess::Use);
            let mut first_use = var_index.get(graph, &use_key);
            if let Some(header) = cpp_header {
                // The old wrapper inserted reads in byte order, before synthetic line anchors.
                // Find its first Use on this row before testing argument containment.
                let exact = Self::validated_exact_nodes(exact_var_index, &use_key, graph);
                let reads = first_use.into_iter().chain(exact.iter().copied());
                header_reads.extend(reads.clone().filter(|&idx| contains_arg_occurrence(idx)));
                let Some(wrapper) = &header.legacy_wrapper else {
                    continue;
                };
                first_use = reads
                    .filter_map(|idx| match graph[idx] {
                        CpgNode::Variable {
                            start_byte,
                            end_byte,
                            ..
                        } if wrapper.start <= start_byte && end_byte <= wrapper.end => {
                            Some((start_byte, end_byte, idx))
                        }
                        _ => None,
                    })
                    .min()
                    .map(|(_, _, idx)| idx);
            }
            let candidate = first_use
                .filter(|&idx| contains_arg_occurrence(idx))
                .or_else(|| {
                    var_index
                        .get(graph, &key(VarAccess::Def))
                        .filter(|&idx| contains_arg_occurrence(idx))
                });
            if let Some(idx) = candidate {
                candidates.push(idx);
            }
        }
        match candidates.as_slice() {
            [only] => Some(*only),
            [] if header_reads.len() == 1 => header_reads.pop_first(),
            _ => None,
        }
    }
}
