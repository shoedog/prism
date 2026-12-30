//! Apply call-site admission and preserve the base return evidence.
use super::*;

impl CallGraph {
    pub(in crate::resolution) fn go_visible_s4_implementers_with_memo<'a>(
        &'a self,
        recv_ty: &str,
        proven_owner: Option<&GoOwnerIdentity>,
        interface_name: &str,
        method_name: &str,
        caller_file: &str,
        (include_promoted, memo): (bool, Option<&GoSatisfierMemo<'a>>),
    ) -> GoCallerScopedSatisfiers<'a> {
        let Some(receiver_owner) = self.go_receiver_owner(recv_ty, caller_file, proven_owner)
        else {
            return GoCallerScopedSatisfiers::default();
        };
        let interface_owner = GoOwnerIdentity {
            package_dir: receiver_owner.package_dir,
            package_clause: receiver_owner.package_clause,
            name: interface_name.to_string(),
        };
        self.go_caller_scoped_satisfiers(
            &interface_owner,
            method_name,
            caller_file,
            include_promoted,
            memo,
        )
    }

    pub(in crate::resolution) fn go_interface_dispatch_outcome<'a>(
        &'a self,
        recv_ty: &str,
        receiver_owner: Option<&GoOwnerIdentity>,
        interface_name: &str,
        site: &CallSite,
        memo: Option<&GoSatisfierMemo<'a>>,
        (asserted, mut evidence): (
            Option<&GoOwnerIdentity>,
            go::owner_partition::GoPartitionEvidence,
        ),
    ) -> ResolutionOutcome<'a> {
        let method_name = site.callee_name.as_str();
        let satisfiers = self.go_visible_s4_implementers_with_memo(
            recv_ty,
            receiver_owner,
            interface_name,
            method_name,
            &site.caller.file,
            (true, memo),
        );
        let GoCallerScopedSatisfiers {
            selection: visible,
            previous,
            direct,
            interface_selected,
            forwarded,
            withheld,
            ..
        } = satisfiers;
        if self.go_is_assertion_local(site) {
            return asserted
                .filter(|_| interface_selected)
                .and_then(|asserted| self.go_local_assertion_targets(site, asserted, memo))
                .map_or_else(
                    || ResolutionOutcome::dropped(DropReason::ExternalReceiver),
                    |targets| {
                        ResolutionOutcome::hit_with_telemetry(
                            targets,
                            ResolutionTelemetry::with_go_owner_partition(evidence, 0),
                        )
                    },
                );
        }
        evidence.merge(visible.evidence);
        let telemetry = |affected_edges| ResolutionTelemetry {
            go_interface_forwarding_withheld: withheld,
            ..ResolutionTelemetry::with_go_owner_partition(evidence, affected_edges)
        };
        if evidence.uncertain || evidence.conflict {
            return ResolutionOutcome::dropped_with_telemetry(
                DropReason::ExternalReceiver,
                telemetry(1),
            );
        }
        let mut kept =
            self.go_admitted_implementers(site, asserted, visible.value.unwrap_or_default(), memo);
        let base = (!forwarded.is_empty()).then(|| kept.clone());
        self.go_add_forwarded_bodies(site, asserted, &mut kept, &forwarded, memo);
        let base = base.filter(|base| kept.len() != base.len());
        if kept.is_empty() {
            ResolutionOutcome::dropped_with_telemetry(DropReason::ExternalReceiver, telemetry(0))
        } else {
            let affected_edges = kept.len();
            let mut outcome = ResolutionOutcome::hit_with_telemetry(
                exact(kept, ResolutionKind::InterfaceDispatch),
                telemetry(affected_edges),
            );
            if let Some(only) = base.as_deref().and_then(single_body) {
                outcome.preserved_returns.ordinary = Some(only);
            } else if base.as_ref().map_or(affected_edges, Vec::len) > 1 {
                let mut previous = self.go_admitted_implementers(site, asserted, previous, memo);
                if asserted.is_none() && previous.len() != 1 {
                    // The embedded-interface routes also kept a sole direct supplier.
                    previous = self.go_admitted_implementers(site, asserted, direct, memo);
                }
                preserve_previous_target(&mut outcome, &previous, base.as_deref());
            }
            outcome.preserved_returns.unforwarded = base;
            outcome
        }
    }

    #[cfg(test)]
    pub(crate) fn go_proven_interface_consult<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        method_name: &str,
        caller_file: &str,
        arg_count: Option<usize>,
        arg_spread: bool,
    ) -> GoProvenInterfaceConsult<'a> {
        let satisfiers =
            self.go_caller_scoped_satisfiers(owner, method_name, caller_file, true, None);
        self.go_finish_proven_interface_consult(satisfiers, arg_count, arg_spread)
    }

    pub(in crate::resolution) fn go_finish_proven_interface_consult<'a>(
        &'a self,
        satisfiers: GoCallerScopedSatisfiers<'a>,
        arg_count: Option<usize>,
        arg_spread: bool,
    ) -> GoProvenInterfaceConsult<'a> {
        let GoCallerScopedSatisfiers {
            interface_selected,
            mut selection,
            promoted,
            ..
        } = satisfiers;
        let all_satisfiers = selection.value.as_ref().map_or(0, Vec::len);
        if let Some(targets) = selection.value.as_mut() {
            targets.retain(|target| {
                arity_admits(arg_count, arg_spread, self.method_arity.get(*target))
            });
        }
        let final_satisfiers = selection.value.as_ref().map_or(0, Vec::len);
        let route = if !interface_selected {
            GoProvenInterfaceRoute::InvalidDrop
        } else if all_satisfiers == 0 {
            GoProvenInterfaceRoute::WalkDrop
        } else if final_satisfiers == 0 {
            GoProvenInterfaceRoute::ArityDrop
        } else {
            GoProvenInterfaceRoute::Hit
        };
        GoProvenInterfaceConsult {
            route,
            selection,
            all_satisfiers,
            final_satisfiers,
            promoted,
        }
    }

    pub(crate) fn go_proven_interface_outcome<'a>(
        &'a self,
        site: &CallSite,
        owner: &GoOwnerIdentity,
    ) -> (GoProvenInterfaceConsult<'a>, ResolutionOutcome<'a>) {
        self.go_proven_interface_outcome_with_memo(site, owner, None)
    }

    pub(in crate::resolution) fn go_proven_interface_outcome_with_memo<'a>(
        &'a self,
        site: &CallSite,
        owner: &GoOwnerIdentity,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> (GoProvenInterfaceConsult<'a>, ResolutionOutcome<'a>) {
        let mut satisfiers = self.go_caller_scoped_satisfiers(
            owner,
            &site.callee_name,
            &site.caller.file,
            true,
            memo,
        );
        let mut previous = std::mem::take(&mut satisfiers.previous);
        let withheld = satisfiers.withheld;
        let admits = |target: &&FunctionId| {
            arity_admits(
                site.arg_count,
                site.arg_spread,
                self.method_arity.get(*target),
            )
        };
        let mut base = None;
        if let Some(targets) = &mut satisfiers.selection.value {
            if !satisfiers.forwarded.is_empty() {
                let mut before = targets.clone();
                before.retain(admits);
                self.go_add_forwarded_bodies(
                    site,
                    Some(owner),
                    targets,
                    &satisfiers.forwarded,
                    memo,
                );
                if targets.iter().filter(|target| admits(target)).count() != before.len() {
                    base = Some(before);
                }
            }
        }
        let consult =
            self.go_finish_proven_interface_consult(satisfiers, site.arg_count, site.arg_spread);
        let targets = consult.selection.value.clone().unwrap_or_default();
        let mut outcome = if targets.is_empty() {
            self.func_value_field_or_external_drop(
                site.receiver_type.as_deref().unwrap_or_default(),
                Some(owner),
                &site.callee_name,
                &site.caller.file,
            )
        } else {
            let mut outcome =
                ResolutionOutcome::hit(exact(targets, ResolutionKind::InterfaceDispatch));
            if let Some(only) = base.as_deref().and_then(single_body) {
                outcome.preserved_returns.ordinary = Some(only);
            } else if base.as_ref().map_or(outcome.resolved.len(), Vec::len) > 1 {
                previous.retain(admits);
                preserve_previous_target(&mut outcome, &previous, base.as_deref());
            }
            outcome.preserved_returns.unforwarded = base;
            outcome
        };
        outcome.telemetry.go_interface_forwarding_withheld = withheld;
        (consult, outcome)
    }
}

fn single_body<'a>(pool: &[&'a FunctionId]) -> Option<&'a FunctionId> {
    match pool {
        [only] => Some(*only),
        _ => None,
    }
}

fn preserve_previous_target<'a>(
    outcome: &mut ResolutionOutcome<'a>,
    previous: &[&'a FunctionId],
    base: Option<&[&FunctionId]>,
) {
    if let Some(only) = single_body(previous) {
        if base.map_or_else(
            || outcome.resolved.iter().any(|entry| entry.target == only),
            |base| base.contains(&only),
        ) {
            outcome.preserved_returns.ordinary = Some(only);
        }
    }
}
