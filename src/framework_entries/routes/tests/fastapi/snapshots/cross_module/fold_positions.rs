//! Review fold of #1061, finding 1: a refused include earlier in a parent's setup can shift the
//! position of the next copy. Native FastAPI installs `/first/x` at position 0 and `/second/x` at
//! position 1; main copies `/second/x` as the parent's slot 0 with no stop.
//!
//! Reference run on main (this checkout, 2026-12-08): the SAME input with the application NOT
//! escaped gives the SAME outcome (a copy `/second/x` at slot 0, no stop, no rejection), for a
//! local `APIRouter` parent and for the app itself as parent. So the defect is not specific to an
//! escaped entry. The parity rows pin the POST-FIX outcome (a stop on the local router, no
//! unmarked slot 0) as their hard-coded reference: they are not green on main (main gives the
//! unfixed outcome above) and pass once the copy-path fix (`stop_after_refused_write`) is in, as
//! at head 0bc500ec8. The `*_does_not_claim_position_zero` rows state the native FastAPI order
//! from the review finding. The no-refused-include controls are GREEN everywhere.
//!
//! Second finding: the same shift applies to a later DIRECT registration on the router
//! (`@local.get("/y")`), pushed by the direct-registration branch of the replay rather than the
//! copy path. The `direct_registration_*` rows pin that branch.
use super::*;

const LOCAL: &str = "local = APIRouter()\n";
const SECOND: &str = "local.include_router(router, prefix=\"/second\")";

/// The entry: the child is imported, a local router receives `refused` (when not empty) and then
/// the literal `/second` include. `escape` is a statement that escapes the application.
fn entry(escape: &str, refused: &str) -> String {
    format!("{HDR}from leaf import router\n{APP_NEW}{escape}{LOCAL}{refused}{SECOND}\n")
}

const VARIABLE_PREFIX: &str = "first = \"/first\"\nlocal.include_router(router, prefix=first)\n";
const GUARDED: &str =
    "import sys\nif sys.argv:\n    local.include_router(router, prefix=\"/first\")\n";
const NOT_ESCAPED: &str = "";
const ESCAPED: &str = "client = TestClient(app)\n";

fn local_in(sources: &[(&str, &str)]) -> RouterId {
    owner_in(sources, "main.py", "local", "APIRouter()", 0)
}

/// What the replay says about the second include: the copies it exposes on `local`, whether the
/// parent's sequence holds a stop, and the refusal reasons of the first (refused) include.
fn outcome(snap: &Snapshots, sources: &[(&str, &str)]) -> (Vec<String>, usize, usize, usize) {
    let local = local_in(sources);
    (
        paths(snap, &local),
        snap.stops.iter().filter(|s| s.owner == local).count(),
        snap.rejections.len(),
        snap.copies().len(),
    )
}

/// True when the snapshot exposes `/second/x` as the parent's first slot with nothing marking the
/// sequence unproven: the claim native FastAPI contradicts once an earlier include is refused.
fn claims_position_zero(snap: &Snapshots, sources: &[(&str, &str)]) -> bool {
    let local = local_in(sources);
    snap.seq(&local)
        .first()
        .is_some_and(|slot| slot.stored_path == "/second/x")
        && !snap.stops.iter().any(|stop| stop.owner == local)
}

/// Row (a), parity: an escaped entry and the unescaped reference give the same outcome for a
/// variable-prefix refused include. The parity holds before and after the fix; the hard-coded
/// reference outcome is the post-fix one.
#[test]
fn variable_prefix_refused_include_escaped_entry_matches_unescaped_reference() {
    let escaped = entry(ESCAPED, VARIABLE_PREFIX);
    let plain = entry(NOT_ESCAPED, VARIABLE_PREFIX);
    let (se, sp) = (
        [("leaf.py", CHILD), ("main.py", escaped.as_str())],
        [("leaf.py", CHILD), ("main.py", plain.as_str())],
    );
    let (got, want) = (
        outcome(&run_snapshots(&se), &se),
        outcome(&run_snapshots(&sp), &sp),
    );
    assert_eq!(
        want,
        (strs(&[]), 1, 0, 0),
        "reference after the fix: the refused include leaves a stop and no unmarked slot 0"
    );
    assert_eq!(got, want, "escaped entry == unescaped reference");
    let snap = run_snapshots(&se);
    let first = mount_of(
        &snap,
        &se,
        "main.py",
        "local.include_router(router, prefix=first)",
    );
    assert_eq!(
        first.reasons,
        vec![("prefix", "variable_prefix".to_string())]
    );
}

/// Row (a): the refused first include must not leave `/second/x` as an unmarked slot 0.
/// RED on main (finding 1): native FastAPI has `/first/x` at 0 and `/second/x` at 1.
#[test]
fn variable_prefix_refused_include_does_not_claim_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped reference", NOT_ESCAPED)] {
        let main = entry(escape, VARIABLE_PREFIX);
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        assert!(
            !claims_position_zero(&snap, &sources),
            "{label}: `/second/x` is exposed as slot 0 with no stop after a refused include: {:?}",
            snap.seq(&local_in(&sources))
                .iter()
                .map(|s| (&s.stored_path, &s.position))
                .collect::<Vec<_>>()
        );
    }
}

