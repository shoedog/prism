use super::*;

pub(super) fn is_registration(kind: &str) -> bool {
    matches!(kind, "callback_registration" | "framework_entry")
}

pub(super) fn registered_field(item: &EvidenceItem) -> Option<String> {
    item.why.iter().find_map(|reason| match reason {
        Reason::Resolution { field, .. } => field.clone(),
        _ => None,
    })
}

pub(super) fn call_verb(incoming: bool, registration: bool) -> &'static str {
    match (incoming, registration) {
        (true, true) => "registered by",
        (true, false) => "called by",
        (false, true) => "registers",
        (false, false) => "calls",
    }
}

pub(super) fn view_reasons(item: &EvidenceItem, profile: EvidenceProfile) -> Vec<ViewReason> {
    let mut reasons = Vec::new();
    if matches!(profile, EvidenceProfile::Audit) {
        reasons.extend(
            item.why.iter().enumerate().map(|(index, reason)| {
                registration_reason(reason, registration_after(item, index))
            }),
        );
    } else if let Some(first) = item.why.first() {
        reasons.push(registration_reason(first, registration_after(item, 0)));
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

fn registration_after(item: &EvidenceItem, index: usize) -> bool {
    matches!(item.why.get(index + 1), Some(Reason::Resolution { kind, .. }) if is_registration(kind))
}

pub(super) fn view_reason(reason: &Reason) -> ViewReason {
    registration_reason(reason, false)
}

fn registration_reason(reason: &Reason, registration: bool) -> ViewReason {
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
                label: format!(
                    "{} `{display_callee}` at line {call_site_line}",
                    call_verb(false, registration)
                ),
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
            label: format!(
                "{} `{caller}` at line {call_site_line}",
                call_verb(true, registration)
            ),
            detail: None,
            target: Some(caller.clone()),
            file: None,
            line: Some(*call_site_line),
        },
        Reason::Resolution { kind, .. } => ViewReason {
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
            through_state,
        }) => {
            let target = symbol_label(source);
            let (file, line) = symbol_file_line(source);
            ViewReason {
                kind: "reasoning".into(),
                label: format!(
                    "tainted by {target}{}",
                    prism::navigation::render::through_state_mark(*through_state)
                ),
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

pub(super) fn reason_label(item: &EvidenceItem, profile: EvidenceProfile) -> String {
    let Some(reason) = item.why.first() else {
        return "matched evidence".into();
    };
    let resolution_suffix = if !matches!(reason, Reason::Resolution { .. }) {
        item.why.iter().find_map(|entry| match entry {
            Reason::Resolution { kind, field } => {
                let field = field.as_ref().map(|field| format!(", field `{field}`"));
                Some(format!(" ({kind}){}", field.unwrap_or_default()))
            }
            _ => None,
        })
    } else {
        None
    };
    let registration = registration_after(item, 0);
    let mut base = if (profile == EvidenceProfile::Audit || registration)
        && matches!(reason, Reason::Calls { .. } | Reason::CalledBy { .. })
    {
        registration_reason(reason, registration).label
    } else {
        match reason {
            Reason::Calls {
                callee,
                call_site_line,
                qualifier,
            } => {
                let callee = match qualifier {
                    Some(qualifier) => format!("{qualifier}.{callee}"),
                    None => callee.clone(),
                };
                if matches!(profile, EvidenceProfile::Dependencies)
                    && trust_label(item) == "unresolved"
                {
                    format!("unresolved call `{callee}` at line {call_site_line}")
                } else {
                    format!("calls `{callee}` at line {call_site_line}")
                }
            }
            Reason::CalledBy {
                caller,
                call_site_line,
            } if matches!(profile, EvidenceProfile::Impact) => {
                format!("caller `{caller}` at call site line {call_site_line}")
            }
            Reason::CalledBy {
                caller,
                call_site_line,
            } => format!("called by `{caller}` at line {call_site_line}"),
            Reason::Resolution { kind, .. } => format!("resolution {kind}"),
            Reason::EnclosingFunction { function } => {
                format!("inside {}", symbol_label(function))
            }
            Reason::Containment { parent } => format!("contained by {}", symbol_label(parent)),
            Reason::ResolvedImport {
                module,
                target_file,
            } => format!("import `{module}` resolves to `{target_file}`"),
            Reason::UnresolvedImport { module } => format!("unresolved import `{module}`"),
            Reason::Reasoning(_) => view_reason(reason).label,
        }
    };
    if let Some(suffix) = resolution_suffix {
        base.push_str(&suffix);
    }
    match profile {
        EvidenceProfile::Audit => format!(
            "{base}; source={}; fallback={}",
            source_label(&item.source),
            item.fallback
        ),
        EvidenceProfile::EditContext => format!("edit locator; {base}"),
        _ => base,
    }
}

fn source_label(source: &Source) -> &'static str {
    match source {
        Source::PrismCpg => "prism_cpg",
        Source::HeuristicImport => "heuristic_import",
        Source::ExternalIndex { .. } => "external_index",
    }
}

pub(super) fn call_site_unit<'a>(kinds: impl Iterator<Item = &'a str>) -> &'static str {
    let mut calls = false;
    let mut registrations = false;
    for kind in kinds {
        if is_registration(kind) {
            registrations = true;
        } else {
            calls = true;
        }
    }
    match (calls, registrations) {
        (true, true) => "call and registration sites",
        (false, true) => "registrations",
        _ => "calls",
    }
}
