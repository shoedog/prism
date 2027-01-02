//! A TS/TSX argument that is one identifier below erased wrappers (`show(x as T)`, `show(x!)`)
//! hands that very value to the parameter (#1223). An edge needs one Exact target, a fixed slot,
//! a read at the identifier's bytes and the wrapper itself; a wrapper around anything else
//! proves no transfer.

use std::collections::{BTreeMap, HashMap};

use petgraph::graph::DiGraph;

use super::{
    bare_param_admission::Admission,
    callee_params::{admit_anonymous_slots, ParamCache},
    python_constructor_arguments::pairs::PairClaims,
    spread_args, CodePropertyGraph, ExactVarIndex,
};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::cpg::go_returns::source_call;
use crate::cpg::var_index::VarIndex;
use crate::cpg::walk_proofs::syntax;
use crate::cpg::{CpgEdge, CpgNode, VarAccess};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};

/// Pairs (read, parameter) for wrapped identifiers. Reads the graph, adds nothing.
pub(super) fn collect(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    lookup: &VarIndex,
    exact: &ExactVarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
) -> PairClaims {
    let mut claims = PairClaims::default();
    let parameters = ParamCache::new(files);
    for (caller_id, sites) in &cg.calls {
        let Some(caller) = files
            .get(&caller_id.file)
            .filter(|p| matches!(p.language, Language::TypeScript | Language::Tsx))
        else {
            continue;
        };
        for site in sites {
            // Skip the syntax and resolver reads where no wrapper can be spelled.
            if !caller
                .source
                .get(site.start_byte..site.end_byte)
                .is_some_and(|text| {
                    ["as", "satisfies", "!", "<"]
                        .iter()
                        .any(|spelling| text.contains(spelling))
                })
            {
                continue;
            }
            // `new C(x as T)` is not an ordinary call.
            let Some(call) =
                source_call(caller, site).filter(|call| call.kind() == "call_expression")
            else {
                continue;
            };
            let wrapped: Vec<_> = syntax::args(call)
                .into_iter()
                .filter_map(|argument| Some((argument, syntax::erased_identifier(argument)?)))
                .collect();
            if wrapped.is_empty() {
                continue;
            }
            let targets = cg.resolve_call_site_binding_targets(site);
            let [resolved] = targets.as_slice() else {
                continue;
            };
            // A cross-file JS/TS name match reads Exact as a binding and reports NameOnly
            // (#891). A new edge does not add that guess.
            if resolved.kind == ResolutionKind::R6MultiOwnerCandidate
                || cg.js_ts_foreign_free_single(site, resolved)
                || resolved.confidence != ResolutionConfidence::Exact
            {
                continue;
            }
            let target = resolved.target;
            let Some(target_file) = files.get(&target.file) else {
                continue;
            };
            let facts = parameters.get(target, target_file, lookup, graph, None);
            let formals = admit_anonymous_slots(
                target,
                resolved.kind,
                facts.get().and_then(Option::as_deref).unwrap_or_default(),
                |formal| formal.bare.is_some(),
            );
            let admission = Admission::new(
                formals
                    .first()
                    .and_then(Option::as_ref)
                    .and_then(|formal| formal.bare),
                site,
                cg,
                resolved,
                true,  // one Exact target, checked above
                false, // a cross-file free single match reports NameOnly in JS/TS
            );
            let (arguments, offsets) = spread_args::for_call(caller, site);
            let slots: HashMap<_, _> = arguments
                .into_iter()
                .zip(offsets.slot)
                .filter_map(|((_, span), slot)| Some((span, slot?)))
                .collect();
            for (argument, identifier) in wrapped {
                let Some(&slot) = slots.get(&argument.byte_range()) else {
                    continue;
                };
                let Some(to) = formals
                    .get(slot)
                    .and_then(Option::as_ref)
                    .filter(|formal| admission.ordinary(formal.bare))
                    .and_then(|formal| formal.resolve(lookup, graph))
                else {
                    continue;
                };
                let span = identifier.byte_range();
                let Some(from) = CodePropertyGraph::argument_var_node_in_span_with_exact(
                    caller_id,
                    caller,
                    &AccessPath::simple(caller.node_text(&identifier)),
                    &span,
                    lookup,
                    exact,
                    graph,
                ) else {
                    continue;
                };
                if matches!(graph[from], CpgNode::Variable { access: VarAccess::Use, start_byte, end_byte, .. }
                    if (start_byte, end_byte) == (span.start, span.end))
                {
                    claims.claim(graph, from, to, site, slot);
                }
            }
        }
    }
    claims
}
