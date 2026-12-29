//! The second pair of a returned field (#1259).
//!
//! In Go the endpoint of `return b.f` is the Use of `b.f`, and a whole definition of `b` reaches
//! only the Use of `b`. So a certified call, which drops the same-line hop from the argument to
//! the result, loses the flow. Beside that pair, the operand gets a `ReturnValue` node with one
//! `ReturnInput` from the read of `b` on its line, and a `ReturnFlow` to the same target. Nothing
//! else changes, and it is done only where the syntax shows that `b` was not replaced or written
//! through ([`ParsedFile::go_returned_field_base`]) and the call passes no field-to-whole value.

use super::*;
use crate::access_path::ARRAY_FIELD;
use crate::ast::{ReturnInfo, ReturnValueInfo};
use crate::languages::Language;
use petgraph::Direction;

#[cfg(test)]
#[path = "step5c_field_return_tests.rs"]
pub(in crate::cpg) mod tests;

/// The read of the base per returned operand `(file, start, end)`: one syntactic check for an
/// operand, however many sites call its function.
pub(in crate::cpg) type BaseReads = BTreeMap<(String, usize, usize), Option<NodeIndex>>;

/// The state of the return-flow assembly the second pair adds to.
pub(in crate::cpg) struct Assembly<'a> {
    pub(in crate::cpg) graph: &'a mut DiGraph<CpgNode, CpgEdge>,
    pub(in crate::cpg) var_index: &'a VarIndex,
    pub(in crate::cpg) func_index: &'a BTreeMap<(String, String, usize), NodeIndex>,
    pub(in crate::cpg) location_index: &'a mut BTreeMap<(String, usize), Vec<NodeIndex>>,
    pub(in crate::cpg) return_value_index:
        &'a mut BTreeMap<(String, String, usize, usize, usize, usize), NodeIndex>,
    pub(in crate::cpg) singleton_inputs: &'a mut BTreeSet<usize>,
    pub(in crate::cpg) stats: &'a mut ReturnFlowStats,
    pub(in crate::cpg) base_reads: &'a mut BaseReads,
}

/// One returned operand at one call site.
pub(in crate::cpg) struct Operand<'a> {
    pub(in crate::cpg) callee: &'a FunctionId,
    pub(in crate::cpg) parsed: &'a ParsedFile,
    pub(in crate::cpg) ret: &'a ReturnInfo,
    pub(in crate::cpg) value: &'a ReturnValueInfo,
    /// The certificate reads of the call's arguments.
    pub(in crate::cpg) rhs_uses: &'a [NodeIndex],
    /// The site is an interface pool.
    pub(in crate::cpg) tracked: bool,
    pub(in crate::cpg) traced: bool,
}

/// Adds `(return_value, target)` to `modeled` beside the pair from `endpoint`, when the operand
/// may take the whole base at this site.
pub(in crate::cpg) fn add_whole_base(
    assembly: Assembly<'_>,
    operand: Operand<'_>,
    endpoint: NodeIndex,
    target: NodeIndex,
    modeled: &mut Vec<(NodeIndex, NodeIndex)>,
) {
    #[cfg(test)]
    if tests::disabled() {
        return;
    }
    let Assembly {
        graph,
        var_index,
        func_index,
        location_index,
        return_value_index,
        singleton_inputs,
        stats,
        base_reads,
    } = assembly;
    let Operand {
        callee,
        parsed,
        ret,
        value,
        rhs_uses,
        tracked,
        traced,
    } = operand;
    // A `ReturnValue` endpoint already stands for the whole operand.
    if tracked
        || parsed.language != Language::Go
        || value.kind != "selector_expression"
        || matches!(graph[endpoint], CpgNode::ReturnValue { .. })
    {
        return;
    }
    let read = *base_reads
        .entry((callee.file.clone(), value.start_byte, value.end_byte))
        .or_insert_with(|| base_read(graph, var_index, callee, parsed, ret, value));
    let Some(read) = read else {
        return;
    };
    if rhs_uses.iter().any(|&idx| takes_a_field(graph, idx)) {
        stats.return_flow_field_base_site_refused += 1;
        return;
    }
    let identity = (
        callee.file.clone(),
        callee.name.clone(),
        callee.start_line,
        ret.start_byte,
        ret.end_byte,
        value.slot,
    );
    let node = *return_value_index.entry(identity).or_insert_with(|| {
        let node = graph.add_node(CpgNode::ReturnValue {
            file: callee.file.clone(),
            function: callee.name.clone(),
            function_start_line: callee.start_line,
            line: value.line,
            return_start_byte: ret.start_byte,
            return_end_byte: ret.end_byte,
            child_slot: value.slot,
            start_byte: value.start_byte,
            end_byte: value.end_byte,
        });
        location_index
            .entry((callee.file.clone(), value.line))
            .or_default()
            .push(node);
        let owner = (callee.file.clone(), callee.name.clone(), callee.start_line);
        if let Some(&function) = func_index.get(&owner) {
            graph.add_edge(function, node, CpgEdge::Contains);
        }
        graph.add_edge(read, node, CpgEdge::ReturnInput);
        stats.return_input_edges += 1;
        stats.return_flow_field_base_inputs += 1;
        if traced {
            crate::cpg::s1_trace::return_input(graph, read, node);
        }
        node
    });
    singleton_inputs.insert(node.index());
    modeled.push((node, target));
}

