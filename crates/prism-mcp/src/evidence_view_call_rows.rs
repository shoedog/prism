use super::*;
use prism::navigation::onboarding::inline_code;
use std::fmt::Write;

#[derive(Default)]
struct Sites<'a> {
    spans: BTreeSet<(&'a str, usize, usize, usize)>,
    by_caller: BTreeMap<String, BTreeMap<usize, Line<'a>>>,
}

#[derive(Default)]
struct Line<'a> {
    count: usize,
    snippets: BTreeSet<&'a str>,
}

pub(super) fn render(out: &mut String, view: &EvidenceView, callers: bool, depth: usize) {
    let mut files = BTreeMap::<_, Vec<_>>::new();
    for item in view
        .items
        .iter()
        .chain(view.groups.iter().flat_map(|group| &group.items))
    {
        files
            .entry(item.location.file.as_str())
            .or_default()
            .push(item);
    }
    if files.is_empty() {
        return;
    }
    out.push_str("Rows without a note: exact static resolution.\n");
    let mixed_roles = view.summary.production > 0 && view.summary.test > 0;
    for (file, items) in files {
        let role = if mixed_roles {
            format!(" ({})", items[0].code.role)
        } else {
            String::new()
        };
        writeln!(out, "\n## {file}{role}").unwrap();
        if callers {
            render_callers(out, file, items, depth);
        } else {
            render_callees(out, file, items, depth);
        }
    }
}

fn render_callers(out: &mut String, file: &str, mut items: Vec<&ViewItem>, depth: usize) {
    items.sort_by_key(|item| call_reason(item).and_then(|reason| reason.line));
    for item in items {
        let Some(reason) = call_reason(item) else {
            continue;
        };
        let line = reason.line.unwrap_or(item.location.start_line);
        let name = reason.target.as_deref().unwrap_or("module-level");
        let name = if details::is_module_caller(name) {
            "module-level"
        } else {
            name
        };
        write!(out, "- {file}:{line} in {name}").unwrap();
        if depth > 1 {
            if let Some(site) = &item.site {
                let verb = if reasons::is_registration(resolution(item)) {
                    "registers"
                } else {
                    "calls"
                };
                write!(out, ", {verb} {}", peer_label(site, file)).unwrap();
            }
        }
        write!(out, "{}", note(item)).unwrap();
        if let Some(snippet) = &item.snippet {
            write!(out, " · {}", inline_code(snippet)).unwrap();
        }
        out.push('\n');
    }
}

fn render_callees(out: &mut String, file: &str, mut items: Vec<&ViewItem>, depth: usize) {
    // A site can be attributed to several enclosing functions. Use the innermost label.
    items.sort_by_key(|item| {
        item.site.as_ref().map(|site| {
            (
                site.peer.end_line.saturating_sub(site.peer.start_line),
                std::cmp::Reverse(site.peer.start_line),
            )
        })
    });
    let mut targets = BTreeMap::<_, BTreeMap<_, Sites<'_>>>::new();
    let mut unresolved = BTreeMap::<_, Sites<'_>>::new();
    for item in items {
        let Some(reason) = call_reason(item) else {
            continue;
        };
        let line = reason.line.unwrap_or(item.location.start_line);
        let caller = item
            .site
            .as_ref()
            .filter(|_| depth > 1)
            .map_or_else(String::new, |site| peer_label(site, file));
        let sites = match &item.symbol_ref {
            Some(SymbolRef::Function { name, .. }) => targets
                .entry((item.location.start_line, item.location.start_byte, name))
                .or_default()
                .entry((note(item), reasons::is_registration(resolution(item))))
                .or_default(),
            _ => unresolved.entry(qualified_callee(reason)).or_default(),
        };
        if let Some(site) = &item.site {
            if site.start_byte < site.end_byte
                && !sites
                    .spans
                    .insert((&site.peer.file, line, site.start_byte, site.end_byte))
            {
                continue;
            }
        }
        let entry = sites
            .by_caller
            .entry(caller)
            .or_default()
            .entry(line)
            .or_default();
        entry.count += 1;
        entry.snippets.extend(item.snippet.as_deref());
    }
    for ((line, _, name), notes) in targets {
        write!(out, "- {file}:{line} {name}").unwrap();
        for (index, ((note, registration), sites)) in notes.into_iter().enumerate() {
            if index > 0 {
                out.push(';');
            }
            write!(out, "{note}, {}", format_sites(sites, true, registration)).unwrap();
        }
        out.push('\n');
    }
    if !unresolved.is_empty() {
        let labels = unresolved
            .into_iter()
            .map(|(name, sites)| {
                format!(
                    "{} {}",
                    inline_code(&name),
                    format_sites(sites, false, false)
                )
            })
            .collect::<Vec<_>>();
        writeln!(
            out,
            "- outside this repository or not resolved: {}",
            labels.join("; ")
        )
        .unwrap();
    }
}

