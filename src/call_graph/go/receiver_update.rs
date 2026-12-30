//! What the post-merge receiver pass writes to one call site.

use super::method_results::{recover_method_result, settled_method_result};
use super::method_values::GoMethodValue;
use super::receiver_index::{
    classify_go_receiver_expanded_with_partition, screen_go_receiver_prerequisites, GoReceiverCtx,
    GoReceiverFacts, GoReceiverPrereqDrop, GoReceiverPrereqOrigin,
};
use super::registrations::RegistrationRecord;
use crate::ast::go_receiver_walk::Session;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::languages::Language;
use crate::resolution::go::concrete_receiver::{GoConcreteReceiverRoute, GoDeclarationKind};
use crate::resolution::go::owner_partition::{self, GoPartitionEvidence};
use crate::resolution::go::receiver_base::GoReceiverBase;
use crate::resolution::{
    GoFieldTarget, GoOwnerIdentity, ReceiverClassification, ReceiverClassifier, ReceiverRecovery,
    ReceiverRecoveryConfig, ResolutionConfidence,
};
use std::collections::{BTreeMap, BTreeSet};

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
        if let Some(element) = self.go_collection_receiver(ctx, facts, site, var_local) {
            return Some((element, Default::default(), None));
        }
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
        if withheld == Some(GoReceiverPrereqDrop::ReceiverBase("receiver_base_method")) {
            if let Some(of_interface) =
                self.go_embedded_interface_receiver(&classification, ctx, facts, site)
            {
                return Some((of_interface, Default::default(), None));
            }
        }
        if matches!(origin, GoReceiverPrereqOrigin::AssertionDeclaration(_)) {
            let Some(owner) = classification
                .recovered
                .as_ref()
                .and_then(|r| r.owner_identity.as_ref())
            else {
                return Some(Default::default());
            };
            if facts.declaration_kinds.get(owner).is_some_and(|entry| {
                matches!(
                    entry.kind,
                    GoDeclarationKind::Interface { .. }
                        | GoDeclarationKind::AliasToInterface { .. }
                )
            }) && facts
                .satisfiers
                .graph()
                .go_assertion_operand(site, Some(&facts.satisfiers))
                .is_none()
            {
                return Some(Default::default());
            }
        }
        // A clause of a type that does not declare the method itself, once, says no more than a
        // name without a type.
        if origin == GoReceiverPrereqOrigin::Clause
            && !self.declares_method(&classification, site, ctx)
        {
            return Some(Default::default());
        }
        let same_scope_reuse = ctx.reuses_unread_local(facts);
        if !same_scope_reuse && classification.recovered.is_none() && !classification.proof_shadowed
        {
            if let Some((recovered, method_evidence)) =
                recover_method_result(ctx, facts, var_local, &site.callee_name)
            {
                // A partial build can retain the receiver written by the last
                // pass. Resolve the fallback this pass would actually write.
                let mut baseline = site.clone();
                baseline.receiver_type = None;
                baseline.receiver_owner_identity = None;
                baseline.receiver_recovery = None;
                baseline.receiver_outcome = None;
                baseline.receiver_local_type_shadowed = classification.proof_shadowed;
                baseline.receiver_materialized = classification.materialized;
                baseline.receiver_newly_recovered = false;
                if !facts
                    .satisfiers
                    .resolve_call_site_reported(&baseline)
                    .resolved
                    .iter()
                    .any(|edge| edge.confidence == ResolutionConfidence::Exact)
                {
                    return Some((recovered, method_evidence, None));
                }
            }
            let admit = |owner, recovery| {
                self.admit_new_receiver(owner, recovery, &classification, ctx, facts, site)
            };
            let field = |owner| admit(owner, ReceiverRecovery::FieldTyped);
            if let Some(admitted) = self
                .go_field_local_owner(ctx, facts, var_local)
                .and_then(field)
                .or_else(|| {
                    self.go_promoted_field_owner(ctx, facts, var_local)
                        .and_then(field)
                })
            {
                return Some((admitted, Default::default(), None));
            }
            // The result of a method, promoted ones included; last, what an element or any result
            // gives.
            if let Some(admitted) = settled_method_result(ctx, facts, var_local)
                .and_then(|owner| admit(owner, ReceiverRecovery::ReturnTyped))
                .or_else(|| {
                    let (owner, _, written_only) = self.go_element_owner(ctx, facts, var_local)?;
                    if self.go_is_generic(facts, &owner) {
                        return self.admit_instance(&owner, &classification, ctx, facts, site);
                    }
                    let interface = written_only.then(|| owner.owner().clone());
                    field(owner).filter(|new| {
                        interface.is_none_or(|owner| {
                            self.go_interface_has_all_bodies(
                                &owner,
                                &classification,
                                new,
                                ctx,
                                facts,
                                site,
                            )
                        })
                    })
                })
            {
                return Some((admitted, Default::default(), None));
            }
            // A written field of the name of a type switch, in a clause of one concrete type.
            if let Some(admitted) = self
                .go_clause_field_owner(ctx, facts, site)
                .filter(|_| prereq_drop.is_none() && withheld.is_none())
                .and_then(field)
            {
                return Some((admitted, Default::default(), None));
            }
        }
        if !same_scope_reuse && !classification.proof_shadowed {
            if let Some(replaced) =
                self.go_replaced_guess(&classification, ctx, facts, site, var_local)
            {
                return Some((replaced, Default::default(), None));
            }
        }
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

    /// Whether the recovered type itself declares the method, and once.
    fn declares_method(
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
            matches!(
                route,
                GoConcreteReceiverRoute::ConcreteDirect { owner, .. }
                    if self.one_visible_method(&owner, &site.callee_name, ctx.caller_file)
            )
        })
    }
}