/// The Use of the base name on the operand's line, inside the return statement.
fn base_read(
    graph: &DiGraph<CpgNode, CpgEdge>,
    var_index: &VarIndex,
    callee: &FunctionId,
    parsed: &ParsedFile,
    ret: &ReturnInfo,
    value: &ReturnValueInfo,
) -> Option<NodeIndex> {
    let mut owner = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(value.start_byte, value.end_byte)?;
    while !matches!(
        owner.kind(),
        "function_declaration" | "method_declaration" | "func_literal"
    ) {
        owner = owner.parent()?;
    }
    let base = parsed.go_returned_field_base(owner, (value.start_byte, value.end_byte))?;
    var_index
        .get_ref(
            graph,
            VarKeyRef {
                file: &callee.file,
                function: &callee.name,
                function_start_line: callee.start_line,
                line: value.line,
                path: &AccessPath::simple(base),
                access: VarAccess::Use,
            },
        )
        .filter(|&idx| {
            matches!(
                &graph[idx],
                CpgNode::Variable { start_byte, end_byte, .. }
                    if ret.start_byte <= *start_byte && *end_byte <= ret.end_byte
            )
        })
}

/// Whether a definition of a longer path of the read's own name flows into it: `e.f = v` into
/// a whole `e`. A store into the container `e` is none: it makes no field of `e` differ.
pub(in crate::cpg) fn takes_a_field(graph: &DiGraph<CpgNode, CpgEdge>, read: NodeIndex) -> bool {
    let CpgNode::Variable { path: used, .. } = &graph[read] else {
        return false;
    };
    graph
        .edges_directed(read, Direction::Incoming)
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .filter(|edge| !is_element_store(graph, edge.source(), read))
        .any(|edge| {
            matches!(
                &graph[edge.source()],
                CpgNode::Variable { path, access: VarAccess::Def, .. }
                    if path.base == used.base && path.fields.len() > used.fields.len()
            )
        })
}

/// Whether `def` is a store into an element of exactly the container that `read` reads, in the
/// same owner: `m[k] = v` and a whole `m` (`reaching/go_element_store.rs`).
pub(in crate::cpg) fn is_element_store(
    graph: &DiGraph<CpgNode, CpgEdge>,
    def: NodeIndex,
    read: NodeIndex,
) -> bool {
    let (
        CpgNode::Variable {
            path: stored,
            access: VarAccess::Def,
            file,
            function,
            function_start_line,
            ..
        },
        CpgNode::Variable {
            path: used,
            file: used_file,
            function: used_function,
            function_start_line: used_line,
            ..
        },
    ) = (&graph[def], &graph[read])
    else {
        return false;
    };
    (file, function, function_start_line) == (used_file, used_function, used_line)
        && stored.base == used.base
        && stored
            .fields
            .split_last()
            .is_some_and(|(last, rest)| last == ARRAY_FIELD && rest == used.fields)
}