fn format_sites(sites: Sites<'_>, resolved: bool, registration: bool) -> String {
    sites
        .by_caller
        .into_iter()
        .map(|(caller, lines)| {
            let verb = if registration { "registered" } else { "called" };
            let prefix = match (caller.is_empty(), resolved) {
                (true, true) => format!("{verb} at"),
                (true, false) => "at".to_owned(),
                (false, true) => format!("{verb} by {caller} at"),
                (false, false) => format!("in {caller} at"),
            };
            let lines = lines
                .into_iter()
                .map(|(line, detail)| {
                    let mut line = line.to_string();
                    if detail.count > 1 {
                        let unit = if registration {
                            "registrations"
                        } else {
                            "calls"
                        };
                        write!(line, " ({} {unit})", detail.count).unwrap();
                    }
                    for snippet in detail.snippets {
                        write!(line, " · {}", inline_code(snippet)).unwrap();
                    }
                    line
                })
                .collect::<Vec<_>>();
            format!("{prefix} {}", lines.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn peer_label(site: &prism::navigation::queries::CallSiteContext, file: &str) -> String {
    let peer = &site.peer;
    if peer.file == file {
        peer.name.clone()
    } else {
        format!("{} ({})", peer.name, peer.file)
    }
}

fn call_reason(item: &ViewItem) -> Option<&ViewReason> {
    item.reasons
        .iter()
        .find(|reason| matches!(reason.kind.as_str(), "calls" | "called_by"))
}

fn qualified_callee(reason: &ViewReason) -> String {
    let name = reason.target.as_deref().unwrap_or("unknown");
    reason
        .detail
        .as_deref()
        .and_then(|detail| detail.strip_prefix("qualifier="))
        .map_or_else(
            || name.to_owned(),
            |qualifier| format!("{qualifier}.{name}"),
        )
}

pub(super) fn resolution(item: &ViewItem) -> &str {
    item.reasons
        .iter()
        .find(|reason| reason.kind == "resolution")
        .and_then(|reason| reason.detail.as_deref())
        .unwrap_or("unknown resolution")
}

fn note(item: &ViewItem) -> String {
    let kind = resolution(item);
    let note = match kind {
        "r6_single_owner" => "matched by name, one owner or function selected".into(),
        "r6_multi_owner_candidate" => "matched by name, one of several matching owners".into(),
        "callback_registration" => item.registered_field.as_ref().map_or_else(
            || "registered as a function here".into(),
            |field| {
                format!(
                    "registered as a function here, field {}",
                    inline_code(field)
                )
            },
        ),
        "property_access" if item.trust == "exact" => "property read, resolved getter".into(),
        "property_access" => "property read, getter matched by name".into(),
        "property_write" if item.trust == "exact" => "property write, resolved accessor".into(),
        "property_write" => "property write, accessor matched by name".into(),
        "framework_entry" => "registered as a route or middleware handler here".into(),
        "python_constructor_call" | "js_constructor_call" => {
            item.constructor_class.as_ref().map_or_else(
                || "constructor call".into(),
                |class| format!("constructor of {class}"),
            )
        }
        "func_value_field" => "called through this function field".into(),
        "argument_follow" => "supplied by a caller as a function argument".into(),
        "build_alternative" => "defined in one build alternative".into(),
        _ if item.trust == "name_only" => format!("matched by name, {kind}"),
        _ if item.trust != "exact" => kind.into(),
        _ => return String::new(),
    };
    format!(" [{note}]")
}
