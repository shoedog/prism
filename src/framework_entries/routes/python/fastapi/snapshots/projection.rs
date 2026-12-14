use super::*;
use schedule::{Outcome, Plan};

/// The source census has one row per site. Assemble it from entry-local replays,
/// preferring the file's own entry or a complete import over a withheld import.
/// Replay never reads this projection back as another entry's history.
pub(crate) fn collect<'a>(bindings: &'a PythonBindings<'a>, work_limit: usize) -> Snapshots {
    collect_entries(bindings, work_limit, false, |_, _, _| {})
}

pub(in super::super) fn collect_for_publication<'a>(
    bindings: &'a PythonBindings<'a>,
    work_limit: usize,
    observe: impl FnMut(&str, &Snapshots, &ReplayEvidence),
) -> Snapshots {
    collect_entries(bindings, work_limit, true, observe)
}

fn collect_entries<'a>(
    bindings: &'a PythonBindings<'a>,
    work_limit: usize,
    publication: bool,
    mut observe: impl FnMut(&str, &Snapshots, &ReplayEvidence),
) -> Snapshots {
    let mut plan = Plan::new(bindings, publication);
    let mut projection = Projection::default();
    for file in bindings.files.values().copied() {
        if bindings.fastapi_entry(file) {
            let (snapshots, evidence, outcomes, uncertain_initializer) =
                plan.replay_entry(bindings, file, work_limit, true);
            if uncertain_initializer {
                // Recover file-local census rows when the schedule never reached the entry.
                let (standalone, _, outcomes, _) =
                    plan.replay_entry(bindings, file, work_limit, false);
                if outcomes.get(file.path.as_str()) == Some(&Outcome::Complete) {
                    projection.record(standalone, outcomes, Some(&file.path));
                }
            }
            if let Some(evidence) = &evidence {
                observe(&file.path, &snapshots, evidence);
            }
            projection.record(snapshots, outcomes, Some(&file.path));
        }
    }
    for file in bindings.files.values().copied() {
        if !projection.priority.contains_key(file.path.as_str()) {
            let (snapshots, evidence, outcomes, _) =
                plan.replay_entry(bindings, file, work_limit, false);
            if let Some(evidence) = &evidence {
                observe(&file.path, &snapshots, evidence);
            }
            projection.record(snapshots, outcomes, None);
        }
    }
    projection.result.sequences = projection.sequences.into_values().flatten().collect();
    projection.result.rejections = projection.rejections.into_values().collect();
    projection.result
}

#[derive(Default)]
struct Projection<'a> {
    result: Snapshots,
    priority: BTreeMap<&'a str, u8>,
    facts: BTreeMap<Site, usize>,
    mounts: BTreeMap<Site, usize>,
    sequences: BTreeMap<String, Vec<(RouterId, Sequence)>>,
    rejections: BTreeMap<String, (Site, Option<RouterId>)>,
}

impl<'a> Projection<'a> {
    fn record(
        &mut self,
        snapshots: Snapshots,
        outcomes: BTreeMap<&'a str, Outcome>,
        entry: Option<&str>,
    ) {
        let preferred: BTreeSet<_> = outcomes
            .into_iter()
            .filter_map(|(file, outcome)| {
                let priority = if entry == Some(file) {
                    3
                } else if outcome == Outcome::Complete {
                    2
                } else {
                    1
                };
                let known = self.priority.entry(file).or_default();
                if priority <= *known {
                    return None;
                }
                *known = priority;
                self.rejections.remove(file);
                self.sequences.remove(file);
                Some(file)
            })
            .collect();
        let facts: Vec<_> = snapshots
            .facts
            .into_iter()
            .map(|fact| {
                let site = fact.site.clone();
                record(
                    &mut self.facts,
                    &mut self.result.facts,
                    &preferred,
                    site,
                    fact,
                )
            })
            .collect();
        let mounts: Vec<_> = snapshots
            .mounts
            .into_iter()
            .map(|mount| {
                let site = mount.site.clone();
                record(
                    &mut self.mounts,
                    &mut self.result.mounts,
                    &preferred,
                    site,
                    mount,
                )
            })
            .collect();
        for (owner, mut sequence) in snapshots.sequences {
            if preferred.contains(owner.file.as_str()) {
                for slot in &mut sequence.slots {
                    slot.origin = facts[slot.origin];
                    slot.via = slot.via.map(|(mount, ordinal)| (mounts[mount], ordinal));
                }
                self.sequences
                    .entry(owner.file.clone())
                    .or_default()
                    .push((owner, sequence));
            }
        }
        for (site, app) in snapshots.rejections {
            if preferred.contains(site.file.as_str()) {
                self.rejections.insert(site.file.clone(), (site, app));
            }
        }
    }
}

fn record<T>(
    indices: &mut BTreeMap<Site, usize>,
    rows: &mut Vec<T>,
    preferred: &BTreeSet<&str>,
    site: Site,
    row: T,
) -> usize {
    let replace = preferred.contains(site.file.as_str());
    match indices.entry(site) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            let index = rows.len();
            entry.insert(index);
            rows.push(row);
            index
        }
        std::collections::btree_map::Entry::Occupied(entry) => {
            let index = *entry.get();
            if replace {
                rows[index] = row;
            }
            index
        }
    }
}