/// What the receiver pass writes to one call site: the caller, the site as it was, and the new
/// classification with what is counted about it.
pub(crate) type GoReceiverUpdate = (
    FunctionId,
    CallSite,
    ReceiverClassification,
    GoPartitionEvidence,
    Option<GoReceiverPrereqDrop>,
);

/// What the pass reads for every call and every method value.
pub(super) struct ReceiverPass<'a, 'f> {
    pub(super) facts: &'a GoReceiverFacts<'f>,
    pub(super) classifier: &'a dyn ReceiverClassifier,
    pub(super) var_local: bool,
}

impl CallGraph {
    pub(in crate::call_graph) fn rematerialize_go_receiver_keys(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        config: &ReceiverRecoveryConfig,
        field_targets: &BTreeMap<(GoOwnerIdentity, String), GoFieldTarget>,
    ) {
        self.go_import_facts.asserted = {
            let facts = self.go_receiver_facts(field_targets, files);
            self.go_asserted_operands(files, &facts, config)
        };
        let values = std::mem::take(&mut self.go_method_values);
        let (updates, rows) = {
            let (values, mut overlay) = self.bind_go_method_values(files, &values);
            let classifier = config.classifier();
            let pass = |facts| ReceiverPass {
                facts,
                classifier: classifier.as_ref(),
                var_local: config.var_local,
            };
            let call_facts = self.go_receiver_facts(field_targets, files);
            let value_facts = if values.is_empty() {
                None
            } else {
                let mut facts = self.go_receiver_facts(field_targets, files);
                facts.names.value_files = Some(&overlay.files);
                let assertion_pass = ReceiverPass {
                    facts: &facts,
                    classifier: classifier.as_ref(),
                    var_local: config.var_local,
                };
                overlay.asserted = self.go_method_value_assertions(&assertion_pass, &values);
                facts.satisfiers.method_values = Some(&overlay);
                Some(facts)
            };
            self.compute_go_receiver_updates(
                &pass(&call_facts),
                value_facts.as_ref().map(pass),
                &values,
            )
        };
        self.go_registrations.extend(rows);
        self.apply_go_receiver_updates(files, updates);
    }

