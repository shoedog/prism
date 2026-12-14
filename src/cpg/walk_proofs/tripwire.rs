//! Stderr tripwires for the refusal families deferred to issue 1026 (lane 8, I-walk PR 3 fold 3).
//! A refusal of one of these shapes writes one note per process and kind, to stderr only, so a
//! real run shows when the deferred limit is hit. Nothing here changes a verdict.

use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};

pub(in crate::cpg) const ISSUE: &str = "https://github.com/shoedog/prism/issues/1026";

/// The refusal families that have a tripwire; the kind is the family name.
const KINDS: [&str; 5] = [
    "non_builtin_decorator",
    "callee_shape",
    "go_method_expression",
    "later_spread_aborts",
    "destructure_proto_key",
];

/// The kind a refusal family maps to, or None when the family has no tripwire.
pub(in crate::cpg) fn kind_for(family: &str) -> Option<&'static str> {
    KINDS.into_iter().find(|kind| *kind == family)
}

/// The one line written for a kind; names the kind and ISSUE.
pub(in crate::cpg) fn message(kind: &str) -> String {
    format!("prism: taint walk proof refused a `{kind}` shape (deferred limit, see {ISSUE})")
}

/// Write the note for `kind` through `write` unless this `seen` set already holds the kind; true
/// when written.
pub(in crate::cpg) fn note_once_per_kind(
    seen: &Mutex<BTreeSet<String>>,
    kind: &str,
    write: impl FnOnce(&str),
) -> bool {
    let first = seen
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(kind.to_string());
    if first {
        write(&message(kind));
    }
    first
}

/// Write `line` and a newline to `out`; a failing writer (closed stderr) is ignored, never a panic.
pub(in crate::cpg) fn write_best_effort(out: &mut impl std::io::Write, line: &str) {
    let _ = writeln!(out, "{line}");
}

fn process_seen() -> &'static Mutex<BTreeSet<String>> {
    static SEEN: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    SEEN.get_or_init(Mutex::default)
}

/// Called by `prove_slot` with a refusal family: maps it and writes to STDERR once per process and
/// kind (never stdout).
pub(in crate::cpg) fn tripwire(family: &str) {
    if let Some(kind) = kind_for(family) {
        note_once_per_kind(process_seen(), kind, |line| {
            write_best_effort(&mut std::io::stderr().lock(), line)
        });
    }
}

/// cfg(test) accessor: has the process-wide set seen `kind`?
#[cfg(test)]
pub(in crate::cpg) fn seen(kind: &str) -> bool {
    process_seen()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains(kind)
}