/// Row (b), parity: a guard-refused include (`setup_guard_unproven`) in place of the variable
/// prefix. The parity holds before and after the fix; the hard-coded reference outcome is the
/// post-fix one.
#[test]
fn guard_refused_include_escaped_entry_matches_unescaped_reference() {
    let escaped = entry(ESCAPED, GUARDED);
    let plain = entry(NOT_ESCAPED, GUARDED);
    let (se, sp) = (
        [("leaf.py", CHILD), ("main.py", escaped.as_str())],
        [("leaf.py", CHILD), ("main.py", plain.as_str())],
    );
    let (got, want) = (
        outcome(&run_snapshots(&se), &se),
        outcome(&run_snapshots(&sp), &sp),
    );
    assert_eq!(
        want,
        (strs(&[]), 1, 0, 0),
        "reference after the fix: the refused include leaves a stop and no unmarked slot 0"
    );
    assert_eq!(got, want, "escaped entry == unescaped reference");
    let snap = run_snapshots(&se);
    let first = mount_of(
        &snap,
        &se,
        "main.py",
        "local.include_router(router, prefix=\"/first\")",
    );
    assert_eq!(
        first.reasons,
        vec![("setup", "setup_guard_unproven".to_string())]
    );
}

/// Row (b): same property as (a) with a guard-refused include. RED on main (finding 1).
#[test]
fn guard_refused_include_does_not_claim_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped reference", NOT_ESCAPED)] {
        let main = entry(escape, GUARDED);
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        assert!(
            !claims_position_zero(&snap, &sources),
            "{label}: `/second/x` is exposed as slot 0 with no stop after a guard-refused include"
        );
    }
}

/// Row (c), control: no refused include, so position 0 stays. GREEN on main.
#[test]
fn without_a_refused_include_the_copy_keeps_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped", NOT_ESCAPED)] {
        let main = entry(escape, "");
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        let line = line_of(&sources, "main.py", SECOND);
        assert_copied(
            label,
            &sources,
            &snap,
            ("main.py", SECOND),
            (local_in(&sources), child_in(&sources, "leaf.py")),
            Prefix::Literal("/second".into()),
            &[copy("/second/x", "leaf.py", GET_X, format!("{line}.0"))],
        );
        assert!(
            claims_position_zero(&snap, &sources),
            "{label}: slot 0, no stop"
        );
    }
}

// ---- Direct registrations after a refused include (reviewer finding) ----

const DIRECT: &str = "@local.get(\"/y\")\ndef y(): pass";

/// The entry: a local router receives `refused` (when not empty), then a direct registration.
fn direct_entry(escape: &str, refused: &str) -> String {
    format!("{HDR}from leaf import router\n{APP_NEW}{escape}{LOCAL}{refused}{DIRECT}\n")
}

/// True when `/y` is the parent's first slot with nothing marking the sequence unproven: the
/// claim native FastAPI contradicts once an earlier include is refused (`/first/x` is at 0).
fn direct_claims_position_zero(snap: &Snapshots, sources: &[(&str, &str)]) -> bool {
    let local = local_in(sources);
    snap.seq(&local)
        .first()
        .is_some_and(|slot| slot.stored_path == "/y")
        && !snap.stops.iter().any(|stop| stop.owner == local)
}

fn direct_slots(snap: &Snapshots, sources: &[(&str, &str)]) -> Vec<(String, String)> {
    snap.seq(&local_in(sources))
        .iter()
        .map(|s| (s.stored_path.clone(), format!("{:?}", s.position)))
        .collect()
}

/// Row (a): a variable-prefix refused include, then a direct registration on the same router. The
/// registration must not be an unmarked slot 0. RED on main/head (reviewer finding).
#[test]
fn direct_registration_after_variable_prefix_refused_include_does_not_claim_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped reference", NOT_ESCAPED)] {
        let main = direct_entry(escape, VARIABLE_PREFIX);
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        assert!(
            !direct_claims_position_zero(&snap, &sources),
            "{label}: `/y` is exposed as slot 0 with no stop after a refused include: {:?}",
            direct_slots(&snap, &sources)
        );
    }
}

/// Row (b): same with a guard-refused include. RED on main/head (reviewer finding).
#[test]
fn direct_registration_after_guard_refused_include_does_not_claim_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped reference", NOT_ESCAPED)] {
        let main = direct_entry(escape, GUARDED);
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        assert!(
            !direct_claims_position_zero(&snap, &sources),
            "{label}: `/y` is exposed as slot 0 with no stop after a guard-refused include: {:?}",
            direct_slots(&snap, &sources)
        );
    }
}

/// Row (c), control: no refused include, so a direct registration keeps slot 0. GREEN on main.
#[test]
fn direct_registration_without_a_refused_include_keeps_position_zero() {
    for (label, escape) in [("escaped", ESCAPED), ("unescaped", NOT_ESCAPED)] {
        let main = direct_entry(escape, "");
        let sources = [("leaf.py", CHILD), ("main.py", main.as_str())];
        let snap = run_snapshots(&sources);
        assert!(
            direct_claims_position_zero(&snap, &sources),
            "{label}: `/y` should be slot 0 with no stop: {:?}",
            direct_slots(&snap, &sources)
        );
    }
}
