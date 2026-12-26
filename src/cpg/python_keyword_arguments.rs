//! Fixed bare keyword operands for ordinary Python calls.

mod attribute_stores;
pub(super) mod rebindings;
mod sites;

use super::build::{
    callee_params::locate_function,
    python_constructor_arguments::{
        formal_def,
        pairs::PairClaims,
        signature::{Actuals, Signature},
    },
    ExactVarIndex,
};
use super::go_returns::source_call;
use super::var_index::VarIndex;
use super::walk_proofs::{
    python_binding::{keyword_names::lexical_scope, keyword_receiver, KeywordReceiver},
    syntax,
};
use super::{CodePropertyGraph, CpgEdge, CpgNode, DfgLabelStats, FlowConfidence, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use petgraph::graph::{DiGraph, NodeIndex};
use std::collections::BTreeMap;
use tree_sitter::Node;

pub(super) fn collect(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    lookup: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
    later: &super::later_reads::Candidates<'_>,
) -> PairClaims {
    let mut claims = PairClaims::default();
    let mut signatures = BTreeMap::new();
    let mut sites_by_name = sites::Sites::default();
    let mut rebindings = rebindings::Rebindings::new(cg, files);
    for (caller_id, sites) in &cg.calls {
        let Some(caller) = files
            .get(&caller_id.file)
            .filter(|p| p.language == Language::Python)
        else {
            continue;
        };
        for site in sites {
            // Skip the syntax and resolver reads for the ordinary positional population.
            if !caller
                .source
                .get(site.start_byte..site.end_byte)
                .is_some_and(|text| text.contains('='))
            {
                continue;
            }
            let Some(call) = source_call(caller, site) else {
                continue;
            };
            if !call
                .child_by_field_name("function")
                .is_some_and(|callee| matches!(callee.kind(), "identifier" | "attribute"))
                || !syntax::args(call)
                    .iter()
                    .any(|arg| arg.kind() == "keyword_argument")
            {
                continue;
            }
            let resolved = cg.resolve_call_site_binding_targets(site);
            let [callee] = resolved.as_slice() else {
                continue;
            };
            if callee.confidence != ResolutionConfidence::Exact
                || callee.kind == ResolutionKind::R6MultiOwnerCandidate
            {
                continue;
            }
            let target = callee.target;
            let proved_receiver = cg.python_class_method_offset(site, target);
            let Some(target_file) = files
                .get(&target.file)
                .filter(|p| p.language == Language::Python)
            else {
                continue;
            };
            let Some((function, signature, receiver)) = signatures
                .entry((target, proved_receiver.is_some()))
                .or_insert_with(|| {
                    let function =
                        target_file.unwrap_decorated(locate_function(target_file, target)?);
                    let signature = Signature::read(target_file, function)?;
                    if proved_receiver.is_some() {
                        return Some((function, signature, None));
                    }
                    if rebindings.declaration_rebound(target_file, function) {
                        return None;
                    }
                    let receiver = KeywordReceiver::read(
                        target_file,
                        function,
                        Some(rebindings.names(target_file)),
                    )?;
                    Some((function, signature, Some(receiver)))
                })
            else {
                continue;
            };
            if proved_receiver.is_none() {
                let scope = lexical_scope(*function);
                if scope.kind() == "class_definition" {
                    if rebindings.attribute_rebound(target_file, target_file, scope, &target.name)
                        || rebindings.attribute_rebound(caller, target_file, scope, &target.name)
                    {
                        continue;
                    }
                } else if rebindings.import_rebound(site, (&target.file, &target.name)) {
                    continue;
                }
            }
            let Some(receiver) = proved_receiver.or_else(|| {
                receiver
                    .as_ref()?
                    .offset(caller, call, target_file, *function)
            }) else {
                continue;
            };
            let Some(actuals) = Actuals::at_call(caller, call) else {
                continue;
            };
            for (position, value, formal) in signature.named_bindings(&actuals, receiver) {
                if let (Some(from), Some(to)) = (
                    bare_use(site, caller, value, lookup, exact, graph, later),
                    formal_def(target_file, target, formal, lookup, graph),
                ) {
                    if later.contains(from) || sites_by_name.unique(cg, site, &target.name, value) {
                        claims.claim(graph, from, to, site, position);
                    }
                }
            }
        }
    }
    claims
}

pub(super) fn insert_edges(
    bindings: BTreeMap<(usize, usize), super::build::python_constructor_arguments::Binding>,
    remap: &BTreeMap<usize, usize>,
    graph: &mut DiGraph<CpgNode, CpgEdge>,
    stats: &mut DfgLabelStats,
) {
    for (from, to) in bindings.into_keys() {
        let from = remap.get(&from).copied().unwrap_or(from);
        stats.record_label(FlowConfidence::Exact);
        graph.add_edge(
            NodeIndex::new(from),
            NodeIndex::new(to),
            CpgEdge::DataFlow(FlowConfidence::Exact),
        );
    }
}

pub(super) fn bare_use(
    site: &CallSite,
    parsed: &ParsedFile,
    value: Node<'_>,
    lookup: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
    later: &super::later_reads::Candidates<'_>,
) -> Option<NodeIndex> {
    let owner = syntax::owner(Some(value));
    let (start, end) = syntax::span(value);
    let id = (&site.caller.file, &site.caller.name, site.caller.start_line);
    if !syntax::owned_by(parsed, owner, &(id.0.clone(), id.1.clone(), id.2))
        || !owner
            .and_then(|node| node.child_by_field_name("body"))
            .is_some_and(|body| syntax::covers(body, (start, end)))
        || !parsed.is_semantic_value_use(start, end)
    {
        return None;
    }
    let from = CodePropertyGraph::argument_var_node_in_span_with_exact(
        &site.caller,
        parsed,
        &AccessPath::simple(parsed.node_text(&value)),
        &value.byte_range(),
        lookup,
        exact,
        graph,
    )
    .or_else(|| later.lookup(site, &value.byte_range()))?;
    matches!(graph[from], CpgNode::Variable { access: VarAccess::Use, start_byte, end_byte, .. }
        if (start_byte, end_byte) == (start, end))
    .then_some(from)
}

/// Check the destination of a keyword descent in the walk's source view.
pub(super) fn proves_slot(
    caller: &ParsedFile,
    call: Node<'_>,
    target: &ParsedFile,
    function: Node<'_>,
    actual: (usize, usize),
    formal: (usize, usize),
    proved_receiver: Option<usize>,
) -> bool {
    let function = target.unwrap_decorated(function);
    let Some(receiver) =
        proved_receiver.or_else(|| keyword_receiver(caller, call, target, function))
    else {
        return false;
    };
    let (Some(actuals), Some(signature)) = (
        Actuals::at_call(caller, call),
        Signature::read(target, function),
    ) else {
        return false;
    };
    let mut bindings = signature.named_bindings(&actuals, receiver);
    bindings.any(|(_, value, name)| syntax::span(value) == actual && syntax::span(name) == formal)
}
