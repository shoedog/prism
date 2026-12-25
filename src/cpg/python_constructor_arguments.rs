//! Fixed positional bindings for the separately certified constructor sites.

#[path = "python_constructor_arguments/signature.rs"]
mod signature;

use super::*;
use crate::cpg::trace_cuts::CrossingSite;
use crate::cpg::trace_frames::Frame;
use crate::cpg::walk_proofs::SiteCert;
use crate::data_flow::VarLocation;
use tree_sitter::Node;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Bindings(BTreeMap<(usize, usize), Binding>);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::cpg) struct Binding {
    pub(in crate::cpg) site: CallSite,
    position: usize,
}

impl Binding {
    pub(in crate::cpg) fn crossing_site(&self, slot: Option<usize>) -> CrossingSite {
        CrossingSite {
            start_byte: self.site.start_byte,
            end_byte: self.site.end_byte,
            slot,
        }
    }

    pub(in crate::cpg) fn argument_site(&self) -> CrossingSite {
        self.crossing_site(Some(self.position))
    }
}

impl Bindings {
    pub(super) fn insert_edges(
        &self,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        stats: &mut DfgLabelStats,
    ) {
        for &(from, to) in self.0.keys() {
            stats.record_label(FlowConfidence::Exact);
            graph.add_edge(
                NodeIndex::new(from),
                NodeIndex::new(to),
                CpgEdge::DataFlow(FlowConfidence::Exact),
            );
        }
    }
}

pub(super) fn collect(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    lookup: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Bindings {
    let mut bindings = Bindings::default();
    let mut signatures = BTreeMap::new();
    for (target, site) in cg.python_constructors.incoming() {
        let (Some(caller), Some(callee)) = (files.get(&site.caller.file), files.get(&target.file))
        else {
            continue;
        };
        if cg.python_constructors.target(site) != Some(target) {
            continue;
        }
        let Some(actuals) = signature::Actuals::read(caller, site) else {
            continue;
        };
        let Some((signature, formals)) = signatures
            .entry(target)
            .or_insert_with(|| initializer(callee, target, lookup, graph))
        else {
            continue;
        };
        if !signature.accepts(&actuals) {
            continue;
        }
        for (position, (actual, formal)) in actuals.prefix.iter().zip(formals).enumerate() {
            let Some(to) = *formal else { continue };
            let Some(value) = value_occurrence(*actual) else {
                continue;
            };
            let span = value.byte_range();
            let text = caller.node_text(&value);
            for from in CodePropertyGraph::argument_nodes(
                &site.caller,
                caller,
                text,
                &span,
                lookup,
                exact,
                graph,
            ) {
                if matches!(&graph[from], CpgNode::Variable {
                    access: VarAccess::Use, start_byte, end_byte, ..
                } if start_byte < end_byte)
                {
                    bindings
                        .0
                        .entry((from.index(), to.index()))
                        .or_insert_with(|| Binding {
                            site: site.clone(),
                            position,
                        });
                }
            }
        }
    }
    bindings
}

fn initializer<'tree>(
    parsed: &'tree ParsedFile,
    target: &FunctionId,
    lookup: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Option<(signature::Signature<'tree>, Vec<Option<NodeIndex>>)> {
    let function = callee_params::locate_function(parsed, target)?;
    let signature = signature::Signature::read(parsed, function)?;
    let formals = signature
        .fixed
        .iter()
        .skip(1)
        .map(|formal| {
            let path = AccessPath::simple(parsed.node_text(&formal.name));
            let def = lookup.get_ref(
                graph,
                VarKeyRef {
                    file: &target.file,
                    function: &target.name,
                    function_start_line: target.start_line,
                    line: target.start_line,
                    path: &path,
                    access: VarAccess::Def,
                },
            )?;
            // The line key can also name a body-local definition. Require the formal's bytes.
            matches!(&graph[def], CpgNode::Variable { start_byte, end_byte, .. }
            if (*start_byte, *end_byte) == (formal.name.start_byte(), formal.name.end_byte()))
            .then_some(def)
        })
        .collect();
    Some((signature, formals))
}

fn value_occurrence(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        node = node
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())?;
    }
    // A projected access path is a value operand. A nested call or an operator's
    // inputs do not by themselves prove what the enclosing expression supplies.
    let mut base = node;
    while matches!(base.kind(), "attribute" | "subscript") {
        base = base.child_by_field_name(if base.kind() == "attribute" {
            "object"
        } else {
            "value"
        })?;
    }
    (base.kind() == "identifier").then_some(node)
}

impl CodePropertyGraph {
    pub(in crate::cpg) fn constructor_argument(
        &self,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<&Binding> {
        self.constructor_arguments
            .0
            .get(&(from.index(), to.index()))
    }

    /// Whether this physical class call has a binding edge for this source occurrence.
    pub fn python_constructor_argument_bound(&self, site: &CallSite, actual: &VarLocation) -> bool {
        if self.call_graph.python_constructors.target(site).is_none() {
            return false;
        }
        let Some(from) = self.var_node_for_location(actual) else {
            return false;
        };
        if !matches!(self.node(from), CpgNode::Variable { start_byte, end_byte, .. }
            if (*start_byte, *end_byte) == (actual.start_byte, actual.end_byte))
        {
            return false;
        }
        self.constructor_arguments
            .0
            .range((from.index(), 0)..)
            .take_while(|((source, _), _)| *source == from.index())
            .any(|(_, binding)| binding.site == *site)
    }

    pub(in crate::cpg) fn constructor_frame(&self, binding: &Binding) -> Option<Frame> {
        Some(Frame {
            caller: binding.site.caller.clone(),
            site: binding.crossing_site(None),
            callee: self
                .call_graph
                .python_constructors
                .target(&binding.site)?
                .clone(),
        })
    }

    // Any return flow out of this initializer belongs to an ordinary explicit
    // invocation. A constructor frame has no caller result being fed by it.
    pub(in crate::cpg) fn constructor_return_blocked(
        &self,
        frame: &Frame,
        from: NodeIndex,
    ) -> bool {
        frame.callee.name == "__init__"
            && self.node_owner(from)
                == Some((
                    frame.callee.file.as_str(),
                    frame.callee.name.as_str(),
                    frame.callee.start_line,
                ))
            && self
                .call_graph
                .python_constructors
                .callers(&frame.callee)
                .any(|site| {
                    site.caller == frame.caller
                        && (site.start_byte, site.end_byte)
                            == (frame.site.start_byte, frame.site.end_byte)
                })
    }

    pub(in crate::cpg) fn constructor_certificate(
        &self,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<SiteCert> {
        let binding = self.constructor_argument(from, to)?;
        let CpgNode::Variable {
            start_byte,
            end_byte,
            ..
        } = self.node(from)
        else {
            return None;
        };
        Some(SiteCert {
            file: binding.site.caller.file.clone(),
            caller: self.node_file_fn(from)?,
            site: (binding.site.start_byte, binding.site.end_byte),
            actual: (*start_byte, *end_byte),
            slot: binding.position,
            target: self.node_file_fn(to)?,
            family: "python_constructor_positional",
        })
    }
}
