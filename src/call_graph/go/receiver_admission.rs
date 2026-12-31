//! A receiver type that no older reader found is published only with a proved target (#1257).

use super::element_value::names_interface;
use super::field_local::declared_values;
use super::method_result_receiver::files_cover_caller;
use super::receiver_declaration::typed;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use super::receiver_update::site_with_receiver;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::receiver_base::{GoLastSelector, GoLastSelectorSource};
use crate::resolution::go::settled_owner::GoSettledOwner;
use crate::resolution::{
    GoOwnerIdentity, ReceiverClassification, ReceiverRecovery, ResolutionConfidence, ResolvedCallee,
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

    /// The receiver `s.f` of a call `s.f.M()` as the interface that the struct type of the written
    /// field `f` embeds and that has the `M`: Go runs `s.f.I.M()`. It is published, so every reader
    /// of the site gives the answer that was proved here.
    pub(super) fn go_embedded_interface_receiver(
        &self,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> Option<ReceiverClassification> {
        let path = self.go_receiver_field_path(ctx, facts).ok()?;
        let owner = path.last()?;
        if !facts.names.import_facts.index.one_module(
            std::iter::once(crate::resolution::dir_of(ctx.caller_file))
                .chain(path.iter().map(|ty| ty.package_dir.as_str())),
        ) {
            return None;
        }
        let interface = self.go_supplying_interface(owner, &site.callee_name, ctx.caller_file)?;
        if ctx
            .parsed
            .go_local_type_shadows(&ctx.fn_node, &interface.name, ctx.call_start_byte)
        {
            return None;
        }
        let name = interface.name.clone();
        let new = typed(name, Some(interface.clone()), ReceiverRecovery::FieldTyped);
        let before = resolved_with(today, ctx, facts, site);
        let after = resolved_with(&new, ctx, facts, site);
        self.go_interface_answer_is_proved(interface, site, &before, &after)
            .then_some(new)
    }

    /// Whether `owner` is no interface, or `new` gives every body that a call on it can run: the
    /// methods of generic types are not among the implementers (#1370).
    pub(super) fn go_interface_has_all_bodies(
        &self,
        owner: &GoOwnerIdentity,
        today: &ReceiverClassification,
        new: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> bool {
        if !names_interface(facts, owner) {
            return true;
        }
        let before = resolved_with(today, ctx, facts, site);
        let after = resolved_with(new, ctx, facts, site);
        self.go_interface_answer_is_proved(owner, site, &before, &after)
    }

    /// The receiver of the site by the result that the function `NewBox` writes, when an older
    /// reader took the type `Box` from its name alone: it could not read the result, which
    /// belongs to a generic function or is an instance.
    ///
    /// Only here a certain target of today can change, because nothing proved it. The function has
    /// to be bound uniquely and its result to be proved; else the guess stays.
    pub(super) fn go_replaced_guess(
        &self,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
        var_local: bool,
    ) -> Option<ReceiverClassification> {
        is_guess(today, ctx, var_local).then_some(())?;
        let (owner, generic, _) = self.go_element_owner(ctx, facts, var_local)?;
        generic.then_some(())?;
        if self.go_is_generic(facts, &owner) {
            return self.admit_instance(&owner, today, ctx, facts, site);
        }
        self.admit_new_receiver(owner, ReceiverRecovery::FieldTyped, today, ctx, facts, site)
    }

    /// Whether the site has no certain target `today`, and with the receiver `new` the one that
    /// was proved. Another certain one, which only the name of a constructor gave, does not count.
    pub(super) fn answers_newly(
        &self,
        new: &ReceiverClassification,
        proved: &GoLastSelector,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> bool {
        let before = resolved_with(today, ctx, facts, site);
        let another = |hit: &ResolvedCallee<'_>| {
            matches!(proved, GoLastSelector::Method(method) if hit.target != method)
                && is_guess(today, ctx, true)
        };
        if before.iter().any(|hit| certain(hit) && !another(hit)) {
            return false;
        }
        let covers = |file: &str| files_cover_caller(facts, ctx.caller_file, file);
        answer_is_proved(
            proved,
            &before,
            &resolved_with(new, ctx, facts, site),
            covers,
        )
    }
}

/// The targets of the site with the receiver that `classification` would publish.
fn resolved_with<'a>(
    classification: &ReceiverClassification,
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'a>,
    site: &CallSite,
) -> Vec<ResolvedCallee<'a>> {
    let written = site_with_receiver(site, classification, Some((ctx.parsed, ctx.fn_node)));
    facts
        .satisfiers
        .resolve_call_site_reported(&written)
        .resolved
}

/// Whether the type that `today` recovered is only the name of a constructor: `Box` in
/// `b := NewBox(1)`.
fn is_guess(today: &ReceiverClassification, ctx: &GoReceiverCtx<'_>, var_local: bool) -> bool {
    let named = || {
        let recovered = today.recovered.as_ref()?;
        let kinds = [
            ReceiverRecovery::ConstructorLocal,
            ReceiverRecovery::VarDecl,
        ];
        kinds.contains(&recovered.recovery).then_some(())?;
        (ctx.receiver_expr.kind() == "identifier").then_some(())?;
        let at = ctx.binding_of(ctx.receiver_expr).decl?.start;
        let (_, 1, values) = declared_values(ctx.parsed, at, var_local)? else {
            return None;
        };
        let [value] = values[..] else {
            return None;
        };
        (value.kind() == "call_expression").then_some(())?;
        let function = ctx
            .parsed
            .node_text(&value.child_by_field_name("function")?);
        // `NewBox[int]` gives `Box` too.
        let name = function.split('[').next()?.trim().strip_prefix("New");
        (name == Some(recovered.static_type.as_str())).then_some(())
    };
    named().is_some()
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
