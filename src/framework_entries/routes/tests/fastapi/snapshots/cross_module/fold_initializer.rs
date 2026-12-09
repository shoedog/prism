//! Review fold of #1061, finding 3: an uncertain package initializer must not erase the standalone
//! sequence and slots of an entry that has no import of its own.
//!
//! Reference: base 2f07a1a9c (#1059), read from `git show 2f07a1a9c:.../python/fastapi/snapshots.rs`
//! (a throwaway worktree is not allowed, so this is code reasoning, not a run). The base has no
//! entry replay (`schedule.rs` did not exist) and never reads a package initializer: its only
//! import rule is `barrier_imports`, the imports of the ENTRY FILE itself counted at module run
//! time. `pkg/main.py` below has only `from fastapi import FastAPI` (external, transparent), so the
//! base records no barrier and keeps the app's sequence `["/ok"]` with one slot and no stop.
//! The base claims nothing about the initializer, so rows (a) to (c) assert only that outcome.
//! Row (d): an import in the entry that the base DID refuse (a barrier between the allocation and
//! the registration: stop `setup_order_unproven` at the registration, no slot) and main refuses the
//! same way (run on main).
use super::*;

const OK_APP: &str = "from fastapi import FastAPI\n\
    app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n@app.get(\"/ok\")\ndef ok(): pass\n";

fn assert_base_sequence(label: &str, init: &str) {
    let sources = [
        ("pkg/__init__.py", init),
        ("pkg/optional.py", "X = 1\n"),
        ("pkg/main.py", OK_APP),
    ];
    let snap = run_snapshots(&sources);
    let app = app_in(&sources, "pkg/main.py");
    assert!(
        snap.sequences.contains_key(&app),
        "{label}: the app's sequence is kept"
    );
    assert_eq!(paths(&snap, &app), strs(&["/ok"]), "{label}: the /ok slot");
    assert_eq!(snap.stops.len(), 0, "{label}: no stop: {:?}", snap.stops);
    assert_eq!(snap.rejections.len(), 0, "{label}: no rejection");
}

/// Row (a): `if False: import pkg.optional` in `pkg/__init__.py`. RED on main (sequence lost).
#[test]
fn dead_branch_import_in_the_initializer_keeps_the_entry_sequence() {
    assert_base_sequence("if False", "if False:\n    import pkg.optional\n");
}

/// Row (b): `if TYPE_CHECKING:` in place of `if False:`. RED on main.
#[test]
fn type_checking_import_in_the_initializer_keeps_the_entry_sequence() {
    assert_base_sequence(
        "TYPE_CHECKING",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import pkg.optional\n",
    );
}

/// Row (c): `try: import pkg.optional / except ImportError: pass`. RED on main.
#[test]
fn try_except_import_in_the_initializer_keeps_the_entry_sequence() {
    assert_base_sequence(
        "try/except",
        "try:\n    import pkg.optional\nexcept ImportError:\n    pass\n",
    );
}

/// Control, GREEN on main: a plain completed initializer keeps the sequence (as at the base).
#[test]
fn completed_initializer_keeps_the_entry_sequence() {
    assert_base_sequence("plain import", "import pkg.optional\n");
}

/// Row (d), control, GREEN on main: an import in the entry itself that cannot be replayed
/// (`pkg/optional.py` has a syntax error) between the allocation and the registration. The base
/// refused it as a barrier (stop `setup_order_unproven` at the registration, no slot); main does too.
#[test]
fn unreplayable_import_in_the_entry_keeps_the_base_refusal() {
    let entry = "from fastapi import FastAPI\n\
        app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
        import pkg.optional\n@app.get(\"/ok\")\ndef ok(): pass\n";
    let sources = [
        ("pkg/__init__.py", ""),
        ("pkg/optional.py", "def broken(:\n"),
        ("pkg/main.py", entry),
    ];
    let snap = run_snapshots(&sources);
    let app = app_in(&sources, "pkg/main.py");
    assert_eq!(paths(&snap, &app), Vec::<String>::new(), "no slot");
    let stops: Vec<_> = snap.stops.iter().filter(|s| s.owner == app).collect();
    assert_eq!(stops.len(), 1, "one stop on the app: {:?}", snap.stops);
    assert_eq!(
        (stops[0].index, stops[0].reason.as_str()),
        (0, "setup_order_unproven")
    );
}
