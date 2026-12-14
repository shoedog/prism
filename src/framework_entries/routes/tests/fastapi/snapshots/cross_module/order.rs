//! Order cases of the root schedule (PLAN-OA "Test rows"; DESIGN 12.8 C1, C4, C6, N1 to N4; #1056
//! L15, L30). A copy needs the child's whole history, in execution order, to be proved before the
//! include. RED rows copy; rows marked GREEN-ON-MAIN refuse with an exact reason and pin that a
//! withheld history keeps `setup_order_unproven` (a proved child, unproved history).
use super::*;

const SETUP: (&str, &str) = ("setup", "setup_order_unproven");
const INCLUDE: &str = "app.include_router(router, prefix=\"/v1\")";

fn app_source(before_alloc: &str, after_alloc: &str) -> String {
    format!("from fastapi import FastAPI\n{before_alloc}{APP_NEW}{after_alloc}{INCLUDE}\n")
}

/// Census: 9 of 733 mounts have an import before the allocation (DESIGN F1). RED.
#[test]
fn import_of_the_child_before_the_parent_allocation_copies() {
    let app = app_source("from owner import router\n", "");
    assert_one_copy(
        "import before the app allocation",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        INCLUDE,
        "owner.py",
    );
}

/// Import after the allocation, with the app's own registrations on both sides. RED. Census: the
/// common spelling (YIELD 1a, 274 direct cross-module children).
#[test]
fn import_of_the_child_after_the_parent_allocation_copies() {
    let app = app_source("", "from owner import router\n");
    assert_one_copy(
        "import after the app allocation",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        INCLUDE,
        "owner.py",
    );
}

/// A completed module is transparent: an in-repo import in the CHILD's module, before the
/// allocation or between allocation and registration, is replayed and does not withhold. RED
/// (today the module's own K1 barrier stops `/x`). Census: not counted apart (zero incidence is
/// not claimed; 11 registrations on 1 router sit behind the in-repo barrier, DESIGN F1).
#[test]
fn resolved_import_in_the_childs_module_is_transparent() {
    let before = "import helpers\nfrom fastapi import APIRouter\nrouter = APIRouter()\n\
                  @router.get(\"/x\")\ndef x(): pass\n";
    let between = "from fastapi import APIRouter\nrouter = APIRouter()\nimport helpers\n\
                   @router.get(\"/x\")\ndef x(): pass\n";
    for (label, child) in [("before the allocation", before), ("between", between)] {
        let app = app_source("", "from owner import router\n");
        assert_one_copy(
            label,
            &[
                ("helpers.py", "X = 1\n"),
                ("owner.py", child),
                ("app.py", &app),
            ],
            "app.py",
            INCLUDE,
            "owner.py",
        );
    }
}

