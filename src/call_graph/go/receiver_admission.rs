//! A receiver type that no older reader found is published only with a proved target (#1257).

use super::method_result_receiver::files_cover_caller;
use super::receiver_declaration::typed;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use super::receiver_update::site_with_receiver;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::receiver_base::{GoLastSelector, GoLastSelectorSource};
use crate::resolution::go::settled_owner::GoSettledOwner;
use crate::resolution::{
    ReceiverClassification, ReceiverRecovery, ResolutionConfidence, ResolvedCallee,
};

#[cfg(test)]
#[path = "receiver_admission_tests.rs"]
mod tests;

impl CallGraph {
    /// The receiver of the type `owner` for the site, published as `recovery`, or `None` when
    /// the site keeps `today`.
    ///
    /// Both are resolved in the caller's file, with the site as each would publish it. The new
    /// type is taken only when its last selector is proved, today's call has no certain target,
    /// and the new one has: for a method, the proved declaration alone, in a file that every
    /// build of the caller compiles; for an interface, every target of today among the new
    /// ones. So a certain target cannot change, and a right possible one cannot be lost.
    pub(crate) fn admit_new_receiver(
        &self,
        owner: GoSettledOwner,
        recovery: ReceiverRecovery,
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
        let new = typed(named.name.clone(), Some(named.clone()), recovery);
        self.answers_newly(&new, &selector, today, ctx, facts, site)
            .then_some(new)
    }

    /// Whether the site has no certain target `today`, and with the receiver `new` the one that
    /// was proved.
    pub(super) fn answers_newly(
        &self,
        new: &ReceiverClassification,
        proved: &GoLastSelector,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> bool {
        let targets = |classification: &ReceiverClassification| {
            let written = site_with_receiver(site, classification, Some((ctx.parsed, ctx.fn_node)));
            facts
                .satisfiers
                .resolve_call_site_reported(&written)
                .resolved
        };
        let before = targets(today);
        if before.iter().any(|hit| certain(hit)) {
            return false;
        }
        let covers = |file: &str| files_cover_caller(facts, ctx.caller_file, file);
        answer_is_proved(proved, &before, &targets(new), covers)
    }
}

fn certain(hit: &ResolvedCallee<'_>) -> bool {
    hit.confidence == ResolutionConfidence::Exact
}

/// Whether `after`, what the new type resolves to, is what was proved and keeps every target
/// that may be right among `before`, which holds no certain one.
fn answer_is_proved(
    selector: &GoLastSelector,
    before: &[ResolvedCallee<'_>],
    after: &[ResolvedCallee<'_>],
    covers_caller: impl Fn(&str) -> bool,
) -> bool {
    match selector {
        // Both found one target is not enough: the published receiver can take another route.
        GoLastSelector::Method(proved) => matches!(
            after,
            [one] if certain(one) && one.target == proved && covers_caller(&one.target.file)
        ),
        GoLastSelector::Interface => {
            after.iter().any(certain)
                && before
                    .iter()
                    .all(|old| after.iter().any(|hit| hit.target == old.target))
        }
    }
}
