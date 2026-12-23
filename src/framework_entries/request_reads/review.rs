//! Review-time seams of the request reads (lane 6 port, S3; Refs #845, #1079).
//!
//! A review parses only the files of its diff. Stage one decides, from those files alone, which
//! changed lines hold a candidate read: the root of a read the full rows could carry, with the two
//! answers that need the whole repository assumed to be yes (`registration::assumed`). Its roots
//! are a superset of the full rows' by construction (one code path with `Join`). Stage two is the
//! full load: [`facts`] certifies the candidate files over the whole inventory and keeps, of the
//! reads it prints, those whose root is a stage-one candidate. A fact is byte offsets only, so no
//! line convention crosses between the reader (Python's line counting) and a finding
//! (tree-sitter rows).
use super::field::Channel;
use super::inventory::Inventory;
use super::reads::{reads, reads_with};
use super::registration::{assumed, certify_files, OptionRuling, Registration};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::EntryError;
use std::collections::{BTreeMap, BTreeSet};

/// One read the review may report: where the parameter's value is read and what proves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactRead {
    /// The read's root identifier (byte offsets in the file).
    pub root: (usize, usize),
    /// `"path"` when the registration's own template (router prefix and decorator or install
    /// path) captures the name, else `"request"`: a prefix added where the router is included can
    /// still capture it, so a query parameter is not proved.
    pub channel: &'static str,
    /// The handler's name.
    pub handler: String,
    /// The start of the parameter's declaration.
    pub formal_start: usize,
    /// The start of the cited registration (the decorator's `@`, or the install call).
    pub site_start: usize,
}

/// What the load saw while turning reads into facts; every count but the first two must be 0 on
/// a repository the pilot rule models.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counts {
    /// Candidate files whose bytes on disk differ from the review's parse.
    pub byte_mismatch: usize,
    /// Candidate files the load does not hold (skipped, a submodule, withheld).
    pub not_inventoried: usize,
    /// Reads of a candidate root whose cited row has an unclassified formal.
    pub formals_dropped: usize,
    /// Reads of a candidate root whose cited row's options are not proved inert.
    pub options_refused: usize,
    /// Reads on a diff line that stage one lacks.
    pub stage1_missing: usize,
}

#[derive(Debug, Default)]
pub struct Facts {
    pub reads: BTreeMap<String, Vec<FactRead>>,
    pub counts: Counts,
}

/// The roots of every read stage one proposes in `file` (all lines).
pub fn stage_one_roots(path: &str, file: &ParsedFile) -> BTreeSet<(usize, usize)> {
    let rows = assumed(path, file);
    let found = reads_with(|at| (at == path).then_some(file), &rows);
    found.into_iter().map(|read| read.root).collect()
}

/// The stage-one roots whose identifier starts on one of `diff_lines` (tree-sitter rows, 1-based).
pub fn candidate_roots(
    path: &str,
    file: &ParsedFile,
    diff_lines: &BTreeSet<usize>,
) -> BTreeSet<(usize, usize)> {
    if diff_lines.is_empty() {
        return BTreeSet::new();
    }
    let mut roots = stage_one_roots(path, file);
    roots.retain(|&(start, _)| diff_lines.contains(&row_of(&file.source, start)));
    roots
}

/// The 1-based tree-sitter row of a byte (tree-sitter counts `\n` only).
pub fn row_of(source: &str, byte: usize) -> usize {
    let head = source.as_bytes().get(..byte).unwrap_or(source.as_bytes());
    head.iter().filter(|&&b| b == b'\n').count() + 1
}

/// The facts of a review: the candidate files of `candidates` (stage-one roots on `diff` lines)
/// bound to the bytes the review parsed (`review`), certified over the whole `inventory`, and the
/// reads of those files whose root is a candidate and whose cited row classifies every formal
/// and has options the native ruling proves inert (a refused option can replace the function the
/// framework calls), whatever its `candidate` flag.
pub fn facts(
    inventory: &Inventory,
    review: &BTreeMap<String, ParsedFile>,
    candidates: &BTreeMap<String, BTreeSet<(usize, usize)>>,
    diff: &BTreeMap<String, BTreeSet<usize>>,
) -> Result<Facts, EntryError> {
    let mut out = Facts::default();
    let mut bound = BTreeSet::new();
    for path in candidates.keys() {
        match (inventory.files().get(path), review.get(path)) {
            (Some(loaded), Some(parsed)) if loaded.source == parsed.source => {
                bound.insert(path.clone());
            }
            (Some(_), _) => out.counts.byte_mismatch += 1,
            (None, _) => out.counts.not_inventoried += 1,
        }
    }
    if bound.is_empty() {
        return Ok(out);
    }
    let (table, rulings) = super::listing(inventory)?;
    let registrations = certify_files(inventory, &table, &rulings, Some(&bound));
    for read in reads(inventory, &registrations) {
        let (Some(roots), Some(parsed)) = (candidates.get(&read.file), review.get(&read.file))
        else {
            continue;
        };
        if !roots.contains(&read.root) {
            let lines = diff.get(&read.file);
            if lines.is_some_and(|lines| lines.contains(&row_of(&parsed.source, read.root.0))) {
                out.counts.stage1_missing += 1;
            }
            continue;
        }
        let rows: Vec<&Registration> = (registrations.iter())
            .filter(|row| cites(&read, row))
            .collect();
        if !rows.iter().any(|row| row.formals_classified) {
            out.counts.formals_dropped += 1;
            continue;
        }
        if !rows.iter().all(|row| row.option_ruling == OptionRuling::Ok) {
            out.counts.options_refused += 1;
            continue;
        }
        let channel = match read.channel {
            Channel::Path => "path",
            Channel::Query => "request",
        };
        out.reads
            .entry(read.file.clone())
            .or_default()
            .push(FactRead {
                root: read.root,
                channel,
                handler: read.callback.name.clone(),
                formal_start: read.formal.start_byte,
                site_start: read.site.0,
            });
    }
    Ok(out)
}

/// Whether `row` is the registration `read` cites.
fn cites(read: &super::Read, row: &Registration) -> bool {
    row.file == read.file
        && row.callback == read.callback
        && row.site == read.site
        && (row.line, row.column, row.order)
            == (
                read.registration.line,
                read.registration.column,
                read.registration.order,
            )
}
