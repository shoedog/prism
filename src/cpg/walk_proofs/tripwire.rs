//! Stderr tripwires for the refusal families deferred to issue 1026 (lane 8, I-walk PR 3 fold 3).
//!
//! STUB: the signatures are fixed by the fold-3 tests; the bodies return wrong values on purpose
//! (the tests are RED) and the implementer fills them.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::sync::Mutex;

pub(in crate::cpg) const ISSUE: &str = "https://github.com/shoedog/prism/issues/1026";

/// The kind a refusal family maps to, or None when the family has no tripwire.
pub(in crate::cpg) fn kind_for(_family: &str) -> Option<&'static str> {
    None
}

/// The one line written for a kind; names the kind and ISSUE.
pub(in crate::cpg) fn message(_kind: &str) -> String {
    String::new()
}

/// Write the note for `kind` through `write` unless this `seen` set already holds the kind; true
/// when written.
pub(in crate::cpg) fn note_once_per_kind(
    _seen: &Mutex<BTreeSet<String>>,
    _kind: &str,
    _write: impl FnOnce(&str),
) -> bool {
    false
}

/// Called by `prove_slot` with a refusal family: maps it and writes to STDERR once per process and
/// kind (never stdout).
pub(in crate::cpg) fn tripwire(_family: &str) {}

/// cfg(test) accessor: has the process-wide set seen `kind`?
#[cfg(test)]
pub(in crate::cpg) fn seen(_kind: &str) -> bool {
    false
}
