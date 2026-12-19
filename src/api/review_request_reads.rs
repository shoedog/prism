//! Request-read facts of a review (lane 6 port, S3; Refs #845, #1079): the reads of unmarked
//! builtin-scalar path and query parameters of module-level FastAPI handlers that a review's
//! changed lines hold, certified by the request-reads reader over the repository on disk.
//!
//! One review computes them at most once (a cell on [`ReviewInputs`](super::ReviewInputs)) and
//! only when a consumer asks. Stage one reads the diff's own parsed Python files and decides which
//! changed lines hold a candidate read, assuming the two answers that need the whole repository.
//! Stage two, only when a candidate survives, loads every `.py` file under the review root,
//! binds each candidate file to the bytes the review parsed and certifies the listing.
//!
//! Input contract: the working tree on disk under the captured review root, not git's tracked
//! tree, and no git call; files Python accepts (a file Python 3.13 refuses while the grammar
//! accepts it is out of model, #1079). `PRISM_REQUEST_READS=off` skips both stages and yields no
//! facts. `PRISM_REQUEST_READS_TRACE=1` writes one `request-reads:` line and one
//! `request-reads-fact` line per fact to stderr.
use super::ReviewInputs;
use crate::framework_entries::request_reads::{candidate_roots, facts, Inventory};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

const OPT_OUT: &str = "PRISM_REQUEST_READS";
const TRACE: &str = "PRISM_REQUEST_READS_TRACE";
const SLOW: Duration = Duration::from_secs(2);

/// One certified read of a request parameter, by byte offsets in its file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RequestRead {
    /// The read's root identifier.
    pub root: (usize, usize),
    /// `"path"` or `"query"`.
    pub channel: &'static str,
    /// The handler's name.
    pub handler: String,
    /// The start of the parameter's declaration.
    pub formal_start: usize,
    /// The start of the cited registration (a decorator's `@`, or an install call).
    pub site_start: usize,
}

#[derive(Debug, Default)]
struct Report {
    outcome: &'static str,
    candidates: usize,
    files: usize,
    facts: usize,
    byte_mismatch: usize,
    not_inventoried: usize,
    formals_dropped: usize,
    stage1_missing: usize,
    ms: u128,
}

/// The facts of one review, by repository-relative path.
#[derive(Debug)]
#[non_exhaustive]
pub struct RequestReadFacts {
    reads: BTreeMap<String, Vec<RequestRead>>,
    report: Report,
}

static NONE: RequestReadFacts = RequestReadFacts {
    reads: BTreeMap::new(),
    report: Report {
        outcome: "off",
        candidates: 0,
        files: 0,
        facts: 0,
        byte_mismatch: 0,
        not_inventoried: 0,
        formals_dropped: 0,
        stage1_missing: 0,
        ms: 0,
    },
};

impl RequestReadFacts {
    /// The empty fact set (what a review without a certified read, or an opt-out, gets).
    pub fn none() -> &'static Self {
        &NONE
    }

    /// The facts of `path`, in source order.
    pub fn reads_in(&self, path: &str) -> &[RequestRead] {
        self.reads.get(path).map_or(&[], Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.reads.is_empty()
    }

    /// The measurement line `PRISM_REQUEST_READS_TRACE=1` prints: `request-reads: outcome=..`.
    pub fn trace_line(&self) -> String {
        let r = &self.report;
        format!(
            "request-reads: outcome={} candidates={} files={} facts={} byte_mismatch={} not_inventoried={} formals_dropped={} stage1_missing={} ms={}",
            r.outcome, r.candidates, r.files, r.facts, r.byte_mismatch, r.not_inventoried,
            r.formals_dropped, r.stage1_missing, r.ms
        )
    }
}

/// The request-read facts of `inputs`' review, computed on first use and kept.
pub fn request_read_facts(inputs: &ReviewInputs) -> &RequestReadFacts {
    inputs.request_reads.get_or_init(|| compute(inputs))
}

/// Only the exact spelling `off` opts out.
pub(crate) fn opted_out(value: Option<&str>) -> bool {
    value == Some("off")
}

