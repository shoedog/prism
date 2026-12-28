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
use std::collections::HashMap;

use super::syntax::{function_at, returned_operand};
use super::SiteCert;
use super::Verdict;
use crate::ast::AssignmentCallInfo;
use crate::call_graph::{CallSite, FunctionId};
use crate::cpg::go_returns::{matches_owner, method_name, source_call, source_call_at};
use crate::cpg::trace_cuts::byte_span;
use crate::cpg::{CodePropertyGraph, SameLineOrderView};
use crate::data_flow::VarAccessKind;

const FAMILY: &str = "return_flow";

pub(in crate::cpg) fn prove_return_flow(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Verdict {
    match return_flow_certificate(cpg, view, from, to, &mut ReturnTargets::new()) {
        Ok((cert, _)) => Verdict::Proved(cert),
        Err(reason) => Verdict::Unknown(reason),
    }
}

/// The one target whose result a call takes, by the address of the call's record in the graph:
/// each target of a call on an interface has a hop back to it, and each one asks.
pub(super) type ReturnTargets = HashMap<*const CallSite, Option<FunctionId>>;

pub(super) fn return_flow_certificate(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
    return_targets: &mut ReturnTargets,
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
    let operand = cpg.node(from);
    let receiver_slot = |assignment: &AssignmentCallInfo| {
        assignment.lvalues.iter().position(|lhs| {
            (lhs.start_byte, lhs.end_byte, &lhs.path)
                == (receiver.start_byte, receiver.end_byte, &receiver.path)
        })
    };
    let certify = |site, target: &FunctionId, slot, arity| {
        let owner = function_at(callee, target)?;
        returned_operand(callee, owner, operand, slot, arity).then(|| SiteCert {
            file: receiver.file.clone(),
            caller: caller_owner.clone(),
            site,
            actual: byte_span(operand),
            slot,
            target: callee_owner.clone(),
            family: FAMILY,
        })
    };
    if let Some((call, targets)) = cpg.go_return_sites.result_binding(to) {
        // The build retained the source call for this exact receiver definition.
        let target = targets
            .iter()
            .find(|target| matches_owner(target, &callee_owner))
            .ok_or("no_site")?;
        source_call_at(caller, call.span).ok_or("no_site")?;
        let assignment = caller
            .assignment_for_exact_call(call.span.0, call.span.1)
            .ok_or("no_site")?;
        let slot = receiver_slot(&assignment).ok_or("no_site")?;
        let cert = certify(call.span, target, slot, assignment.lvalues.len()).ok_or("no_site")?;
        if !cpg.is_additive_go_return(from, to) {
            return Ok((cert, None));
        }
        let method = method_name(&cpg.call_graph, target);
        let note = format!(
            "Go interface return via `{method}` (one of {} possible targets) from {}:{} into {}:{}, result slot {}",
            targets.len(), target.file, operand.line(), call.file, call.line, cert.slot + 1
        );
        return Ok((cert, Some(note)));
    }

    let mut certified = cpg.return_sites(to).filter_map(|site| {
        source_call(caller, site)?;
        let span = (site.start_byte, site.end_byte);
        // Keep the legacy syntax gate ahead of resolution for unrelated calls in this owner.
        let assignment = caller.assignment_for_exact_call(span.0, span.1)?;
        let slot = receiver_slot(&assignment)?;
        let target = return_targets
            .entry(std::ptr::from_ref(site))
            .or_insert_with(|| {
                let resolved = cpg.call_graph.resolve_call_site_binding(site);
                crate::cpg::go_returns::ordinary_return_target(&resolved)
                    .map(|entry| entry.target.clone())
            })
            .as_ref()?;
        if !matches_owner(target, &callee_owner) {
            return None;
        }
        certify(span, target, slot, assignment.lvalues.len())
    });
    match (certified.next(), certified.next()) {
        (Some(cert), None) => Ok((cert, None)),
        (None, _) => Err("no_site"),
        _ => Err("ambiguous_site"),
    }
}
