//! The value declared by `for _, v := range xs`, for assertions on `v`.

use super::collection_receiver::{
    collection_path, field_element_owner, local_element, range_value_collection,
};
use super::method_result_receiver::written_owner;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind};
use crate::resolution::{GoOwnerIdentity, ReceiverRecovery};

pub(super) fn range_value_owner(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    at: usize,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
    let parsed = ctx.parsed;
    let collection = range_value_collection(parsed, at)?;
    let (base, hops) = collection_path(parsed, collection)?;
    let binding = binding_at(parsed, parsed.node_text(&base), base.start_byte());
    let at = binding.decl?.start;
    if hops.is_empty() {
        let declared = parsed.go_declared_local(at);
        if declared.call.is_some() || declared.assertion || declared.clause {
            return None;
        }
        let (written, recovery) = declared.written?;
        if recovery == ReceiverRecovery::VarDecl && !var_local {
            return None;
        }
        return local_element(ctx, facts, &written, recovery, at).map(|element| element.owner);
    }
    let graph = facts.satisfiers.graph();
    let owner = if binding.kind == GoBindingKind::Receiver {
        graph.go_header_receiver_owner(ctx, base, facts)?
    } else {
        written_owner(ctx, facts, at, var_local)?
    };
    field_element_owner(ctx, facts, owner, &hops)
}
