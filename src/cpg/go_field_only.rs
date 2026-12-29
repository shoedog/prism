//! Step 5b for a Go parameter that is read only through its fields (#1259): it takes an argument
//! only where the argument carries a whole value.
//!
//! Such a parameter's definition reaches every projected field read, so a value that stands in
//! one field of the argument must not arrive there. The call has one exact target, the argument
//! is `d` or `&d`, and every definition of `d` that reaches it brings a whole value: none of the
//! names it is computed from takes a field. The rest refuses; the edge is then missing, as it was.

use super::object_literal_args::SiteInputs;
use super::step5c::field_return::takes_a_field;
use super::{CpgEdge, CpgNode, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::go::field_only_formal::GoDefinition;
use crate::cpg::element_store_edges::is_element_store;
use crate::cpg::later_reads::Candidates;
use crate::cpg::var_index::VarKeyRef;
use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use petgraph::Direction::Incoming;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[cfg(test)]
#[path = "go_field_only_tests.rs"]
mod tests;

/// The most copies followed from the argument back to the value: `w := d` is one.
const MAX_COPIES: usize = 8;

/// Empties `reads`, the argument's nodes, unless the argument at `span` may be bound to a
/// field-only parameter of the call's target. `exact_singleton`: the call has one target and it
/// is exact.
pub(super) fn admit(
    reads: &mut Vec<NodeIndex>,
    site: &SiteInputs<'_>,
    exact_singleton: bool,
    span: &Range<usize>,
    later: &Candidates<'_>,
) {
    let whole = exact_singleton
        && matches!(
            reads[..],
            [read] if !later.contains(read) && argument_is(site, span, read)
        )
        && Walk {
            site,
            names: Vec::new(),
            done: BTreeMap::new(),
        }
        .whole(reads[0])
        .is_some();
    if !whole {
        reads.clear();
    }
}

/// Whether the argument is the name `read` reads, or `&` of it.
fn argument_is(site: &SiteInputs<'_>, span: &Range<usize>, read: NodeIndex) -> bool {
    let parsed = site.caller_parsed;
    let CpgNode::Variable { path, access, .. } = &site.graph[read] else {
        return false;
    };
    let Some(mut node) = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(span.start, span.end)
    else {
        return false;
    };
    if node.kind() == "unary_expression" {
        let address = node
            .child_by_field_name("operator")
            .is_some_and(|operator| parsed.node_text(&operator) == "&");
        let Some(operand) = node.child_by_field_name("operand").filter(|_| address) else {
            return false;
        };
        node = operand;
    }
    node.kind() == "identifier"
        && *access == VarAccess::Use
        && path.is_simple()
        && parsed.node_text(&node) == path.base
}

/// The read of `path` on `line` in the caller.
fn read_of(site: &SiteInputs<'_>, path: &AccessPath, line: usize) -> Option<NodeIndex> {
    site.var_index.get_ref(
        site.graph,
        VarKeyRef {
            file: &site.caller_id.file,
            function: &site.caller_id.name,
            function_start_line: site.caller_id.start_line,
            line,
            path,
            access: VarAccess::Use,
        },
    )
}

/// One walk from an argument back over the definitions that reach it.
struct Walk<'a, 'b> {
    site: &'a SiteInputs<'b>,
    /// The names on the way from the argument to the read at hand.
    names: Vec<String>,
    /// Per read found whole: the names below it, itself included, and the most copies below it.
    /// One walk per read keeps the work linear in the definitions.
    done: BTreeMap<NodeIndex, (BTreeSet<String>, usize)>,
}

impl Walk<'_, '_> {
    /// Whether the read holds a whole value: the most copies below it, or `None`.
    fn whole(&mut self, read: NodeIndex) -> Option<usize> {
        let graph = self.site.graph;
        let CpgNode::Variable { path, .. } = &graph[read] else {
            return None;
        };
        if let Some((below, copies)) = self.done.get(&read) {
            let repeated = self.names.iter().any(|name| below.contains(name));
            let fits = self.names.len() + copies <= MAX_COPIES;
            return (!repeated && fits).then_some(*copies);
        }
        if self.names.contains(&path.base)
            || self.names.len() > MAX_COPIES
            || takes_a_field(graph, read)
        {
            return None;
        }
        self.names.push(path.base.clone());
        let found = self.definitions(read, path);
        self.names.pop();
        let (mut below, copies) = found?;
        below.insert(path.base.clone());
        self.done.insert(read, (below, copies));
        Some(copies)
    }

    /// Every definition that reaches the read, when all are whole and one brings a value.
    fn definitions(
        &mut self,
        read: NodeIndex,
        name: &AccessPath,
    ) -> Option<(BTreeSet<String>, usize)> {
        let graph = self.site.graph;
        let parsed = self.site.caller_parsed;
        let caller = self.site.caller_id;
        let mut below = BTreeSet::new();
        let mut copies = 0;
        let mut valued = false;
        for edge in graph
            .edges_directed(read, Incoming)
            .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .filter(|edge| !is_element_store(graph, edge.source(), read, edge.weight()))
        {
            let CpgNode::Variable {
                file,
                function,
                function_start_line,
                path,
                access: VarAccess::Def,
                start_byte,
                end_byte,
                ..
            } = &graph[edge.source()]
            else {
                return None;
            };
            if path != name
                || *file != caller.file
                || *function != caller.name
                || *function_start_line != caller.start_line
            {
                return None;
            }
            match parsed.go_whole_definition(*start_byte..*end_byte) {
                GoDefinition::Parameter => valued = true,
                GoDefinition::Empty => {}
                GoDefinition::Computed(value) => {
                    let takes = parsed.go_names_read(value).into_iter().any(|(path, line)| {
                        read_of(self.site, &path, line)
                            .is_some_and(|read| takes_a_field(graph, read))
                    });
                    if takes {
                        return None;
                    }
                    valued = true;
                }
                GoDefinition::Copy(from) => {
                    let source = read_of(
                        self.site,
                        &AccessPath::simple(parsed.node_text(&from)),
                        from.start_position().row + 1,
                    )?;
                    copies = copies.max(1 + self.whole(source)?);
                    if let Some((names, _)) = self.done.get(&source) {
                        below.extend(names.iter().cloned());
                    }
                    valued = true;
                }
                GoDefinition::Refused => return None,
            }
        }
        valued.then_some((below, copies))
    }
}