/// Repeated import runs the module once: the child holds one `/x`, never two. RED. Census: not
/// counted apart (an application commonly imports a module by two spellings).
#[test]
fn repeated_import_runs_the_module_once() {
    let app = "from fastapi import FastAPI\nimport owner\nfrom owner import router\n\
               from owner import router as again\n\
               app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
               app.include_router(router, prefix=\"/a\")\napp.include_router(again, prefix=\"/b\")\n";
    let sources = [("owner.py", CHILD), ("app.py", app)];
    let snap = run_snapshots(&sources);
    let (first, second) = (
        "app.include_router(router, prefix=\"/a\")",
        "app.include_router(again, prefix=\"/b\")",
    );
    let (l1, l2) = (
        line_of(&sources, "app.py", first),
        line_of(&sources, "app.py", second),
    );
    let pair = (app_in(&sources, "app.py"), child_in(&sources, "owner.py"));
    assert_copied(
        "first",
        &sources,
        &snap,
        ("app.py", first),
        pair.clone(),
        Prefix::Literal("/a".into()),
        &[copy("/a/x", "owner.py", GET_X, format!("{l1}.0"))],
    );
    assert_copied(
        "second",
        &sources,
        &snap,
        ("app.py", second),
        pair,
        Prefix::Literal("/b".into()),
        &[copy("/b/x", "owner.py", GET_X, format!("{l2}.0"))],
    );
    assert_eq!(
        paths(&snap, &child_in(&sources, "owner.py")),
        strs(&["/x"]),
        "the child holds one slot, not one per import"
    );
}

/// A cycle: the child's module imports the module that is still running. The cyclic edge
/// withholds the child's history: proved child, `setup_order_unproven`, no copy. GREEN-ON-MAIN.
/// Census: 0 incidence measured; a constructed order case.
#[test]
fn import_cycle_withholds_dependent_history() {
    let owner = format!("import app\n{CHILD}");
    let app = app_source("from owner import router\n", "");
    let sources = [("owner.py", owner.as_str()), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    assert_refused(
        "cycle",
        &sources,
        &snap,
        ("app.py", INCLUDE),
        Some(child_in(&sources, "owner.py")),
        &[SETUP],
    );
}

/// An unresolved repository import in the child's module: `models` is not a module at the base
/// but an indexed path (`deep/models.py`) ends in it, so it is a repository import with no
/// proved target and withholds the history after it. GREEN-ON-MAIN. Census: 0 (constructed).
#[test]
fn unresolved_repository_import_withholds_dependent_history() {
    let owner = "from fastapi import APIRouter\nrouter = APIRouter()\nfrom models import User\n\
                 @router.get(\"/x\")\ndef x(): pass\n";
    let app = app_source("from owner import router\n", "");
    let sources = [
        ("deep/models.py", "User = 1\n"),
        ("owner.py", owner),
        ("app.py", app.as_str()),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "unresolved import",
        &sources,
        &snap,
        ("app.py", INCLUDE),
        Some(child_in(&sources, "owner.py")),
        &[SETUP],
    );
}

/// L30: an indexed module that did not parse is a barrier, never an external import. The seam
/// carries only parsed files, so this row models "did not parse" as a module with a syntax error;
/// the unparsed-path witness itself is not expressible here (see the report). GREEN-ON-MAIN.
/// Census: 40 unparsed files in 9 applications; 8 (importer, module) pairs hold a stop-free router.
#[test]
fn unparsed_module_withholds_dependent_history() {
    let owner = "from fastapi import APIRouter\nrouter = APIRouter()\nimport helpers\n\
                 @router.get(\"/x\")\ndef x(): pass\n";
    let app = app_source("from owner import router\n", "");
    let sources = [
        ("helpers.py", "def broken(:\n    pass\n"),
        ("owner.py", owner),
        ("app.py", app.as_str()),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "unparsed witness",
        &sources,
        &snap,
        ("app.py", INCLUDE),
        Some(child_in(&sources, "owner.py")),
        &[SETUP],
    );
}

const MID: &str =
    "from fastapi import APIRouter\nmid = APIRouter()\n@mid.get(\"/m\")\ndef m(): pass\n";
const LEAF_INTO_MID: &str =
    "from fastapi import APIRouter\nfrom mid import mid\nfrom leaf import router\n\
     mid.include_router(router, prefix=\"/l\")\n";

const MID_INCLUDE: &str = "app.include_router(mid, prefix=\"/v1\")";

fn foreign_entry(foreign: &str, import_first: bool) -> String {
    let head = format!("from fastapi import FastAPI\nfrom mid import mid\n{APP_NEW}");
    if import_first {
        format!("{head}import {foreign}\n{MID_INCLUDE}\n")
    } else {
        format!("{head}{MID_INCLUDE}\nimport {foreign}\n")
    }
}

/// L15, the snapshot taken BEFORE a foreign write (execution order) stays complete and copies,
/// whether the foreign file sorts before (`aa`) or after (`zz`) the entry: the foreign write is
/// timed against the snapshots around it, not found first by file traversal. RED. Census: 733
/// mounts, 727 cross-module by design (#1056).
#[test]
fn foreign_write_after_the_snapshot_leaves_it_complete_in_both_filename_orders() {
    for foreign in ["aa", "zz"] {
        let extra = format!("{foreign}.py");
        let entry = foreign_entry(foreign, false);
        let sources = [
            ("leaf.py", CHILD),
            ("mid.py", MID),
            (extra.as_str(), LEAF_INTO_MID),
            ("app.py", entry.as_str()),
        ];
        let snap = run_snapshots(&sources);
        let line = line_of(&sources, "app.py", MID_INCLUDE);
        assert_copied(
            &format!("{foreign}: snapshot before the write"),
            &sources,
            &snap,
            ("app.py", MID_INCLUDE),
            (
                app_in(&sources, "app.py"),
                owner_in(&sources, "mid.py", "mid", "APIRouter()", 0),
            ),
            Prefix::Literal("/v1".into()),
            &[copy(
                "/v1/m",
                "mid.py",
                "@mid.get(\"/m\")",
                format!("{line}.0"),
            )],
        );
        let write = mount_of(
            &snap,
            &sources,
            &extra,
            "mid.include_router(router, prefix=\"/l\")",
        );
        assert!(
            !write.reasons.is_empty() && mount_copies(&snap, write).is_empty(),
            "{foreign}: the foreign write stays a refused mount (imported parent): {:?}",
            write.reasons
        );
    }
}

/// L15, the snapshot taken AFTER the foreign write withholds (`setup_order_unproven`, proved
/// child, unproved history), in both filename orders. GREEN-ON-MAIN.
#[test]
fn foreign_write_before_the_snapshot_withholds_it_in_both_filename_orders() {
    for foreign in ["aa", "zz"] {
        let extra = format!("{foreign}.py");
        let entry = foreign_entry(foreign, true);
        let sources = [
            ("leaf.py", CHILD),
            ("mid.py", MID),
            (extra.as_str(), LEAF_INTO_MID),
            ("app.py", entry.as_str()),
        ];
        let snap = run_snapshots(&sources);
        assert_refused(
            &format!("{foreign}: snapshot after the write"),
            &sources,
            &snap,
            ("app.py", MID_INCLUDE),
            Some(owner_in(&sources, "mid.py", "mid", "APIRouter()", 0)),
            &[SETUP],
        );
    }
}

/// Two entries share one child and are replayed apart: an unresolved repository import before the
/// shared import withholds ONE entry's history, the other copies, in either filename order.
/// RED (the good entry's copy; the withheld one is GREEN-ON-MAIN). Census: 142 O-A mounts over
/// 11 applications; sharing is not counted apart.
#[test]
fn two_entries_sharing_a_child_are_isolated_in_both_filename_orders() {
    for (bad, good) in [("a.py", "b.py"), ("b.py", "a.py")] {
        let bad_source = format!(
            "from fastapi import FastAPI\nimport mod_dep\nfrom shared import router\n{APP_NEW}\
             app.include_router(router, prefix=\"/bad\")\n"
        );
        let good_source = format!(
            "from fastapi import FastAPI\nfrom shared import router\n{APP_NEW}\
             app.include_router(router, prefix=\"/good\")\n"
        );
        let sources = [
            ("deep/mod_dep.py", "X = 1\n"),
            ("shared.py", CHILD),
            (bad, bad_source.as_str()),
            (good, good_source.as_str()),
        ];
        let snap = run_snapshots(&sources);
        let shared = child_in(&sources, "shared.py");
        assert_refused(
            &format!("{bad} withheld"),
            &sources,
            &snap,
            (bad, "app.include_router(router, prefix=\"/bad\")"),
            Some(shared.clone()),
            &[SETUP],
        );
        let include = "app.include_router(router, prefix=\"/good\")";
        let line = line_of(&sources, good, include);
        assert_copied(
            &format!("{good} copies"),
            &sources,
            &snap,
            (good, include),
            (app_in(&sources, good), shared),
            Prefix::Literal("/good".into()),
            &[copy("/good/x", "shared.py", GET_X, format!("{line}.0"))],
        );
        assert_eq!(snap.copies().len(), 1, "{bad}/{good}: one copy in all");
    }
}

/// N3 (invalid include prefix) now reaches a certified child from a completed scheduled module:
/// DESIGN replacement "N3 ... can also use a distinct certified APIRouter from a completed
/// scheduled module". The mount carries no reason, nothing is copied, and the rejection is
/// recorded at the include with the app. RED (today the mount is `setup_order_unproven` and no
/// rejection is recorded). Census: 0 incidence (constructed; 0 bad prefixes in the census).
#[test]
fn invalid_include_prefix_rejects_for_a_scheduled_child() {
    let app = "from fastapi import FastAPI\nfrom owner import router\n\
               app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
               app.include_router(router, prefix=\"v1\")\n";
    let sources = [("owner.py", CHILD), ("app.py", app)];
    let snap = run_snapshots(&sources);
    let include = "app.include_router(router, prefix=\"v1\")";
    let mount = mount_of(&snap, &sources, "app.py", include);
    assert_eq!(mount.reasons, vec![], "N3 writes no mount reason");
    assert_eq!(mount.child, Some(child_in(&sources, "owner.py")));
    assert_eq!(mount.prefix, Prefix::Literal("v1".into()));
    assert_eq!(mount_copies(&snap, mount).len(), 0, "nothing copied");
    assert_eq!(
        snap.rejections.len(),
        1,
        "one rejection: {:?}",
        snap.rejections
    );
    assert_eq!(
        snap.rejections[0].site,
        site_of(&sources, "app.py", (include, 0))
    );
    assert_eq!(snap.rejections[0].app, Some(app_in(&sources, "app.py")));
    assert_eq!(snap.rejections[0].reason, "unsupported_registration");
}

/// N2 in the child's module ends that module's replay at the constructor; the cutoff reaches the
/// importer waiting on it: the include is recorded with its certified child, nothing is copied,
/// the history is withheld (`setup_order_unproven`), and the one rejection stays at the
/// constructor (no app: no include of it in its own module). GREEN-ON-MAIN. Census: 0.
#[test]
fn child_module_cutoff_reaches_the_waiting_importer() {
    let owner = "from fastapi import APIRouter\nrouter = APIRouter(prefix=\"/feed/\")\n\
                 @router.get(\"/x\")\ndef x(): pass\n";
    let app = app_source("from owner import router\n", "");
    let sources = [("owner.py", owner), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    assert_refused(
        "N2 in the child's module",
        &sources,
        &snap,
        ("app.py", INCLUDE),
        Some(owner_in(
            &sources,
            "owner.py",
            "router",
            "APIRouter(prefix",
            0,
        )),
        &[SETUP],
    );
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
    assert_eq!(
        snap.rejections[0].site,
        site_of(&sources, "owner.py", ("APIRouter(prefix=\"/feed/\")", 0))
    );
    assert_eq!(
        snap.rejections[0].app, None,
        "no app includes it in its own module"
    );
}

const REGISTER_ON_SHARED: &str =
    "from owner import router\n@router.get('/extra')\ndef extra(): pass\n";
const MOUNT_ON_SHARED: &str =
    "from owner import router\nfrom leaf import router as leaf\nrouter.include_router(leaf)\n";
const IMPORT_PLUGIN: &str = "import plugin";
const LATER_MOUNT: &str = "app.include_router(router, prefix=\"/after\")";

fn mounts_around_import() -> String {
    format!(
        "from fastapi import FastAPI\nfrom owner import router\n{APP_NEW}\
         app.include_router(router, prefix=\"/before\")\n{IMPORT_PLUGIN}\n{LATER_MOUNT}\n"
    )
}

#[test]
fn replayed_import_with_a_shared_router_write_stops_at_the_import() {
    let app = mounts_around_import();
    for (plugin, extra) in [
        (REGISTER_ON_SHARED, "pass\n"),
        ("import extra\n", REGISTER_ON_SHARED),
        (MOUNT_ON_SHARED, "pass\n"),
        (
            "from owner import router\nrouter.routes.clear()\n",
            "pass\n",
        ),
    ] {
        let sources = [
            ("owner.py", CHILD),
            ("app.py", app.as_str()),
            ("plugin.py", plugin),
            ("extra.py", extra),
            ("leaf.py", CHILD),
        ];
        let snap = run_snapshots(&sources);
        let child = child_in(&sources, "owner.py");
        assert_eq!(paths(&snap, &child), strs(&["/x"]), "proved prefix");
        assert_eq!(
            paths(&snap, &app_in(&sources, "app.py")),
            strs(&["/before/x"])
        );
        assert_refused(
            "mount after the import",
            &sources,
            &snap,
            ("app.py", LATER_MOUNT),
            Some(child.clone()),
            &[SETUP],
        );
        let stops: Vec<_> = snap
            .stops
            .iter()
            .filter(|stop| stop.owner == child)
            .collect();
        assert_eq!(stops.len(), 1, "{plugin:?}: one stop on the shared router");
        assert_eq!(stops[0].index, 1, "stop follows the proved prefix");
        assert_eq!(
            stops[0].site,
            site_of(&sources, "app.py", (IMPORT_PLUGIN, 0))
        );
        assert_eq!(stops[0].reason, SETUP.1);
    }
}

#[test]
fn replayed_import_without_a_shared_router_write_keeps_both_slots() {
    let app = mounts_around_import();
    let sources = [
        ("owner.py", CHILD),
        ("app.py", app.as_str()),
        ("plugin.py", "from owner import router\n"),
    ];
    let snap = run_snapshots(&sources);
    assert_eq!(
        paths(&snap, &app_in(&sources, "app.py")),
        strs(&["/before/x", "/after/x"])
    );
    assert!(snap.stops.is_empty(), "{:?}", snap.stops);
}

#[test]
fn n1_after_an_import_requires_proved_replay_without_shared_router_writes() {
    const INCLUDE: &str = "app.include_router(router, router=router)";
    let app = format!(
        "from fastapi import FastAPI\nfrom owner import router\n{APP_NEW}\
         {IMPORT_PLUGIN}\n{INCLUDE}\n@app.get('/later')\ndef later(): pass\n"
    );
    let guarded = "if enabled:\n    import extra\n";
    let partial = format!("{REGISTER_ON_SHARED}{guarded}");
    let unrelated = REGISTER_ON_SHARED.replace("from owner", "from leaf");
    for (label, plugin, rejected, shared_stop) in [
        ("clean replay", "from owner import router\n", true, false),
        ("unrelated write", unrelated.as_str(), true, false),
        ("guarded dependency", guarded, false, false),
        (
            "incomplete replay after a write",
            partial.as_str(),
            false,
            false,
        ),
        ("shared router write", REGISTER_ON_SHARED, false, true),
        ("transitive write", "import extra\n", false, true),
    ] {
        let sources = [
            ("owner.py", CHILD),
            ("app.py", app.as_str()),
            ("plugin.py", plugin),
            ("extra.py", REGISTER_ON_SHARED),
            ("leaf.py", CHILD),
        ];
        let snap = run_snapshots(&sources);
        let app = app_in(&sources, "app.py");
        let include = site_of(&sources, "app.py", (INCLUDE, 0));
        assert!(paths(&snap, &app).is_empty(), "{label}: no later slot");
        let shared = child_in(&sources, "owner.py");
        assert_eq!(
            snap.stops.iter().any(|stop| stop.owner == shared),
            shared_stop,
            "{label}: shared router stop"
        );
        assert_eq!(
            snap.rejections.len(),
            usize::from(rejected),
            "{label}: {:?}",
            snap.rejections
        );
        if rejected {
            assert_eq!(snap.rejections[0].site, include);
            assert_eq!(snap.rejections[0].app, Some(app));
        } else {
            let stops: Vec<_> = snap.stops.iter().filter(|stop| stop.owner == app).collect();
            assert_eq!(stops.len(), 1, "{label}: one stop on the parent");
            assert_eq!(stops[0].site, include);
            assert_eq!(stops[0].reason, SETUP.1);
        }
    }
}
