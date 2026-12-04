//! Stderr notes for the deferred route-model shapes of issue #1028 (lane 10): one line per
//! process and kind, written where the walker meets the shape. No edge, label, counter or cache
//! entry changes; a note is produced when a file's DFG is built, so a cache hit is silent.
use std::io::Write;
use std::sync::Mutex;

pub(super) fn note(kind: &'static str) {
    static SEEN: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&kind) {
        seen.push(kind);
        let _ = writeln!(std::io::stderr(), "prism: element recall met a {kind} shape (deferred limit, see https://github.com/shoedog/prism/issues/1028)");
    }
}
