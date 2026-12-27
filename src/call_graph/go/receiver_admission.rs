//! A receiver type that no older reader found is published only with a proved target (#1257).

use super::method_result_receiver::files_cover_caller;
use super::receiver_declaration::typed;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use super::receiver_update::site_with_receiver;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::receiver_base::{GoLastSelector, GoLastSelectorSource};
use crate::resolution::go::settled_owner::GoSettledOwner;
use crate::resolution::{ReceiverClassification, ReceiverRecovery, ResolutionConfidence};

impl CallGraph {
    /// The receiver of the type `owner` for the site, or `None` when the site keeps `today`.
    ///
    /// Both are resolved in the caller's file, with the site as each would publish it. The new
    /// type is taken only when its last selector is proved, today's call has no certain target,
    /// and the new one has: one target for a method, in a file that every build of the caller
    /// compiles; for an interface, every target of today among the new ones. So a certain target
    /// cannot change, and a right possible one cannot be lost.
    pub(crate) fn admit_new_receiver(
        &self,
        owner: GoSettledOwner,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> Option<ReceiverClassification> {
        let named = owner.owner();
        if ctx
            .parsed
            .go_local_type_shadows(&ctx.fn_node, &named.name, ctx.call_start_byte)
        {
            return None;
        }
        let selector = self
            .prove_last_selector(named, ctx, facts, site, GoLastSelectorSource::FieldLocal)
            .ok()?;
        let new = typed(
            named.name.clone(),
            Some(named.clone()),
            ReceiverRecovery::FieldTyped,
        );
        let targets = |classification: &ReceiverClassification| {
            let written = site_with_receiver(site, classification, facts.files);
            facts
                .satisfiers
                .resolve_call_site_reported(&written)
                .resolved
        };
        let before = targets(today);
        let certain = |confidence| confidence == ResolutionConfidence::Exact;
        if before.iter().any(|hit| certain(hit.confidence)) {
            return None;
        }
        let after = targets(&new);
        let proven = match selector {
            GoLastSelector::Method => matches!(
                after.as_slice(),
                [one] if certain(one.confidence)
                    && files_cover_caller(facts, ctx.caller_file, &one.target.file)
            ),
            GoLastSelector::Interface => {
                after.iter().any(|hit| certain(hit.confidence))
                    && before
                        .iter()
                        .all(|old| after.iter().any(|hit| hit.target == old.target))
            }
        };
        proven.then_some(new)
    }
}
