//! Choose the physical entry frame, consulting the activation summary for new frames.

use petgraph::graph::NodeIndex;

use super::{CodePropertyGraph, CrossingSite, Frame, SameLineOrderView, StorageSummaries};
use crate::call_graph::{CallSite, FunctionId};
use crate::cpg::go_returns::{ordinary_return_target, GoVariant};
use crate::resolution::{ResolutionConfidence, ResolvedCallee};

fn same_owner(target: &FunctionId, owner: Option<(&str, &str, usize)>) -> bool {
    owner
        == Some((
            target.file.as_str(),
            target.name.as_str(),
            target.start_line,
        ))
}

pub(super) fn entry_frame(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    site: &CallSite,
    to: NodeIndex,
    variant: Option<&GoVariant>,
    summaries: &mut StorageSummaries,
) -> Result<Frame, &'static str> {
    let mut outcome = cpg.call_graph.resolve_call_site_binding(site);
    // Test the whole binding pool before projecting it to one selected Go target.
    if !all_exact(&outcome.resolved) {
        return Err("target_pool");
    }
    if let Some(variant) = variant {
        outcome
            .resolved
            .retain(|entry| entry.target == &variant.kept);
    }
    let owner = cpg.node_owner(to);
    let ordinary = ordinary_return_target(&outcome);
    let callee = if let [single] = outcome.resolved.as_slice() {
        (outcome.preserved_return_target != Some(single.target) || same_owner(single.target, owner))
            .then_some(single)
            .ok_or("entry_owner")?
    } else {
        let mut matches = outcome
            .resolved
            .iter()
            .filter(|entry| same_owner(entry.target, owner));
        let callee = matches.next().ok_or("entry_owner")?;
        if matches.any(|entry| entry.target != callee.target) {
            return Err("target_pool");
        }
        callee
    };
    if ordinary.is_none_or(|entry| entry.target != callee.target) {
        if let Some(reason) = summaries.refusal(cpg, view, callee.target) {
            return Err(reason);
        }
    }
    Ok(Frame {
        caller: site.caller.clone(),
        site: CrossingSite {
            start_byte: site.start_byte,
            end_byte: site.end_byte,
            slot: None,
        },
        callee: callee.target.clone(),
    })
}

fn all_exact(targets: &[ResolvedCallee<'_>]) -> bool {
    targets
        .iter()
        .all(|entry| entry.confidence == ResolutionConfidence::Exact)
}