    /// Parallel per-caller recompute, mirroring compute_rust_receiver_updates in calls order. The
    /// method values of a caller are read with it, because its walk serves both.
    fn compute_go_receiver_updates(
        &self,
        pass: &ReceiverPass<'_, '_>,
        value_pass: Option<ReceiverPass<'_, '_>>,
        values: &[&GoMethodValue],
    ) -> (Vec<GoReceiverUpdate>, Vec<RegistrationRecord>) {
        use rayon::prelude::*;

        let mut by_caller: BTreeMap<&FunctionId, Vec<&GoMethodValue>> = BTreeMap::new();
        for value in values {
            by_caller.entry(&value.enclosing).or_default().push(value);
        }
        let ordered: Vec<_> = self
            .calls
            .iter()
            .map(|(caller, sites)| (caller, sites, by_caller.remove(caller).unwrap_or_default()))
            .collect();
        let (updates, rows): (Vec<Vec<_>>, Vec<Vec<_>>) = crate::build_pool::per_item(&ordered)
            .map(|(caller, sites, values)| {
                self.go_receiver_updates_for_caller(
                    caller,
                    sites,
                    pass,
                    value_pass.as_ref(),
                    values,
                )
            })
            .unzip();
        let rest: Vec<_> = by_caller.into_values().collect();
        let of_no_caller: Vec<Vec<_>> = value_pass.as_ref().map_or_else(Vec::new, |pass| {
            crate::build_pool::per_item(&rest)
                .map(|values| self.go_method_value_rows(pass, values, None))
                .collect()
        });
        let rows = rows.into_iter().chain(of_no_caller).flatten().collect();
        (updates.into_iter().flatten().collect(), rows)
    }

    fn go_receiver_updates_for_caller(
        &self,
        caller: &FunctionId,
        sites: &BTreeSet<CallSite>,
        pass: &ReceiverPass<'_, '_>,
        value_pass: Option<&ReceiverPass<'_, '_>>,
        values: &[&GoMethodValue],
    ) -> (Vec<GoReceiverUpdate>, Vec<RegistrationRecord>) {
        let facts = pass.facts;
        let mut out = Vec::new();
        let Some(parsed) = facts.files.get(&caller.file) else {
            return (out, Vec::new());
        };
        if parsed.language != Language::Go {
            return (out, Vec::new());
        }
        let Some(fn_node) = crate::anon_owner::node_for_id(parsed, caller) else {
            return (out, Vec::new());
        };
        let _go_walk = Session::new(parsed, fn_node);
        let all_lines: BTreeSet<usize> = (caller.start_line..=caller.end_line).collect();
        let macro_shadow: BTreeSet<String> = BTreeSet::new(); // Go has no macro-arg extraction.
        let (ast_calls, _facts) = parsed.function_calls_with_qualifier_and_spans_on_lines(
            &fn_node,
            &all_lines,
            &macro_shadow,
        );
        let recv_var = parsed
            .language
            .go_receiver_var(&fn_node)
            .map(|n| parsed.node_text(&n).to_string());
        let file_imports = facts.names.imports.get(&caller.file);
        let names = super::binding_memo::NameMemo::new(parsed);
        for site in sites {
            let Some(qualifier) = site.qualifier.as_deref() else {
                continue; // unqualified call -- nothing to retype.
            };
            let Some(meta) = ast_calls.iter().find(|meta| {
                meta.callee_name == site.callee_name
                    && meta.start_byte == site.start_byte
                    && meta.end_byte == site.end_byte
            }) else {
                continue;
            };
            let Some(receiver_expr) = meta.receiver_node else {
                continue;
            };
            let ctx = GoReceiverCtx {
                parsed,
                fn_node,
                qualifier,
                receiver_expr,
                call_line: meta.line,
                call_start_byte: meta.start_byte,
                call_end_byte: meta.end_byte,
                recv_var: recv_var.as_deref(),
                file_imports,
                caller_file: &caller.file,
                names: Some(&names),
            };
            if let Some((classification, evidence, drop)) =
                self.go_receiver_update(&ctx, pass.classifier, facts, site, pass.var_local)
            {
                out.push((caller.clone(), site.clone(), classification, evidence, drop));
            }
        }
        let rows = value_pass.map_or_else(Vec::new, |pass| {
            self.go_method_value_rows(pass, values, Some((fn_node, &names)))
        });
        (out, rows)
    }

