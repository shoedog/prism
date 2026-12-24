use super::*;
use details::ModuleFact;
use prism::navigation::onboarding::inline_code;

pub(super) fn facts(item: &ViewItem) -> String {
    let mut groups = BTreeMap::<_, BTreeMap<_, BTreeSet<_>>>::new();
    let mut labels = Vec::new();
    for fact in item.module_facts.iter().take(item.detail_limit) {
        match fact {
            ModuleFact::Call(call) => {
                let name = match &call.qualifier {
                    Some(qualifier) => format!("{qualifier}.{}", call.callee),
                    None => call.callee.clone(),
                };
                let lower_trust = item.trust == "exact" && call.score < 1.0;
                groups
                    .entry((reasons::is_registration(&call.kind), name))
                    .or_default()
                    .entry((&call.kind, lower_trust))
                    .or_default()
                    .insert(call.call_site_line);
            }
            ModuleFact::Import(module) => labels.push(format!("import {}", inline_code(module))),
        }
    }
    let mut previous = None;
    for ((registration, name), resolutions) in groups {
        let prefix = match (previous == Some(registration), registration) {
            (true, _) => "",
            (false, true) => "registers ",
            (false, false) => "calls ",
        };
        previous = Some(registration);
        let sites = resolutions
            .into_iter()
            .map(|((kind, lower_trust), lines)| {
                let unit = if lines.len() == 1 { "line" } else { "lines" };
                let lines = lines
                    .into_iter()
                    .map(|line| line.to_string())
                    .collect::<Vec<_>>();
                let trust = if lower_trust { ", name_only" } else { "" };
                format!("at {unit} {} ({kind}{trust})", lines.join(", "))
            })
            .collect::<Vec<_>>();
        labels.push(format!(
            "{prefix}{} {}",
            inline_code(&name),
            sites.join(", ")
        ));
    }
    let shown = item.detail_limit.min(item.module_facts.len());
    if shown < item.module_facts.len() {
        let unit = if matches!(item.module_facts.first(), Some(ModuleFact::Call(_))) {
            reasons::call_site_unit(item.module_facts.iter().filter_map(|fact| match fact {
                ModuleFact::Call(call) => Some(call.kind.as_str()),
                ModuleFact::Import(_) => None,
            }))
        } else {
            "imports"
        };
        labels.push(format!(
            "showing {shown} of {} {unit}",
            item.module_facts.len()
        ));
    }
    labels.join("; ")
}
