//! The `go_import_identity` block of `call-stats` (go-calls slice 1, PR 1b; #1088), written
//! only under `PRISM_GO_IMPORT_TRACE=1`, so default output is unchanged. It counts the index
//! (directories, specs) and the class of every Go `q.F()` site against the legacy matcher's
//! outcome on the same site (the shared ladder, which the Go route no longer asks for a
//! target of a decided site), so the movement of the identity route stays measurable.
//! Under the same switch, the first site of each NameOnly or Unknown reason writes one stderr
//! line naming #1088 per process (6a.8's tripwire rule).

use super::import_identity::{GoImportClass, GoImportDrop, GoImportOutcome};
use crate::call_graph::go::import_index::{GoCoverage, GoReach};
use crate::call_graph::go::import_sites::GoStoredName;
use crate::call_graph::CallGraph;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// The switch that writes the block and the tripwire lines.
pub(crate) const TRACE_ENV: &str = "PRISM_GO_IMPORT_TRACE";

pub(crate) fn trace_enabled() -> bool {
    trace_switch(std::env::var(TRACE_ENV).ok().as_deref())
}

/// The switch's reading of a value of `PRISM_GO_IMPORT_TRACE`: exactly `1` is on.
pub(crate) fn trace_switch(value: Option<&str>) -> bool {
    value == Some("1")
}

static TRIPPED: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

fn tripwire(reason: &'static str, file: &str, line: usize) {
    let first = TRIPPED
        .lock()
        .map(|mut seen| seen.insert(reason))
        .unwrap_or(false);
    if first {
        eprintln!(
            "prism: Go import identity (#1088): first site classed {reason} at {file}:{line}"
        );
    }
}

fn bump(map: &mut BTreeMap<String, usize>, key: impl Into<String>) {
    *map.entry(key.into()).or_default() += 1;
}

/// The block, from the graph's serialized state only.
pub(crate) fn trace_block(cg: &CallGraph) -> Value {
    json!({
        "directories": directories(cg),
        "inventory": inventory(cg),
        "specs": specs(cg),
        "sites": sites(cg),
    })
}

fn directories(cg: &CallGraph) -> Value {
    let index = &cg.go_import_facts.index;
    let (mut with_path, mut without, mut mixed) = (0usize, 0usize, 0usize);
    let (mut parity_equal, mut parity_differ) = (0usize, 0usize);
    for (dir, facts) in &index.dirs {
        if facts.import_path.is_some() {
            with_path += 1;
        } else {
            without += 1;
        }
        let clauses: BTreeSet<&str> = facts
            .files
            .iter()
            .filter(|f| !f.is_test() && !f.base.starts_with('_') && !f.base.starts_with('.'))
            .filter_map(|f| f.clause.as_deref())
            .collect();
        if clauses.len() > 1 {
            mixed += 1;
        }
        let Some(path) = &facts.import_path else {
            continue;
        };
        for file in &facts.files {
            let full = if dir.is_empty() {
                file.base.clone()
            } else {
                format!("{dir}/{}", file.base)
            };
            match cg.go_file_import_paths.get(&full) {
                Some(selected) if selected == path => parity_equal += 1,
                Some(_) => parity_differ += 1,
                None => {}
            }
        }
    }
    json!({
        "with_import_path": with_path,
        "without_module_path": without,
        "paths_with_several_directories": index.by_path.values().filter(|d| d.len() > 1).count(),
        "clause_mixed": mixed,
        "boundaries": index.boundaries,
        "boundaries_without_module_path": index.boundaries_without_module_path,
        "parity_files_equal": parity_equal,
        "parity_files_differ": parity_differ,
    })
}

/// Whether the build held a complete load, and its losses: by reason and by reach.
fn inventory(cg: &CallGraph) -> Value {
    let index = &cg.go_import_facts.index;
    let mut by_reason: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_reach: BTreeMap<String, usize> = BTreeMap::new();
    for loss in index.losses.values() {
        bump(&mut by_reason, loss.reason.clone());
        for reach in &loss.reach {
            let name = match reach {
                GoReach::Everywhere => "any_import_path",
                GoReach::PackageTail(tail, None) if tail.is_empty() => "any_import_path",
                GoReach::Tree(_) | GoReach::TreeTail(_) => "tree",
                GoReach::Package(_, None) | GoReach::PackageTail(_, None) => "package",
                GoReach::Package(..) | GoReach::PackageTail(..) => "package_tests",
            };
            bump(&mut by_reach, name);
        }
    }
    let outside = index.dirs.values().flat_map(|d| &d.files);
    json!({
        "full": index.coverage == GoCoverage::Full,
        "review_directories": match &index.coverage {
            GoCoverage::Review(read) => read.len(),
            _ => 0,
        },
        "files_outside_the_graph": outside.filter(|f| f.outside.is_some()).count(),
        "losses": by_reason,
        "loss_reach": by_reach,
        "lossy_paths": index.lossy_paths,
        "unread_go_mods": index.unread_go_mods,
    })
}

fn specs(cg: &CallGraph) -> Value {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for file in cg.go_import_facts.files.values() {
        for spec in &file.specs {
            bump(
                &mut counts,
                match spec.name {
                    GoStoredName::Default => "default",
                    GoStoredName::Alias(_) => "alias",
                    GoStoredName::Dot => "dot",
                    GoStoredName::Blank => "blank",
                },
            );
            if spec.is_pseudo_c() {
                bump(&mut counts, "pseudo_c");
            }
            if spec.raw {
                bump(&mut counts, "raw");
            }
            if spec.path.is_none() {
                bump(&mut counts, "unreadable");
            }
        }
    }
    json!(counts)
}

