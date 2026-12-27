//! The type of a Go receiver name from the one declaration it denotes at the call (#1088).
//!
//! The lexical binder (`binding_at`) names the declaration; its byte is stored with the call's
//! import facts. A declaration that writes no readable type gives none: another declaration of
//! the same name is never asked.

use super::import_sites::GoSiteBinding;
use super::receiver_index::{
    screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts, GoReceiverPrereqOrigin,
};
use super::receiver_index_visibility::{
    resolve_go_return_type_call, unique_visible_package_var_type,
};
use super::receiver_results::resolve_positional_result;
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::{go_ignores, GoPartitionEvidence};
use crate::resolution::{
    dir_of, owner_key, peel_type, resolve_go_receiver_owner_identity, ReceiverClassification,
    ReceiverRecovery, RecoveredReceiver,
};

pub(super) type GoClassified = (
    ReceiverClassification,
    GoPartitionEvidence,
    GoReceiverPrereqOrigin,
);

pub(super) fn typed(
    static_type: String,
    owner_identity: Option<crate::resolution::GoOwnerIdentity>,
    recovery: ReceiverRecovery,
) -> ReceiverClassification {
    ReceiverClassification {
        recovered: Some(RecoveredReceiver {
            static_type,
            owner_identity,
            recovery,
            go_field_target: None,
        }),
        materialized: true,
        proof_shadowed: false,
    }
}

/// A type is there and could not be read: no later rung may guess it.
fn unread() -> ReceiverClassification {
    ReceiverClassification {
        recovered: None,
        materialized: true,
        proof_shadowed: false,
    }
}

/// `None`: the binder has no answer for this call (a file with a syntax error, a graph without
/// import facts), so the caller falls back to the scan of the function.
pub(super) fn classify_declared_receiver(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
) -> Option<GoClassified> {
    Some(
        match facts.names.receiver_binding(ctx.caller_file, ctx.span())? {
            GoSiteBinding::Local(_, Some(at)) => classify_local(ctx, facts, var_local, *at),
            GoSiteBinding::Local(_, None) => GoClassified::default(),
            _ => classify_package_var(ctx, facts, var_local).unwrap_or_default(),
        },
    )
}

