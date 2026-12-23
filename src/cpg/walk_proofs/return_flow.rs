//! The return-flow certificate (lane 8 I-walk, PR 5c): which one assigned call a `ReturnFlow`
//! hop `from -> to` returns into. `from` is a returned operand of the callee, `to` the receiving
//! Def of the caller. The hop is certified only when exactly one call site of `to`'s owner
//!
//! - is a source call node of its exact span, free of parse errors, whose bytes are the whole
//!   right-hand side of an assignment (`assignment_for_exact_call`),
//! - assigns its result to the receiver Def's exact bytes and path, in a position of the left
//!   side that has the returned operand's component and arity (`returned_operand`), and
//! - resolves to exactly one Exact callee, which is the owner of `from`.
//!
//! Anything else is `Unknown` (never `Refused`: the base gate owns refusals). The slot of the
//! certificate is the component position, not an argument position; a frame ignores it.

use petgraph::graph::NodeIndex;

use super::syntax::{function_at, returned_operand};
use super::{SiteCert, Verdict};
use crate::call_graph::CallSiteOrigin;
use crate::cpg::build::singleton_exact;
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
    let Some(receiver) = cpg
        .to_var_location(to)
        .filter(|receiver| receiver.kind == VarAccessKind::Def)
    else {
        return Verdict::Unknown("no_receiver");
    };
    let (Some(callee_owner), Some(caller_owner)) = (cpg.node_file_fn(from), cpg.node_file_fn(to))
    else {
        return Verdict::Unknown("no_owner");
    };
    let (Some(caller), Some(callee)) = (
        view.ledger_file(cpg.node(to).file()),
        view.ledger_file(&callee_owner.0),
    ) else {
        return Verdict::Unknown("no_view");
    };
    let mut certified = cpg.return_sites(to).filter_map(|site| {
        let call = caller
            .tree
            .root_node()
            .descendant_for_byte_range(site.start_byte, site.end_byte)?;
        if call.byte_range() != (site.start_byte..site.end_byte)
            || !caller.language.is_call_node(call.kind())
            || call.has_error()
            || site.origin != CallSiteOrigin::Source
        {
            return None;
        }
        let assignment = caller.assignment_for_exact_call(site.start_byte, site.end_byte)?;
        let slot = assignment.lvalues.iter().position(|lhs| {
            (lhs.start_byte, lhs.end_byte, &lhs.path)
                == (receiver.start_byte, receiver.end_byte, &receiver.path)
        })?;
        let resolved = cpg.call_graph.resolve_call_site_binding(site);
        let target = singleton_exact(&resolved)?.target;
        if (&target.file, &target.name, target.start_line)
            != (&callee_owner.0, &callee_owner.1, callee_owner.2)
        {
            return None;
        }
        let owner = function_at(callee, target)?;
        returned_operand(
            callee,
            owner,
            cpg.node(from),
            slot,
            assignment.lvalues.len(),
        )
        .then(|| SiteCert {
            file: cpg.node(to).file().to_owned(),
            caller: caller_owner.clone(),
            site: (site.start_byte, site.end_byte),
            actual: byte_span(cpg.node(from)),
            slot,
            target: callee_owner.clone(),
            family: FAMILY,
        })
    });
    match (certified.next(), certified.next()) {
        (Some(cert), None) => Verdict::Proved(cert),
        (None, _) => Verdict::Unknown("no_site"),
        _ => Verdict::Unknown("ambiguous_site"),
    }
}
