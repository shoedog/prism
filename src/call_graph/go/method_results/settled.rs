//! The third run of the reader of method results (#1257): the result of a method, promoted ones
//! included, on a chain whose every type means the same declaration in every build.
//!
//! It runs only where no other reader found a type. Each step `x.M()` needs the type of `x` to
//! pass `settle_owner` and one proved declaration of `M`: a promoted method by the lookup of a
//! promoted last selector, a declared method or a method of an interface as in the second run.
//! A struct that embeds an interface is refused. A chain starts at a package function, a package
//! variable, or a name that the reader of field locals can read; it never takes the type that
//! the spelling of a constructor suggests (#1308). What it returns still has to pass
//! `admit_new_receiver`.

use super::{read_method, MethodSignatures, Reading, ResultReader, METHOD_RESULT_DEPTH};
use crate::call_graph::go::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use crate::resolution::go::concrete_receiver::GoConcreteReceiverRoute as Route;
use crate::resolution::go::settled_owner::GoSettledOwner;
use crate::resolution::GoOwnerIdentity;

/// The type of the receiver of the call when it is the result of a method: `x.M().Last()`, or a
/// local whose value is such a call.
pub(in crate::call_graph::go) fn settled_method_result(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
) -> Option<GoSettledOwner> {
    if !ctx.parsed.go_boundary_agreed() {
        return None;
    }
    let reader = ResultReader {
        facts,
        var_local,
        by_method: true,
        settled: true,
    };
    let (call, slot) = reader.result_source(ctx)?;
    let (owner, _) = reader.method_result(ctx, call, slot, METHOD_RESULT_DEPTH)?;
    facts
        .satisfiers
        .graph()
        .settle_owner(owner, ctx.caller_file, facts)
        .ok()
}

impl<'f> ResultReader<'_, 'f> {
    /// The signatures of `method` on a value of the type `written`, for one step of a chain.
    pub(super) fn settled_step_signatures(
        &self,
        caller: &str,
        written: GoOwnerIdentity,
        method: &str,
    ) -> Option<MethodSignatures<'f>> {
        let facts = self.facts;
        let graph = facts.satisfiers.graph();
        let settled = graph.settle_owner(written, caller, facts).ok()?;
        let owner = settled.owner();
        match graph.go_concrete_receiver_route(
            &owner.name,
            Some(owner),
            false,
            false,
            method,
            caller,
        ) {
            Route::ConcretePromoted { owner: direct }
            | Route::ConcretePromotedDeferred { owner: direct }
            | Route::ConcreteNoSelector { owner: direct, .. } => {
                let hit = graph.go_promoted_result_method(&direct, method, caller)?;
                let declared = &hit.promoted.target_owner;
                let signature = read_method(facts, declared, hit.declaration, caller)?;
                Some(MethodSignatures::Promoted([signature]))
            }
            Route::ConcreteDirect { .. } | Route::InterfaceDispatch { .. } => {
                let reading = Reading::Result { by_method: true };
                graph.go_method_result_signatures(facts, owner, method, caller, reading)
            }
            _ => None,
        }
    }

    /// The type of a local or a parameter that is no result of a call.
    pub(super) fn settled_name(&self, ctx: &GoReceiverCtx<'_>) -> Option<GoOwnerIdentity> {
        let graph = self.facts.satisfiers.graph();
        graph
            .go_name_owner(ctx, self.facts, self.var_local, ctx.receiver_expr)
            .map(|settled| settled.owner().clone())
    }

    /// The type after the written `fields` of a value of the type `written`.
    pub(super) fn settled_path(
        &self,
        ctx: &GoReceiverCtx<'_>,
        written: GoOwnerIdentity,
        fields: &[String],
    ) -> Option<GoOwnerIdentity> {
        let graph = self.facts.satisfiers.graph();
        let base = graph
            .settle_owner(written, ctx.caller_file, self.facts)
            .ok()?;
        graph
            .go_settled_fields(ctx, self.facts, base, fields)
            .map(|settled| settled.owner().clone())
    }
}
