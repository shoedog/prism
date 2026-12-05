//! cp2a closing-round regressions (DESIGN 12.8, F1, F2, F5): a native failure that ends a module's
//! replay must withhold every later slot, as the previous head did. RED on 531b2c54d (the round that
//! tightened the barrier and inert rules; by the reviewers' reading of its code): the r1 barrier row,
//! r2a, r2c, r2d and the r2b `True | False` row. GUARDS, green there and here: the r2b
//! `include_in_schema=True` and `=False` rows (a bare `true`/`false` was already inert) and every
//! control.
use super::*;

const MODELS: (&str, &str) = ("core/models.py", "User = 1\n");
const FOR_IMPORT: &str = "for i in range(1):\n    from core.models import User\n";

fn run(sources: &[(&str, &str)]) -> Snapshots {
    collect_snapshots(&parsed(sources))
}

/// Whether any sequence, copies included, carries the `/later` route of the fresh router.
fn later_anywhere(snap: &Snapshots) -> bool {
    snap.sequences
        .values()
        .flatten()
        .any(|slot| slot.stored_path.ends_with("/later"))
}

// ---- R1: a duplicate `router` argument raises at the include and ends the replay -------------------

const R1_HEAD: &str = "from fastapi import APIRouter, FastAPI\n\
                       app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
                       r = APIRouter()\ndef h(): pass\nr.add_api_route(\"/x\", h)\n";
const R1_TAIL: &str = "other = APIRouter()\n@other.get(\"/later\")\ndef q(): pass\n\
                       app.include_router(other)\n";

fn r1(barrier: &str, include: &str) -> (Snapshots, String) {
    let source = format!("{R1_HEAD}{barrier}{include}\n{R1_TAIL}");
    (run(&[MODELS, other(), ("app.py", &source)]), source)
}

#[test]
fn r1_duplicate_router_argument_after_a_barrier_ends_the_replay() {
    let (snap, _) = r1(
        "from core.models import User\n",
        "app.include_router(r, router=r)",
    );
    assert!(
        !later_anywhere(&snap),
        "the module's replay ends at the include: no /later slot or copy, got {:?}",
        snap.sequences
            .values()
            .flatten()
            .map(|s| s.stored_path.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn r1_control_duplicate_router_argument_without_a_barrier_ends_the_replay() {
    let (snap, _) = r1("", "app.include_router(r, router=r)");
    assert!(!later_anywhere(&snap), "no /later slot or copy");
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r1_control_single_argument_include_keeps_later() {
    for (label, barrier) in [
        ("no barrier", ""),
        ("barrier", "from core.models import User\n"),
    ] {
        let (snap, source) = r1(barrier, "app.include_router(r)");
        let sources = [MODELS, other(), ("app.py", source.as_str())];
        let other_router = owner(&sources, "app.py", "other", "APIRouter()", 1);
        assert_eq!(
            paths(&snap, &other_router),
            strs(&["/later"]),
            "{label}: the later router keeps its slot"
        );
    }
}

// ---- R2: an invalid prefix raises at construction and ends the replay ---------------------------------

/// `bad = APIRouter(<args>)`, then a fresh router `other` with `/later`.
fn r2(pre: &str, args: &str) -> (Snapshots, RouterId) {
    let source = format!(
        "from fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}{pre}bad = APIRouter({args})\n\
         other = APIRouter()\n@other.get(\"/later\")\ndef q(): pass\n"
    );
    let sources = [MODELS, other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    let id = owner(&sources, "app.py", "other", "APIRouter()", 0);
    (snap, id)
}

fn r2_failure(label: &str, pre: &str, args: &str) -> Snapshots {
    let (snap, _) = r2(pre, args);
    assert!(
        !later_anywhere(&snap),
        "{label}: construction raises, so /later has no slot"
    );
    snap
}

fn r2_control(label: &str, pre: &str, args: &str) {
    let (snap, id) = r2(pre, args);
    assert_eq!(
        paths(&snap, &id),
        strs(&["/later"]),
        "{label}: a valid prefix keeps /later"
    );
}

#[test]
fn r2a_invalid_prefix_after_a_module_level_for_import_withholds_later() {
    r2_failure("for import", FOR_IMPORT, "prefix=\"bad\"");
}

#[test]
fn r2a_control_valid_prefix_after_a_module_level_for_import_keeps_later() {
    r2_control("for import", FOR_IMPORT, "prefix=\"/ok\"");
}

#[test]
fn r2b_invalid_prefix_with_include_in_schema_true_withholds_later() {
    let snap = r2_failure("true", "", "prefix=\"bad\", include_in_schema=True");
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r2b_invalid_prefix_with_include_in_schema_false_withholds_later() {
    let snap = r2_failure("false", "", "prefix=\"bad\", include_in_schema=False");
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r2b_invalid_prefix_with_include_in_schema_binary_operator_withholds_later() {
    let snap = r2_failure(
        "binary",
        "",
        "prefix=\"bad\", include_in_schema=True | False",
    );
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r2b_control_valid_prefix_with_include_in_schema_keeps_later() {
    r2_control("true", "", "prefix=\"/ok\", include_in_schema=True");
    r2_control("false", "", "prefix=\"/ok\", include_in_schema=False");
}

#[test]
fn r2c_invalid_prefix_with_an_empty_depends_withholds_later() {
    let snap = r2_failure("depends", "", "prefix=\"bad\", dependencies=[Depends()]");
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r2c_control_valid_prefix_with_an_empty_depends_keeps_later() {
    r2_control("depends", "", "prefix=\"/ok\", dependencies=[Depends()]");
}

#[test]
fn r2d_invalid_prefix_with_responses_none_withholds_later() {
    let snap = r2_failure("responses", "", "prefix=\"bad\", responses=None");
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
}

#[test]
fn r2d_control_valid_prefix_with_responses_none_keeps_later() {
    r2_control("responses", "", "prefix=\"/ok\", responses=None");
}
