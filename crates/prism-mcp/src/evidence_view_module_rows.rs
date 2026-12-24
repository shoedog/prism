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
                    .entry(name)
                    .or_default()
                    .entry((&call.kind, lower_trust))
                    .or_default()
                    .insert(call.call_site_line);
            }
            ModuleFact::Import(module) => labels.push(format!("import {}", inline_code(module))),
        }
    }
    for (name, resolutions) in groups {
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
        labels.push(format!("{} {}", inline_code(&name), sites.join(", ")));
    }
    let shown = item.detail_limit.min(item.module_facts.len());
    if shown < item.module_facts.len() {
        let unit = if matches!(item.module_facts.first(), Some(ModuleFact::Call(_))) {
            "calls"
        } else {
            "imports"
        };
        labels.push(format!(
            "showing {shown} of {} {unit}",
            item.module_facts.len()
        ));
    }
    let prefix = if groups_are_calls(item) && shown > 0 {
        "calls "
    } else {
        ""
    };
    format!("{prefix}{}", labels.join("; "))
}

fn groups_are_calls(item: &ViewItem) -> bool {
    matches!(item.module_facts.first(), Some(ModuleFact::Call(_)))
}