fn classify_local(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
    at: usize,
) -> GoClassified {
    let declared = ctx.parsed.go_declared_local(at);
    let written = declared
        .written
        .filter(|(_, how)| var_local || *how != ReceiverRecovery::VarDecl)
        .map(|(ty, how)| (owner_key(&peel_type(&ty)), how));
    if let Some((ty, _)) = written.as_ref().filter(|_| declared.assertion) {
        return (
            typed(ty.clone(), None, ReceiverRecovery::TypeAssertion),
            Default::default(),
            GoReceiverPrereqOrigin::AssertionDeclaration(at),
        );
    }
    // No type: the rungs for an untyped receiver follow.
    let open = |evidence| {
        let none = ReceiverClassification::default();
        (none, evidence, GoReceiverPrereqOrigin::CallerFile)
    };
    let mut evidence = GoPartitionEvidence::default();
    let mut legacy_result_read = false;
    if let Some(call) = &declared.call {
        if facts.names.callee_is_local(call, ctx.caller_file) {
            return open(evidence);
        }
        let selection =
            resolve_go_return_type_call(call, ctx.caller_file, facts.return_types, facts.names);
        evidence = selection.evidence;
        if let Some(owner) = selection.value {
            legacy_result_read = true;
            // `NewX()` names X by its spelling alone; the declared result decides.
            let spelled = written.as_ref().and_then(|(ty, _)| {
                resolve_go_receiver_owner_identity(ty, ctx.caller_file, facts.names)
            });
            if spelled.as_ref() != Some(&owner) {
                return (
                    typed(
                        owner.name.clone(),
                        Some(owner),
                        ReceiverRecovery::ReturnTyped,
                    ),
                    evidence,
                    GoReceiverPrereqOrigin::CarriedOwner,
                );
            }
        }
    }
    // A constructor spelling has a proved owner only when the short declaration's
    // callee names a function.
    let origin = match &declared.call {
        Some(call)
            if written.is_some()
                && !facts.names.declares_function(&call.callee, ctx.caller_file) =>
        {
            GoReceiverPrereqOrigin::CarriedOwner
        }
        _ => GoReceiverPrereqOrigin::CallerFile,
    };
    if !legacy_result_read && !evidence.conflict {
        let legacy_spelling = written
            .as_ref()
            .filter(|_| !evidence.uncertain && origin == GoReceiverPrereqOrigin::CallerFile);
        if let Some((owner, evidence)) =
            resolve_positional_result(ctx, facts, at, var_local, legacy_spelling)
        {
            return (
                typed(
                    owner.name.clone(),
                    Some(owner),
                    ReceiverRecovery::ReturnTyped,
                ),
                evidence,
                GoReceiverPrereqOrigin::CarriedOwner,
            );
        }
    }
    if !legacy_result_read && (evidence.conflict || evidence.uncertain) {
        // Keep the original fallback when the declaration also supplies no positional type.
        let (_, bindings) = ctx.parsed.receiver_type_in_fn(
            &ctx.fn_node,
            ctx.qualifier,
            ctx.call_line,
            ctx.call_start_byte,
            var_local,
        );
        if bindings > 1 {
            return open(evidence);
        }
        return (unread(), evidence, GoReceiverPrereqOrigin::CallerFile);
    }
    let Some((ty, how)) = written else {
        return open(evidence);
    };
    if declared.clause {
        return classify_clause(ctx, facts, typed(ty, None, how)).unwrap_or(open(evidence));
    }
    (typed(ty, None, how), evidence, origin)
}

/// The type that a type-switch clause lists, when the repository declares it by that name as a
/// struct or a defined type over a concrete one. `None` for every other one: an interface has
/// implementers that the operand can never hold, and what an alias names is not proved here.
fn classify_clause(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    listed: ReceiverClassification,
) -> Option<GoClassified> {
    let origin = GoReceiverPrereqOrigin::Clause;
    let (listed, evidence, drop) = screen_go_receiver_prerequisites(ctx, listed, origin, facts);
    let owner = listed.recovered.as_ref()?.owner_identity.as_ref()?;
    let concrete = matches!(
        facts.declaration_kinds.get(owner)?.kind,
        GoDeclarationKind::Struct { .. } | GoDeclarationKind::DefinedNonInterface { .. }
    );
    (concrete && drop.is_none()).then_some((listed, evidence, origin))
}

/// The package-level `var` of the name; `None` when the package declares none.
pub(super) fn classify_package_var(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
) -> Option<GoClassified> {
    // The package-level form of the `var` recovery `var_local` gates in a function.
    if !var_local {
        return None;
    }
    let key = (
        dir_of(ctx.caller_file).to_string(),
        ctx.qualifier.to_string(),
    );
    let entries = facts.package_vars.get(&key).filter(|entries| {
        entries
            .iter()
            .any(|entry| !go_ignores(ctx.caller_file, &entry.defining_file))
    })?;
    let selection = unique_visible_package_var_type(ctx.caller_file, entries, facts.names);
    Some(match selection.value {
        None => (
            unread(),
            selection.evidence,
            GoReceiverPrereqOrigin::CrossFileUncarried,
        ),
        Some(resolved) if !resolved.usable_for_receiver(facts) => GoClassified::default(),
        Some(resolved) => (
            typed(
                owner_key(&peel_type(&resolved.raw_type)),
                Some(resolved.owner),
                if resolved.from_assertion {
                    ReceiverRecovery::TypeAssertion
                } else {
                    ReceiverRecovery::VarDecl
                },
            ),
            selection.evidence,
            GoReceiverPrereqOrigin::CarriedOwner,
        ),
    })
}
