//! Source-only entry through the repository loader's walk and admissibility
//! policy. Clients supply the view used to check the shared parse cutoff.

use super::{
    collect_walk_items, parse_candidates_parallel, MergeItem, SkipReason, SkippedFile,
    SEVERE_PARSE_ERROR_RATE,
};
use crate::ast::ParsedFile;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

pub(super) fn source_key(root: &Path, path: &Path) -> Result<String, String> {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let Some(key) = relative.to_str() else {
        return Err(relative.to_string_lossy().into_owned());
    };
    if std::path::MAIN_SEPARATOR == '\\' {
        Ok(key.replace('\\', "/"))
    } else if key.contains('\\') {
        Err(key.to_owned())
    } else {
        Ok(key.to_owned())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Selection<'a> {
    pub includes: &'a (dyn Fn(&str) -> bool + Sync),
    pub excluded_directories: &'a [&'a str],
}

/// A selected-source load that also keeps every skip record of the walk.
pub struct SourceInventory {
    pub files: BTreeMap<String, ParsedFile>,
    /// Skip records whose path the selection includes (what `load_ast_sources` returns).
    pub skipped: Vec<SkippedFile>,
    /// Every other skip record of the walk: skipped directories (hidden, ignored, unreadable,
    /// `dir/` paths), unreadable entries and unselected symlinks. Excluded directories are
    /// still pruned without a record.
    pub unselected: Vec<SkippedFile>,
}

/// Load selected parsed sources without building repository topology.
/// `error_rate` can grade a normalized view while retaining the original
/// bytes and parse in the returned files.
pub fn load_ast_sources(
    root: &Path,
    includes: &(dyn Fn(&str) -> bool + Sync),
    excluded_directories: &[&str],
    error_rate: impl Fn(&ParsedFile) -> f64 + Send,
) -> Result<(BTreeMap<String, ParsedFile>, Vec<SkippedFile>)> {
    let inventory = load_source_inventory(root, includes, excluded_directories, error_rate)?;
    Ok((inventory.files, inventory.skipped))
}

/// `load_ast_sources` that keeps the skip records outside the selection too.
pub fn load_source_inventory(
    root: &Path,
    includes: &(dyn Fn(&str) -> bool + Sync),
    excluded_directories: &[&str],
    error_rate: impl Fn(&ParsedFile) -> f64 + Send,
) -> Result<SourceInventory> {
    let (items, candidates, _) = collect_walk_items(
        root,
        Some(Selection {
            includes,
            excluded_directories,
        }),
    )?;
    let mut outcomes = parse_candidates_parallel(candidates).into_iter();
    crate::build_pool::install(move || {
        let mut files = BTreeMap::new();
        let mut skipped = Vec::new();
        let mut unselected = Vec::new();
        for item in items {
            match item {
                MergeItem::Skip(skip) if includes(&skip.path) => skipped.push(skip),
                MergeItem::Skip(skip) | MergeItem::Unselected(skip) => unselected.push(skip),
                // A selected walk records an unrepresentable path as a skip.
                MergeItem::LossyPath(_) => {}
                MergeItem::Candidate { rel } => {
                    let outcome = outcomes.next().expect("one parse outcome per source");
                    debug_assert_eq!(outcome.rel, rel);
                    match outcome.parsed {
                        Ok(parsed) if error_rate(&parsed) <= SEVERE_PARSE_ERROR_RATE => {
                            files.insert(rel, parsed);
                        }
                        _ => skipped.push(SkippedFile {
                            path: rel,
                            reason: SkipReason::ParseFailed,
                        }),
                    }
                }
            }
        }
        debug_assert!(outcomes.next().is_none());
        Ok(SourceInventory {
            files,
            skipped,
            unselected,
        })
    })
}
