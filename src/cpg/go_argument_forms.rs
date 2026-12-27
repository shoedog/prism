//! Go arguments that hand their value on without being the bare actual (#1223): a converted one,
//! `f(T(x))`, and a spread one, `f(a, xs...)`. Each binds the read that the plain spelling `f(x)`
//! binds, for the same targets and with the same label; a spread binds it to the variadic
//! parameter of each target that has one at its slot. `go_argument_values` proves the value.
//!
//! The edges wait until after Step 5c, which must not see them.

use super::{go_field_only, object_literal_args::SiteInputs, *};
use crate::cpg::later_reads::Candidates;
use crate::cpg::walk_proofs::syntax;
use crate::data_flow::VarLocation;
use tree_sitter::Node;

#[cfg(test)]
#[path = "go_argument_forms_tests.rs"]
mod tests;

/// Deferred edges by node pair, with the best label.
pub(super) type Late = BTreeMap<(usize, usize), FlowConfidence>;

/// Two edges with the same ends keep the best label.
pub(super) fn keep_best(late: &mut Late, pair: (usize, usize), label: FlowConfidence) {
    let kept = late.entry(pair).or_insert(label);
    *kept = label.min(*kept);
}

/// The slot and the name of the variadic parameter of a Go function. The receiver is not in the
/// list; each name of a group counts, `_` too, and an unnamed parameter counts one. The variadic
/// parameter is the last one and has exactly one name.
fn variadic_parameter(function: Node<'_>) -> Option<(usize, Node<'_>)> {
    let list = function
        .child_by_field_name("parameters")
        .filter(|list| !list.has_error())?;
    let mut declarations = syntax::children(list);
    let variadic = declarations
        .pop()
        .filter(|last| last.kind() == "variadic_parameter_declaration")?;
    let names = |declaration: Node<'_>| {
        let mut cursor = declaration.walk();
        declaration
            .children_by_field_name("name", &mut cursor)
            .count()
    };
    let slot = declarations
        .into_iter()
        .map(|declaration| names(declaration).max(1))
        .sum();
    let name = variadic.child_by_field_name("name")?;
    (names(variadic) == 1).then_some((slot, name))
}

/// Whether `receiver` is the variadic parameter of `owner` at `slot`. A method has no slot
/// proof, as for a plain argument.
pub(in crate::cpg) fn variadic_matches(
    parsed: &ParsedFile,
    owner: Node<'_>,
    slot: usize,
    receiver: &VarLocation,
) -> bool {
    owner.kind() != "method_declaration"
        && receiver.path.fields.is_empty()
        && variadic_parameter(owner).is_some_and(|(at, name)| {
            at == slot
                && parsed.node_text(&name) == receiver.path.base
                && syntax::span(name) == (receiver.start_byte, receiver.end_byte)
        })
}

/// The slot and the definition of the variadic parameter of a Go callee.
pub(super) fn variadic_def(
    parsed: &ParsedFile,
    callee: &FunctionId,
    var_index: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Option<(usize, NodeIndex)> {
    let function = callee_params::locate_function(parsed, callee)?;
    let (slot, name) = variadic_parameter(function)?;
    let path = AccessPath::simple(parsed.node_text(&name));
    let definition = var_index.get_ref(
        graph,
        VarKeyRef {
            file: &callee.file,
            function: &callee.name,
            function_start_line: callee.start_line,
            // Go keys a parameter definition by the first line of its function.
            line: callee.start_line,
            path: &path,
            access: VarAccess::Def,
        },
    )?;
    matches!(&graph[definition], CpgNode::Variable { start_byte, end_byte, .. }
        if (*start_byte, *end_byte) == (name.start_byte(), name.end_byte()))
    .then_some((slot, definition))
}

/// The converted and spread arguments of one call into one target. `formal` gives the parameter
/// definition of a slot and whether the parameter is read only through its fields; `variadic`
/// gives the slot and the definition of the variadic parameter.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect(
    late: &mut Late,
    inputs: &SiteInputs<'_>,
    site: &CallSite,
    slots: &[Option<usize>],
    label: FlowConfidence,
    exact_singleton: bool,
    formal: impl Fn(usize) -> Option<(NodeIndex, bool)>,
    variadic: impl Fn() -> Option<(usize, NodeIndex)>,
    later: &Candidates<'_>,
) {
    for ((_, argument), &slot) in inputs.args.iter().zip(slots) {
        let Some(value) = later
            .values()
            .get(&site.caller.file, (argument.start, argument.end))
        else {
            continue;
        };
        let target = if value.spread {
            // The spread must stand exactly at the variadic slot.
            let at_slot = variadic().filter(|&(at, _)| slot == Some(at));
            at_slot.map(|(_, to)| (to, false))
        } else {
            slot.and_then(&formal)
        };
        let Some((to, field_only)) = target else {
            continue;
        };
        let bytes = value.span.0..value.span.1;
        let mut reads = CodePropertyGraph::argument_nodes(
            inputs.caller_id,
            inputs.caller_parsed,
            &inputs.caller_parsed.source[bytes.clone()],
            &bytes,
            inputs.var_index,
            inputs.exact_var_index,
            inputs.graph,
        );
        // A second read on the line has its own node. For a converted argument the positional
        // binder usually finds it too, and `insert_edges` then drops this one.
        if reads.is_empty() {
            reads.extend(later.lookup(site, &bytes));
        }
        if field_only {
            go_field_only::admit(&mut reads, inputs, exact_singleton, &bytes, later);
        }
        for from in reads {
            keep_best(late, (from.index(), to.index()), label);
        }
    }
}

/// One edge for each pair that has none; an edge that is there keeps its label. `remap` holds the
/// new numbers of the later reads.
pub(super) fn insert_edges(
    late: Late,
    remap: &BTreeMap<usize, usize>,
    graph: &mut DiGraph<CpgNode, CpgEdge>,
    stats: &mut DfgLabelStats,
) {
    let mut pairs = Late::new();
    for ((from, to), label) in late {
        let from = remap.get(&from).copied().unwrap_or(from);
        keep_best(&mut pairs, (from, to), label);
    }
    for ((from, to), label) in pairs {
        let (from, to) = (NodeIndex::new(from), NodeIndex::new(to));
        let bound = graph
            .edges_connecting(from, to)
            .any(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)));
        if !bound {
            stats.record_label(label);
            graph.add_edge(from, to, CpgEdge::DataFlow(label));
        }
    }
}