    /// Write the updates of the receiver pass, in which those of one caller stand together.
    pub(crate) fn apply_go_receiver_updates(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        updates: Vec<GoReceiverUpdate>,
    ) {
        // Each update asks for the types that its caller declares: walk the function once.
        let mut walked = None;
        for (caller, old_site, classification, evidence, prereq_drop) in updates {
            if walked.as_ref().is_none_or(|(of, _, _)| *of != caller) {
                let scope = files.get(&caller.file).and_then(|parsed| {
                    let function = crate::anon_owner::node_for_id(parsed, &caller)?;
                    Some((parsed, function))
                });
                let session = scope.and_then(|(parsed, node)| Session::new(parsed, node));
                walked = Some((caller.clone(), scope, session));
            }
            if let Some(reason) = prereq_drop {
                *self
                    .go_receiver_prereq_drops
                    .entry(reason.as_str().to_string())
                    .or_default() += 1;
            }
            let mut site_telemetry = owner_partition::GoOwnerPartitionTelemetry::default();
            site_telemetry.observe(evidence, 1);
            self.go_owner_identity_partition.merge(site_telemetry);
            if site_telemetry.affected_sites() > 0 {
                self.go_owner_identity_partition_sites
                    .insert(owner_partition::site_key(&old_site), site_telemetry);
            }
            let scope = walked.as_ref().and_then(|(_, scope, _)| *scope);
            let updated = site_with_receiver(&old_site, &classification, scope);
            if updated == old_site {
                continue; // no change -- skip the take/insert churn.
            }
            if let Some(sites) = self.calls.get_mut(&caller) {
                if sites.take(&old_site).is_some() {
                    sites.insert(updated.clone());
                }
            }
            if let Some(sites) = self.callers.get_mut(&old_site.callee_name) {
                for site in sites {
                    if site.caller == old_site.caller && site.cmp_key() == old_site.cmp_key() {
                        site.receiver_type = updated.receiver_type.clone();
                        site.receiver_owner_identity = updated.receiver_owner_identity.clone();
                        site.receiver_local_type_shadowed = updated.receiver_local_type_shadowed;
                        site.receiver_recovery = updated.receiver_recovery;
                        site.receiver_outcome = updated.receiver_outcome.clone();
                        site.receiver_materialized = updated.receiver_materialized;
                        site.receiver_newly_recovered = updated.receiver_newly_recovered;
                    }
                }
            }
        }
    }
}

/// The site as the receiver pass writes `classification` to it.
pub(crate) fn site_with_receiver(
    old: &CallSite,
    classification: &ReceiverClassification,
    scope: Option<(&ParsedFile, tree_sitter::Node<'_>)>,
) -> CallSite {
    let mut updated = old.clone();
    updated.receiver_type = classification
        .recovered
        .as_ref()
        .map(|r| r.static_type.clone());
    updated.receiver_owner_identity = classification
        .recovered
        .as_ref()
        .and_then(|r| r.owner_identity.clone());
    updated.receiver_local_type_shadowed = receiver_type_shadowed(classification, scope, old);
    updated.receiver_recovery = classification.recovered.as_ref().map(|r| r.recovery);
    updated.receiver_outcome = classification
        .recovered
        .as_ref()
        .and_then(|r| r.go_field_target.as_ref())
        .map(crate::resolution::go_field_target_outcome);
    updated.receiver_materialized = classification.materialized;
    let function_literal_parameter_recovery = classification.recovered.is_some()
        && old.qualifier.as_deref().is_some_and(|receiver| {
            scope.is_some_and(|(parsed, node)| {
                parsed.go_func_literal_parameter_binds_receiver(&node, receiver, old.start_byte)
            })
        });
    updated.receiver_newly_recovered =
        old.receiver_newly_recovered || function_literal_parameter_recovery;
    updated
}

fn receiver_type_shadowed(
    classification: &ReceiverClassification,
    scope: Option<(&ParsedFile, tree_sitter::Node<'_>)>,
    site: &CallSite,
) -> bool {
    classification.proof_shadowed
        || classification.recovered.as_ref().is_some_and(|recovered| {
            // Assertion and element types were bound where they are written, so
            // a caller-scope declaration of the same spelling does not shadow them.
            !matches!(
                recovered.recovery,
                crate::resolution::ReceiverRecovery::TypeAssertion
                    | crate::resolution::ReceiverRecovery::SliceElem
            ) && scope.is_some_and(|(parsed, node)| {
                parsed.go_local_type_shadows(&node, &recovered.static_type, site.start_byte)
            })
        })
}
