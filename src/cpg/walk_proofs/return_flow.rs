//! The return-flow certificate (lane 8 I-walk, PR 5c): which one assigned call a `ReturnFlow`
//! hop `from -> to` returns into. `from` is a returned operand of the callee, `to` the receiving
//! Def of the caller. The hop is certified only when exactly one call site of `to`'s owner
//!
//! - is a source call node of its exact span, free of parse errors, whose bytes are the whole
//!   right-hand side of an assignment (`assignment_for_exact_call`),
//! - assigns its result to the receiver Def's exact bytes and path, in a position of the left
//!   side that has the returned operand's component and arity (`returned_operand`), and
//! - resolves to the owner of `from` under the shared return pool rule.
//!
//! Anything else is `Unknown` (never `Refused`: the base gate owns refusals). The slot of the
//! certificate is the component position, not an argument position; a frame ignores it.

use petgraph::graph::NodeIndex;

use super::syntax::{function_at, returned_operand};
use super::SiteCert;
#[cfg(test)]
use super::Verdict;
use crate::cpg::go_returns::{matches_owner, source_call, whole_rhs, ReturnPool};
use crate::cpg::trace_cuts::byte_span;
use crate::cpg::{CodePropertyGraph, SameLineOrderView};
use crate::data_flow::VarAccessKind;

const FAMILY: &str = "return_flow";

#[cfg(test)]
pub(in crate::cpg) fn prove_return_flow(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Verdict {
    match return_flow_certificate(cpg, view, from, to) {
        Ok((cert, _)) => Verdict::Proved(cert),
        Err(reason) => Verdict::Unknown(reason),
    }
}

pub(in crate::cpg) fn return_flow_certificate(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Result<(SiteCert, Option<String>), &'static str> {
    let Some(receiver) = cpg
        .to_var_location(to)
        .filter(|receiver| receiver.kind == VarAccessKind::Def)
    else {
        return Err("no_receiver");
    };
    let (Some(callee_owner), Some(caller_owner)) = (cpg.node_file_fn(from), cpg.node_file_fn(to))
    else {
        return Err("no_owner");
    };
    let (Some(caller), Some(callee)) = (
        view.ledger_file(cpg.node(to).file()),
        view.ledger_file(&callee_owner.0),
    ) else {
        return Err("no_view");
    };
    let mut certified = cpg.return_sites(to).filter_map(|site| {
        source_call(caller, site)?;
        let assignment = caller.assignment_for_exact_call(site.start_byte, site.end_byte)?;
        let slot = assignment.lvalues.iter().position(|lhs| {
            (lhs.start_byte, lhs.end_byte, &lhs.path)
                == (receiver.start_byte, receiver.end_byte, &receiver.path)
        })?;
        let resolved = cpg.call_graph.resolve_call_site_binding(site);
        let (target, count) = match ReturnPool::classify(caller, whole_rhs(site, &assignment).then_some(site), &resolved.resolved) {
            ReturnPool::Single(entry) if matches_owner(entry.target, &callee_owner) => (entry.target, None),
            ReturnPool::Interface(entries) if cpg.go_return_sites.is_result(to) => {
                (entries.iter().find(|entry| matches_owner(entry.target, &callee_owner))?.target, Some(entries.len()))
            }
            _ => return None,
        };
        let owner = function_at(callee, target)?;
        returned_operand(
            callee,
            owner,
            cpg.node(from),
            slot,
            assignment.lvalues.len(),
        )
        .then(|| (SiteCert {
            file: cpg.node(to).file().to_owned(),
            caller: caller_owner.clone(),
            site: (site.start_byte, site.end_byte),
            actual: byte_span(cpg.node(from)),
            slot,
            target: callee_owner.clone(),
            family: FAMILY,
        }, count.map(|count| {
            let method = cpg.call_graph.method_owners.get(target)
                .map_or_else(|| target.name.clone(), |owner| format!("{owner}.{}", target.name));
            format!("Go interface return via `{method}` (one of {count} possible targets) from {}:{} into {}:{}, result slot {}",
                target.file, cpg.node(from).line(), site.caller.file, site.line, slot + 1)
        })))
    });
    match (certified.next(), certified.next()) {
        (Some(cert), None) => Ok(cert),
        (None, _) => Err("no_site"),
        _ => Err("ambiguous_site"),
    }
}
