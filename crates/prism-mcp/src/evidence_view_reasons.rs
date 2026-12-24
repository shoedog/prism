use super::*;

pub(super) fn view_reasons(item: &EvidenceItem, profile: EvidenceProfile) -> Vec<ViewReason> {
    let mut reasons = Vec::new();
    if matches!(profile, EvidenceProfile::Audit) {
        reasons.extend(item.why.iter().map(view_reason));
    } else if let Some(first) = item.why.first() {
        reasons.push(view_reason(first));
        if !matches!(first, Reason::Resolution { .. }) {
            if let Some(resolution) = item
                .why
                .iter()
                .find(|reason| matches!(reason, Reason::Resolution { .. }))
            {
                reasons.push(view_reason(resolution));
            }
        }
    }
    if reasons.is_empty() {
        reasons.push(ViewReason {
            kind: "matched_evidence".into(),
            label: "matched evidence".into(),
            detail: None,
            target: None,
            file: None,
            line: None,
        });
    }
    reasons
}

pub(super) fn view_reason(reason: &Reason) -> ViewReason {
    match reason {
        Reason::Calls {
            callee,
            call_site_line,
            qualifier,
        } => {
            let display_callee = qualifier
                .as_ref()
                .map(|qualifier| format!("{qualifier}.{callee}"))
                .unwrap_or_else(|| callee.clone());
            ViewReason {
                kind: "calls".into(),
                label: format!("calls `{display_callee}` at line {call_site_line}"),
                detail: qualifier
                    .as_ref()
                    .map(|qualifier| format!("qualifier={qualifier}")),
                target: Some(callee.clone()),
                file: None,
                line: Some(*call_site_line),
            }
        }
        Reason::CalledBy {
            caller,
            call_site_line,
        } => ViewReason {
            kind: "called_by".into(),
            label: format!("called by `{caller}` at line {call_site_line}"),
            detail: None,
            target: Some(caller.clone()),
            file: None,
            line: Some(*call_site_line),
        },
        Reason::Resolution { kind } => ViewReason {
            kind: "resolution".into(),
            label: format!("resolution {kind}"),
            detail: Some(kind.clone()),
            target: None,
            file: None,
            line: None,
        },
        Reason::EnclosingFunction { function } => {
            let target = symbol_label(function);
            let (file, line) = symbol_file_line(function);
            ViewReason {
                kind: "enclosing_function".into(),
                label: format!("enclosing function {target}"),
                detail: None,
                target: Some(target),
                file: Some(file),
                line: Some(line),
            }
        }
        Reason::Containment { parent } => {
            let target = symbol_label(parent);
            let (file, line) = symbol_file_line(parent);
            ViewReason {
                kind: "containment".into(),
                label: format!("contained by {target}"),
                detail: None,
                target: Some(target),
                file: Some(file),
                line: Some(line),
            }
        }
        Reason::ResolvedImport {
            module,
            target_file,
        } => ViewReason {
            kind: "resolved_import".into(),
            label: format!("import `{module}` resolves to `{target_file}`"),
            detail: None,
            target: Some(module.clone()),
            file: Some(target_file.clone()),
            line: None,
        },
        Reason::UnresolvedImport { module } => ViewReason {
            kind: "unresolved_import".into(),
            label: format!("unresolved import `{module}`"),
            detail: None,
            target: Some(module.clone()),
            file: None,
            line: None,
        },
        Reason::Reasoning(ReasoningReason::TaintedBy {
            source,
            sanitizers_present_in_source_fn,
            path_proven,
        }) => {
            let target = symbol_label(source);
            let (file, line) = symbol_file_line(source);
            ViewReason {
                kind: "reasoning".into(),
                label: format!("tainted by {target}"),
                detail: Some(format!(
                    "path_proven={} sanitizers={}",
                    path_proven,
                    sanitizers_present_in_source_fn.len()
                )),
                target: Some(target),
                file: Some(file),
                line: Some(line),
            }
        }
    }
}
