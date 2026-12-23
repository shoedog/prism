//! Phase-local recovery facts: the immutable file is scanned once, not once
//! for every callback admission consumer. No cache survives source replacement.
use super::{contains_recovery_unmeasured, Language, ParsedFile};
use rayon::prelude::*;
use std::collections::BTreeMap;

pub(super) struct RecoveryFacts<'a> {
    rows: BTreeMap<&'a str, bool>,
    #[cfg(test)]
    serial: bool,
}

impl<'a> RecoveryFacts<'a> {
    pub(super) fn new(
        files: &'a BTreeMap<String, ParsedFile>,
        profiles: &BTreeMap<String, crate::resolution::go::build_profile::GoBuildProfile>,
    ) -> Self {
        #[cfg(test)]
        if crate::type_providers::go::type_alias::import_memo::parallel::serial_reference_enabled()
        {
            return Self {
                rows: BTreeMap::new(),
                serial: true,
            };
        }
        let jobs: Vec<_> = files
            .iter()
            .filter(|(_, parsed)| parsed.language == Language::Go)
            // Union of admissible_file and clean_package_dirs' preconditions.
            // Keep both path- and profile-based test checks, even for supplied
            // profiles whose is_test_file disagrees with the path spelling.
            .filter(|(path, _)| {
                profiles.get(*path).is_some_and(|profile| {
                    !profile.package_clause.is_empty()
                        && (!profile.is_test_file
                            || (!path.ends_with("_test.go") && !profile.build_unparsed))
                })
            })
            .collect();
        let rows: Vec<_> = if jobs.is_empty() {
            Vec::new()
        } else {
            crate::build_pool::install(|| {
                crate::build_pool::per_item(jobs)
                    .map(|(path, parsed)| {
                        (
                            path.as_str(),
                            contains_recovery_unmeasured(parsed.tree.root_node()),
                        )
                    })
                    .collect()
            })
        };
        #[cfg(test)]
        record_scans(rows.len());
        Self {
            rows: rows.into_iter().collect(),
            #[cfg(test)]
            serial: false,
        }
    }

    pub(super) fn contains(&self, path: &str, parsed: &ParsedFile) -> bool {
        #[cfg(test)]
        if self.serial {
            return super::contains_recovery(parsed.tree.root_node());
        }
        // Every Go input was prepared. A missing entry fails closed.
        let _ = parsed;
        self.rows.get(path).copied().unwrap_or(true)
    }
}

// Test-only scan counting. A measurement owns an id; the thread running it carries the id,
// and `build_pool::install` hands the caller's id to the worker that runs the installed op.
// A job of another test that a blocked worker steals and runs inline arrives through its own
// `install`, so it runs under its own id (0, uncounted, unless it measures too) and never
// adds to this measurement's count.
#[cfg(test)]
thread_local! {
    static SCAN_OWNER: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
static SCANS: std::sync::Mutex<BTreeMap<u64, usize>> = std::sync::Mutex::new(BTreeMap::new());

#[cfg(test)]
pub(super) fn record_scans(n: usize) {
    let owner = SCAN_OWNER.with(std::cell::Cell::get);
    if owner != 0 {
        let mut scans = SCANS.lock().unwrap_or_else(|e| e.into_inner());
        *scans.entry(owner).or_default() += n;
    }
}

/// The measurement id of this thread (0: none), for `build_pool::install` to hand on.
#[cfg(test)]
pub(crate) fn current_scan_owner() -> u64 {
    SCAN_OWNER.with(std::cell::Cell::get)
}

/// Runs `op` with this thread's measurement id set to `owner`, restoring it afterwards.
#[cfg(test)]
pub(crate) fn inherit_scan_owner<R>(owner: u64, op: impl FnOnce() -> R) -> R {
    struct Restore(u64);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCAN_OWNER.with(|id| id.set(self.0));
        }
    }
    let _restore = Restore(SCAN_OWNER.with(|id| id.replace(owner)));
    op()
}

#[cfg(test)]
fn measured<R>(op: impl FnOnce() -> R) -> (R, usize) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let result = inherit_scan_owner(id, op);
    let scans = SCANS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
        .unwrap_or(0);
    (result, scans)
}

#[cfg(test)]
mod tests;
