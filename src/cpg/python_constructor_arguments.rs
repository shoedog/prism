//! Fixed positional bindings for the separately certified constructor sites.

#[path = "python_constructor_arguments/operands.rs"]
mod operands;
#[path = "python_constructor_arguments/pairs.rs"]
pub(in crate::cpg) mod pairs;
#[path = "python_constructor_arguments/signature.rs"]
pub(in crate::cpg) mod signature;

use super::*;
use crate::cpg::trace_cuts::CrossingSite;
use crate::cpg::trace_frames::Frame;
use crate::cpg::walk_proofs::SiteCert;
use crate::data_flow::VarLocation;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Bindings {
    edges: BTreeMap<(usize, usize), Binding>,
    unused: BTreeMap<usize, Vec<CallSite>>,
}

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
    pub(in crate::cpg) fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    pub(in crate::cpg) fn targets(&self, from: NodeIndex) -> impl Iterator<Item = NodeIndex> + '_ {
        self.edges
            .range((from.index(), 0)..=(from.index(), usize::MAX))
            .map(|(&(_, to), _)| NodeIndex::new(to))
    }

    pub(super) fn source_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.edges
            .keys()
            .map(|&(from, _)| from)
            .chain(self.unused.keys().copied())
    }

    pub(super) fn remap_sources(&mut self, indices: &BTreeMap<usize, usize>) {
        if indices.is_empty() {
            return;
        }
        self.edges = std::mem::take(&mut self.edges)
            .into_iter()
            .map(|((from, to), binding)| {
                ((indices.get(&from).copied().unwrap_or(from), to), binding)
            })
            .collect();
        self.unused = std::mem::take(&mut self.unused)
            .into_iter()
            .map(|(from, sites)| (indices.get(&from).copied().unwrap_or(from), sites))
            .collect();
    }

    pub(super) fn insert_edges(
        &self,
        graph: &mut DiGraph<CpgNode, CpgEdge>,
        stats: &mut DfgLabelStats,
    ) {
        for &(from, to) in self.edges.keys() {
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
    later: &crate::cpg::later_reads::Candidates<'_>,
) -> Bindings {
    let mut bindings = Bindings::default();
    let mut pairs = pairs::PairClaims::default();
    let mut signatures = BTreeMap::new();
    let mut class_rebindings = BTreeMap::new();
    let mut rebindings =
        crate::cpg::python_keyword_arguments::rebindings::Rebindings::new(cg, files);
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
        let Some((function, signature, formals)) = signatures
            .entry(target)
            .or_insert_with(|| initializer(callee, target, lookup, graph))
        else {
            continue;
        };
        if !signature.accepts(&actuals, 1) {
            continue;
        }
        let mut record = |from: NodeIndex, formal, position| match formal {
            FormalTarget::Def(to) => pairs.claim(graph, from, to, site, position),
            FormalTarget::Unused => bindings
                .unused
                .entry(from.index())
                .or_default()
                .push(site.clone()),
            FormalTarget::Unmodeled => {}
        };
        for (position, (&actual, &formal)) in actuals.prefix.iter().zip(formals.iter()).enumerate()
        {
            if formal == FormalTarget::Unmodeled {
                continue;
            }
            let mut nodes = operands::argument_nodes(site, caller, actual, lookup, exact, graph);
            if nodes.is_empty() {
                nodes.extend(later.lookup(site, &actual.byte_range()));
            }
            for from in nodes {
                record(from, formal, position);
            }
        }
        for (position, actual, formal) in signature.named_bindings(&actuals, 1) {
            let (class_name, rebound) = class_rebindings.entry(target).or_insert_with(|| {
                let class = crate::cpg::walk_proofs::python_binding::keyword_names::lexical_scope(
                    *function,
                );
                (
                    class
                        .child_by_field_name("name")
                        .map(|name| callee.node_text(&name)),
                    rebindings.declaration_rebound(callee, class),
                )
            });
            if *rebound
                || class_name
                    .is_some_and(|name| rebindings.import_rebound(site, (&target.file, name)))
            {
                break;
            }
            if let Some(from) = crate::cpg::python_keyword_arguments::bare_use(
                site, caller, actual, lookup, exact, graph, later,
            ) {
                record(
                    from,
                    formal_target(callee, target, *function, formal, lookup, graph),
                    position,
                );
            }
        }
    }
    bindings.edges = pairs.finish();
    bindings
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FormalTarget {
    Def(NodeIndex),
    Unused,
    Unmodeled,
}

fn initializer<'tree>(
    parsed: &'tree ParsedFile,
    target: &FunctionId,
    lookup: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Option<(
    tree_sitter::Node<'tree>,
    signature::Signature<'tree>,
    Vec<FormalTarget>,
)> {
    let function = callee_params::locate_function(parsed, target)?;
    let signature = signature::Signature::read(parsed, function)?;
    let formals = signature
        .fixed
        .iter()
        .skip(1)
        .map(|formal| formal_target(parsed, target, function, formal.name, lookup, graph))
        .collect();
    Some((function, signature, formals))
}

fn formal_target(
    parsed: &ParsedFile,
    target: &FunctionId,
    function: tree_sitter::Node<'_>,
    formal: tree_sitter::Node<'_>,
    lookup: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> FormalTarget {
    if let Some(def) = formal_def(parsed, target, formal, lookup, graph) {
        FormalTarget::Def(def)
    } else if parsed.classify_parameter_use(&function, parsed.node_text(&formal))
        == crate::ast::ParameterUse::Unused
    {
        FormalTarget::Unused
    } else {
        FormalTarget::Unmodeled
    }
}

pub(in crate::cpg) fn formal_def(
    parsed: &ParsedFile,
    target: &FunctionId,
    formal: tree_sitter::Node<'_>,
    lookup: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> Option<NodeIndex> {
    let path = AccessPath::simple(parsed.node_text(&formal));
    lookup
        .get_ref(
            graph,
            VarKeyRef {
                file: &target.file,
                function: &target.name,
                function_start_line: target.start_line,
                line: target.start_line,
                path: &path,
                access: VarAccess::Def,
            },
        )
        .filter(|&def| {
            // A body-local definition can have the same line key. Require formal bytes.
            matches!(&graph[def], CpgNode::Variable { start_byte, end_byte, .. }
            if (*start_byte, *end_byte) == (formal.start_byte(), formal.end_byte()))
        })
}

impl CodePropertyGraph {
    pub(in crate::cpg) fn constructor_argument(
        &self,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<&Binding> {
        self.constructor_arguments
            .edges
            .get(&(from.index(), to.index()))
    }

    /// Whether this physical class call binds the occurrence, including an unused formal.
    pub fn python_constructor_argument_bound(&self, site: &CallSite, actual: &VarLocation) -> bool {
        if self.call_graph.python_constructors.target(site).is_none() {
            return false;
        }
        let matches_bytes = |node| {
            matches!(self.node(node), CpgNode::Variable { start_byte, end_byte, .. }
            if (*start_byte, *end_byte) == (actual.start_byte, actual.end_byte))
        };
        let from = self
            .var_node_for_location(actual)
            .filter(|&node| matches_bytes(node))
            .or_else(|| {
                self.later_reads.iter().find_map(|(&index, read)| {
                    let node = NodeIndex::new(index);
                    (read.site.caller == site.caller
                        && (read.site.start_byte, read.site.end_byte)
                            == (site.start_byte, site.end_byte)
                        && matches_bytes(node)
                        && self.to_var_location(node).as_ref() == Some(actual))
                    .then_some(node)
                })
            });
        let Some(from) = from else { return false };
        self.constructor_arguments
            .edges
            .range((from.index(), 0)..=(from.index(), usize::MAX))
            .any(|(_, binding)| binding.site == *site)
            || self
                .constructor_arguments
                .unused
                .get(&from.index())
                .is_some_and(|sites| sites.contains(site))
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
            family: "python_constructor_argument",
        })
    }
}
