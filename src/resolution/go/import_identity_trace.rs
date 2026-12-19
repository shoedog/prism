//! The `go_import_identity` block of `call-stats` (go-calls slice 1, PR 1b; #1088), written
//! only under `PRISM_GO_IMPORT_TRACE=1`, so default output is unchanged. It counts the index
//! (directories, specs) and the class of every Go `q.F()` site against the legacy matcher's
//! outcome on the same site, so the movement PR 1c will make is known before it is made.
//! Under the same switch, the first site of each NameOnly reason, and the first unreadable
//! alias literal, writes one stderr line naming #1088 per process (6a.8's tripwire rule).

use crate::call_graph::CallGraph;
use serde_json::{json, Value};

/// The switch that writes the block and the tripwire lines.
pub(crate) const TRACE_ENV: &str = "PRISM_GO_IMPORT_TRACE";

pub(crate) fn trace_enabled() -> bool {
    std::env::var(TRACE_ENV).as_deref() == Ok("1")
}

/// The block, from the graph's serialized state only.
pub(crate) fn trace_block(_cg: &CallGraph) -> Value {
    json!({}) // RED: PR 1b
}