/// The stderr line of a load that took longer than two seconds, `None` otherwise.
pub(crate) fn slow_line(elapsed: Duration, files: usize, candidates: usize) -> Option<String> {
    (elapsed > SLOW).then(|| {
        format!(
            "prism: request reads: loaded {files} Python files in {:.1} s for {candidates} candidate read(s); {OPT_OUT}=off skips this load",
            elapsed.as_secs_f64()
        )
    })
}

fn compute(inputs: &ReviewInputs) -> RequestReadFacts {
    let started = Instant::now();
    let mut report = Report::default();
    let reads = run(inputs, &mut report);
    report.facts = reads.values().map(Vec::len).sum();
    report.ms = started.elapsed().as_millis();
    let found = RequestReadFacts { reads, report };
    if std::env::var(TRACE).is_ok_and(|value| value == "1") {
        eprintln!("{}", found.trace_line());
        for (path, reads) in &found.reads {
            for read in reads {
                eprintln!(
                    "request-reads-fact\t{path}\t{}\t{}\t{}",
                    read.root.0, read.root.1, read.channel
                );
            }
        }
    }
    found
}

fn run(inputs: &ReviewInputs, report: &mut Report) -> BTreeMap<String, Vec<RequestRead>> {
    let none = BTreeMap::new();
    if opted_out(std::env::var(OPT_OUT).ok().as_deref()) {
        report.outcome = "off";
        return none;
    }
    // Stage one: file-local, no I/O.
    let mut candidates: BTreeMap<String, BTreeSet<(usize, usize)>> = BTreeMap::new();
    let mut diff: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut python = false;
    for info in &inputs.diff.files {
        let Some(file) = (info.file_path.ends_with(".py"))
            .then(|| inputs.files.get(&info.file_path))
            .flatten()
        else {
            continue;
        };
        python = true;
        let roots = candidate_roots(&info.file_path, file, &info.diff_lines);
        if !roots.is_empty() {
            candidates
                .entry(info.file_path.clone())
                .or_default()
                .extend(roots);
            diff.entry(info.file_path.clone())
                .or_default()
                .extend(info.diff_lines.iter().copied());
        }
    }
    report.candidates = candidates.values().map(BTreeSet::len).sum();
    if !python {
        report.outcome = "no_python";
        return none;
    }
    if candidates.is_empty() {
        report.outcome = "no_candidate";
        return none;
    }
    // Stage two: the full load.
    let timer = Instant::now();
    let reads = load(inputs, &candidates, &diff, report);
    if let Some(line) = slow_line(timer.elapsed(), report.files, report.candidates) {
        eprintln!("{line}");
    }
    reads
}

fn load(
    inputs: &ReviewInputs,
    candidates: &BTreeMap<String, BTreeSet<(usize, usize)>>,
    diff: &BTreeMap<String, BTreeSet<usize>>,
    report: &mut Report,
) -> BTreeMap<String, Vec<RequestRead>> {
    let none = BTreeMap::new();
    let Ok(capsule) = &inputs.context_capture else {
        report.outcome = "refused:capture";
        return none;
    };
    let unchanged = || {
        std::fs::canonicalize(capsule.lexical_root())
            .ok()
            .as_deref()
            == Some(capsule.canonical_root())
    };
    if !unchanged() {
        report.outcome = "refused:root_changed";
        return none;
    }
    let Ok(inventory) = Inventory::load(capsule.lexical_root()) else {
        report.outcome = "refused:load";
        return none;
    };
    if !unchanged() {
        report.outcome = "refused:root_changed";
        return none;
    }
    report.files = inventory.files().len();
    let Ok(found) = facts(&inventory, &inputs.files, candidates, diff) else {
        report.outcome = "refused:listing";
        return none;
    };
    report.outcome = "loaded";
    report.byte_mismatch = found.counts.byte_mismatch;
    report.not_inventoried = found.counts.not_inventoried;
    report.formals_dropped = found.counts.formals_dropped;
    report.stage1_missing = found.counts.stage1_missing;
    found
        .reads
        .into_iter()
        .map(|(path, reads)| {
            let reads = (reads.into_iter())
                .map(|read| RequestRead {
                    root: read.root,
                    channel: read.channel,
                    handler: read.handler,
                    formal_start: read.formal_start,
                    site_start: read.site_start,
                })
                .collect();
            (path, reads)
        })
        .collect()
}

#[cfg(test)]
#[path = "review_request_reads_tests.rs"]
mod tests;
