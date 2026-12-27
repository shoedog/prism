//! Go arguments that hand their value on without being the bare actual (#1223): a converted one,
//! `f(T(x))`, binds the read that the plain spelling `f(x)` binds, for the same targets and with
//! the same label. `go_argument_values` proves the conversion.
//!
//! The edges wait until after Step 5c, which must not see them.

use super::{go_field_only, object_literal_args::SiteInputs, *};
use crate::cpg::later_reads::Candidates;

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

/// The converted arguments of one call into one target. `formal` gives the parameter definition
/// of a slot and whether the parameter is read only through its fields.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect(
    late: &mut Late,
    inputs: &SiteInputs<'_>,
    site: &CallSite,
    slots: &[Option<usize>],
    label: FlowConfidence,
    exact_singleton: bool,
    formal: impl Fn(usize) -> Option<(NodeIndex, bool)>,
    later: &Candidates<'_>,
) {
    for ((_, argument), &slot) in inputs.args.iter().zip(slots) {
        let Some(value) = later
            .values()
            .get(&site.caller.file, (argument.start, argument.end))
        else {
            continue;
        };
        let Some((to, field_only)) = slot.and_then(&formal) else {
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
        // A second read on the line has its own node. The positional binder usually finds it
        // too; `insert_edges` then drops this one.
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
