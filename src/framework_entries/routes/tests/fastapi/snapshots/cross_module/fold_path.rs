//! Review fold of #1061, finding 2 (rows only, kept apart so they can be dropped): a package
//! initializer that writes a literal `__path__` can redirect the descendant import, so the
//! indexed `pkg/child.py` is not the module Python loads.
//!
//! Reference run on main (this checkout, 2026-12-08): main completes the initializer and copies
//! the INDEXED child (`/v1/wrong`) onto the local router, with and without the `__path__` write.
//! The barrier expectation is the finding's: a refused mount with the reason existing barrier
//! rows use (`setup`, `setup_order_unproven`, as `import_cycle_withholds_dependent_history`).
use super::*;

const WRONG: &str =
    "from fastapi import APIRouter\nrouter = APIRouter()\n@router.get(\"/wrong\")\ndef w(): pass\n";
const REAL: &str =
    "from fastapi import APIRouter\nrouter = APIRouter()\n@router.get(\"/real\")\ndef r(): pass\n";
const MOUNT: &str = "local.include_router(pkg.child.router, prefix=\"/v1\")";

fn main_source() -> String {
    format!(
        "{HDR}import pkg.child\n{APP_NEW}client = TestClient(app)\nlocal = APIRouter()\n{MOUNT}\n"
    )
}

/// Row: `__path__ = ["alt"]` in the initializer makes the descendant import a barrier. RED on main
/// (it copies `/v1/wrong` from the indexed file).
#[test]
fn literal_path_write_in_the_initializer_makes_the_descendant_import_a_barrier() {
    let main = main_source();
    let sources = [
        ("pkg/__init__.py", "__path__ = [\"alt\"]\n"),
        ("pkg/child.py", WRONG),
        ("alt/child.py", REAL),
        ("main.py", main.as_str()),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "__path__ write",
        &sources,
        &snap,
        ("main.py", MOUNT),
        Some(child_in(&sources, "pkg/child.py")),
        &[("setup", "setup_order_unproven")],
    );
    assert!(
        snap.copies()
            .iter()
            .all(|slot| slot.stored_path != "/v1/wrong"),
        "the indexed child is not copied"
    );
}

/// Control, GREEN on main: no `__path__` write, the copy resolves as today.
#[test]
fn without_a_path_write_the_descendant_import_copies() {
    let main = main_source();
    let sources = [
        ("pkg/__init__.py", ""),
        ("pkg/child.py", WRONG),
        ("alt/child.py", REAL),
        ("main.py", main.as_str()),
    ];
    let snap = run_snapshots(&sources);
    let line = line_of(&sources, "main.py", MOUNT);
    assert_copied(
        "no __path__ write",
        &sources,
        &snap,
        ("main.py", MOUNT),
        (
            owner_in(&sources, "main.py", "local", "APIRouter()", 0),
            child_in(&sources, "pkg/child.py"),
        ),
        Prefix::Literal("/v1".into()),
        &[copy(
            "/v1/wrong",
            "pkg/child.py",
            "@router.get(\"/wrong\")",
            format!("{line}.0"),
        )],
    );
}