#[derive(Default)]
struct SiteCounts {
    entered: usize,
    shadowed: usize,
    not_entered: BTreeMap<String, usize>,
    shadowed_legacy_hit: usize,
    shadowed_import_name: usize,
    exact: usize,
    pool_sites: usize,
    pool_members: usize,
    nameonly: BTreeMap<String, usize>,
    nameonly_sites: usize,
    drops: BTreeMap<String, usize>,
    drop_external_name_absent: usize,
    drop_member_test_only: usize,
    legacy_exact_kept: usize,
    legacy_exact_removed: usize,
    legacy_exact_demoted: usize,
    exact_added: usize,
    receiver_materialized_entered: usize,
    unknown_sites: usize,
    unknown: BTreeMap<String, usize>,
    legacy_exact_at_unknown: usize,
}

fn sites(cg: &CallGraph) -> Value {
    let mut c = SiteCounts::default();
    for site in cg.calls.values().flatten() {
        let Some(class) = cg.go_import_class(site) else {
            continue;
        };
        let legacy = cg.resolve_call_site_ladder(site, None);
        let legacy_exact: BTreeSet<_> = legacy
            .resolved
            .iter()
            .filter(|r| r.confidence == ResolutionConfidence::Exact)
            .map(|r| r.target.clone())
            .collect();
        match &class.outcome {
            GoImportOutcome::Shadowed(kind) => {
                c.shadowed += 1;
                bump(&mut c.not_entered, format!("shadowed:{kind}"));
                // The census population: a local that also spells one of the file's
                // import names.
                if cg.go_site_spells_import_name(site) {
                    c.shadowed_import_name += 1;
                }
                if legacy.resolved.iter().any(|r| {
                    r.confidence == ResolutionConfidence::Exact
                        && r.kind == ResolutionKind::ImportQualified
                }) {
                    c.shadowed_legacy_hit += 1;
                }
                continue;
            }
            GoImportOutcome::NotImport(why) => {
                bump(&mut c.not_entered, *why);
                continue;
            }
            _ => {}
        }
        c.entered += 1;
        if site.receiver_materialized {
            c.receiver_materialized_entered += 1;
        }
        // Movement is counted from what the site publishes, not from its class.
        let published = cg.resolve_call_site_full(site).resolved;
        let published = published.iter().map(|r| (r.target.clone(), r.confidence));
        count_entered(&mut c, site, &class, &legacy_exact, &published.collect());
    }
    json!({
        "entered": c.entered,
        "shadowed": c.shadowed,
        "not_entered": c.not_entered,
        "shadowed_legacy_hit": c.shadowed_legacy_hit,
        "shadowed_import_name": c.shadowed_import_name,
        "exact": c.exact,
        "pool_sites": c.pool_sites,
        "pool_members": c.pool_members,
        "nameonly_sites": c.nameonly_sites,
        "nameonly": c.nameonly,
        "drops": c.drops,
        "drop_external_name_absent": c.drop_external_name_absent,
        "drop_member_test_only": c.drop_member_test_only,
        "legacy_exact_kept": c.legacy_exact_kept,
        "legacy_exact_removed": c.legacy_exact_removed,
        "legacy_exact_demoted": c.legacy_exact_demoted,
        "exact_added": c.exact_added,
        "receiver_materialized_entered": c.receiver_materialized_entered,
        "unknown_sites": c.unknown_sites,
        "unknown": c.unknown,
        "legacy_exact_at_unknown": c.legacy_exact_at_unknown,
    })
}

fn count_entered(
    c: &mut SiteCounts,
    site: &crate::call_graph::CallSite,
    class: &GoImportClass,
    legacy_exact: &BTreeSet<crate::call_graph::FunctionId>,
    published: &BTreeMap<crate::call_graph::FunctionId, ResolutionConfidence>,
) {
    for target in legacy_exact {
        match published.get(target) {
            Some(ResolutionConfidence::Exact) => c.legacy_exact_kept += 1,
            Some(ResolutionConfidence::NameOnly) => c.legacy_exact_demoted += 1,
            None => c.legacy_exact_removed += 1,
        }
    }
    let exact = published
        .iter()
        .filter(|(_, confidence)| **confidence == ResolutionConfidence::Exact);
    c.exact_added += exact.filter(|(t, _)| !legacy_exact.contains(*t)).count();
    if let GoImportOutcome::Unknown(reason) = class.outcome {
        c.unknown_sites += 1;
        bump(&mut c.unknown, reason);
        c.legacy_exact_at_unknown += legacy_exact.len();
        tripwire(reason, &site.caller.file, site.line);
        return;
    }
    match class.outcome {
        GoImportOutcome::Exact => c.exact += 1,
        GoImportOutcome::Pool => {
            c.pool_sites += 1;
            c.pool_members += class.targets.len();
        }
        GoImportOutcome::NameOnly => {
            c.nameonly_sites += 1;
            for reason in &class.reasons {
                bump(&mut c.nameonly, *reason);
                tripwire(reason, &site.caller.file, site.line);
            }
        }
        GoImportOutcome::Drop(drop) => {
            bump(&mut c.drops, class.reason_label());
            match drop {
                GoImportDrop::External if !class.name_in_repository => {
                    c.drop_external_name_absent += 1
                }
                GoImportDrop::MemberNotFound if class.member_test_only => {
                    c.drop_member_test_only += 1
                }
                _ => {}
            }
        }
        GoImportOutcome::Shadowed(_)
        | GoImportOutcome::NotImport(_)
        | GoImportOutcome::Unknown(_) => {}
    }
}
