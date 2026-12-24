//! What the post-merge receiver pass writes to one call site.

use super::receiver_index::{
    classify_go_receiver_expanded_with_partition, screen_go_receiver_prerequisites, GoReceiverCtx,
    GoReceiverFacts, GoReceiverPrereqDrop, GoReceiverPrereqOrigin,
};
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::concrete_receiver::GoConcreteReceiverRoute;
use crate::resolution::go::owner_partition::GoPartitionEvidence;
use crate::resolution::go::promoted_snapshot::{
    consult_promoted_snapshot, GoPromotedSnapshotConsult,
};
use crate::resolution::go::receiver_base::GoReceiverBase;
use crate::resolution::{ReceiverClassification, ReceiverClassifier};

impl CallGraph {
    /// The classification of the site's receiver: the certificate of a field chain on the
    /// method's receiver, else the general classifier. `None`: the site stays as it is.
    pub(crate) fn go_receiver_update(
        &self,
        ctx: &GoReceiverCtx<'_>,
        classifier: &dyn ReceiverClassifier,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
        var_local: bool,
    ) -> Option<(
        ReceiverClassification,
        GoPartitionEvidence,
        Option<GoReceiverPrereqDrop>,
    )> {
        let withheld = match self.go_receiver_base(ctx, facts, site) {
            GoReceiverBase::Proven(proven) => return Some((proven, Default::default(), None)),
            GoReceiverBase::Withheld(line) => Some(GoReceiverPrereqDrop::ReceiverBase(line)),
            GoReceiverBase::NotReceiver => None,
        };
        let (raw_classification, mut evidence, origin) =
            classify_go_receiver_expanded_with_partition(ctx, classifier, facts, var_local);
        let (classification, screen_evidence, prereq_drop) =
            screen_go_receiver_prerequisites(ctx, raw_classification, origin, facts);
        evidence.merge(screen_evidence);
        // A clause of a type whose method is not found (one per build, or promoted from another
        // package) says no more than a name without a type.
        if origin == GoReceiverPrereqOrigin::Clause
            && !self.finds_method(&classification, site, ctx)
        {
            return Some(Default::default());
        }
        let same_scope_reuse = ctx.reuses_unread_local(facts);
        if prereq_drop.is_none() && same_scope_reuse && !classification.proof_shadowed {
            let direct = classification.recovered.as_ref().is_some_and(|recovered| {
                matches!(
                    self.go_concrete_receiver_route(
                        &recovered.static_type,
                        recovered.owner_identity.as_ref(),
                        false,
                        site.receiver_newly_recovered || site.receiver_type.is_none(),
                        &site.callee_name,
                        ctx.caller_file,
                    ),
                    GoConcreteReceiverRoute::ConcreteDirect { .. }
                )
            });
            if !direct {
                // Wave 3 narrows the exception to the constructible failure:
                // same-block `x, err := reset(x)` may restore an existing
                // concrete own-method edge, but must not broaden R2 or any
                // non-direct route that f16663e kept behind the R3 shadow
                // bail. Skip the update entirely so every legacy CallSite
                // field and drop bucket remains byte-identical.
                return None;
            }
        }
        Some((classification, evidence, prereq_drop.or(withheld)))
    }

    /// Whether the recovered type has the method, and one declaration of it.
    fn finds_method(
        &self,
        classification: &ReceiverClassification,
        site: &CallSite,
        ctx: &GoReceiverCtx<'_>,
    ) -> bool {
        classification.recovered.as_ref().is_some_and(|recovered| {
            let route = self.go_concrete_receiver_route(
                &recovered.static_type,
                recovered.owner_identity.as_ref(),
                false,
                false,
                &site.callee_name,
                ctx.caller_file,
            );
            match route {
                GoConcreteReceiverRoute::ConcreteDirect { owner, .. } => {
                    self.one_visible_method(&owner, &site.callee_name, ctx.caller_file)
                }
                GoConcreteReceiverRoute::ConcretePromotedDeferred { owner } => matches!(
                    consult_promoted_snapshot(
                        self.go_promoted_selector_snapshot(),
                        &self.go_method_declarations,
                        &owner,
                        &site.callee_name,
                    ),
                    GoPromotedSnapshotConsult::Hit(_)
                ),
                GoConcreteReceiverRoute::ConcretePromoted { .. }
                | GoConcreteReceiverRoute::EmbeddedInterfaceDispatch { .. }
                | GoConcreteReceiverRoute::FuncValueField { .. } => true,
                _ => false,
            }
        })
    }
}
