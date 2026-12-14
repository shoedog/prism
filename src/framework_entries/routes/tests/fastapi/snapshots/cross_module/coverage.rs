//! Entry selection, import barriers, and replay projection at their refusal boundaries.
use super::super::super::super::super::receivers::{index_fastapi, EntryKind};
use super::*;

const INCLUDE: &str = "app.include_router(router, prefix=\"/v1\")";
const SETUP: (&str, &str) = ("setup", "setup_order_unproven");
const CHILD_UNPROVEN: (&str, &str) = ("child", "mount_child_unproven");

fn indexed(sources: &[(&str, &str)], paths: &[&str], entry: Option<&str>) -> Snapshots {
    let files = parsed(sources);
    let entry = entry.map(|entry| EntryKind::parse(entry).unwrap());
    let bindings = index_fastapi(&files, paths.iter().copied(), entry.as_ref());
    collect_bound_snapshots(&bindings, 65_536)
}

#[test]
fn explicit_entry_resolves_only_its_module_and_base() {
    let source = format!("{HDR}from child import router\n{APP_NEW}{INCLUDE}\n");
    for (entry, child) in [("entry.py", "child.py"), ("src/entry.py", "src/child.py")] {
        let sources = [
            (entry, source.as_str()),
            (child, CHILD),
            ("notentry.py", "pass\n"),
            ("src_other/other.py", source.as_str()),
        ];
        let snap = indexed(&sources, &[], Some("entry:app"));
        let line = line_of(&sources, entry, INCLUDE);
        assert_copied(
            entry,
            &sources,
            &snap,
            (entry, INCLUDE),
            (app_in(&sources, entry), child_in(&sources, child)),
            lit("/v1"),
            &[copy("/v1/x", child, GET_X, format!("{line}.0"))],
        );
        let other = mount_of(&snap, &sources, "src_other/other.py", INCLUDE);
        let (expected_child, reason) = if entry == "entry.py" {
            (Some(child_in(&sources, child)), SETUP)
        } else {
            (None, CHILD_UNPROVEN)
        };
        assert_eq!(other.child, expected_child);
        assert_eq!(other.reasons, [(reason.0, reason.1.to_owned())]);
        assert!(mount_copies(&snap, other).is_empty());
    }

    let sources = [
        ("src/entry.py", source.as_str()),
        ("other/entry.py", "pass\n"),
        ("child.py", CHILD),
    ];
    let snap = indexed(&sources, &[], Some("entry:app"));
    assert_refused(
        "ambiguous entry",
        &sources,
        &snap,
        ("src/entry.py", INCLUDE),
        Some(child_in(&sources, "child.py")),
        &[SETUP],
    );
}

#[test]
fn inventory_only_import_withholds_order() {
    let source = format!("{HDR}from child import router\n{APP_NEW}import helpers\n{INCLUDE}\n");
    let sources = [("entry.py", source.as_str()), ("child.py", CHILD)];
    let snap = indexed(&sources, &["helpers.py"], Some("entry:app"));
    assert_refused(
        "indexed module has no parsed tree",
        &sources,
        &snap,
        ("entry.py", INCLUDE),
        Some(child_in(&sources, "child.py")),
        &[SETUP],
    );
    assert_one_copy("external import", &sources, "entry.py", INCLUDE, "child.py");
}

#[test]
fn initializer_reads_an_earlier_member_and_loads_a_submodule() {
    // `from pkg import ready, child` outside the package initializer: `ready` is the
    // initializer's one earlier binding (read), `child` is no member, so it loads pkg.child.
    let source = format!(
        "{HDR}from pkg.child import router\nfrom pkg import ready, child\n{APP_NEW}{INCLUDE}\n"
    );
    let sources = [
        ("pkg/entry.py", source.as_str()),
        ("pkg/__init__.py", "ready = True\n"),
        ("pkg/child.py", CHILD),
    ];
    assert_one_copy(
        "initializer import",
        &sources,
        "pkg/entry.py",
        INCLUDE,
        "pkg/child.py",
    );
}

#[test]
fn initializer_rebinding_its_own_member_import_is_unproven() {
    // `ready` has two binding sites in the initializer (assignment and the import), so the
    // certificate refuses the member read.
    let source = format!("{HDR}from pkg.child import router\n{APP_NEW}{INCLUDE}\n");
    let sources = [
        ("pkg/entry.py", source.as_str()),
        (
            "pkg/__init__.py",
            "ready = True\nfrom . import ready, child\n",
        ),
        ("pkg/child.py", CHILD),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "initializer rebinds ready",
        &sources,
        &snap,
        ("pkg/entry.py", INCLUDE),
        Some(child_in(&sources, "pkg/child.py")),
        &[SETUP],
    );
}

#[test]
fn relative_import_above_inferred_base_requires_the_full_entry_name() {
    let source = format!(
        "{HDR}{APP_NEW}router = APIRouter()\n{GET_X}\ndef x(): pass\n\
         from ..shared import marker\n{INCLUDE}\n"
    );
    let entry = "src/pkg/entry.py";
    let sources = [
        (entry, source.as_str()),
        ("src/pkg/__init__.py", ""),
        ("src/shared.py", "marker = True\n"),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "the inferred base puts the relative import above the package",
        &sources,
        &snap,
        (entry, INCLUDE),
        Some(child_in(&sources, entry)),
        &[SETUP],
    );

    let snap = indexed(&sources, &[], Some("src.pkg.entry:app"));
    let line = line_of(&sources, entry, INCLUDE);
    assert_copied(
        "the qualified name makes src a namespace package",
        &sources,
        &snap,
        (entry, INCLUDE),
        (app_in(&sources, entry), child_in(&sources, entry)),
        lit("/v1"),
        &[copy("/v1/x", entry, GET_X, format!("{line}.0"))],
    );
}

#[test]
fn wildcard_and_dynamic_package_members_withhold_order() {
    let source =
        format!("{HDR}from child import router\n{APP_NEW}from pkg import ready\n{INCLUDE}\n");
    for init in [
        "from math import *\nready = True\n",
        "ready = True\ndef __getattr__(name): raise AttributeError(name)\n",
    ] {
        let sources = [
            ("entry.py", source.as_str()),
            ("pkg/__init__.py", init),
            ("child.py", CHILD),
        ];
        let snap = run_snapshots(&sources);
        assert_refused(
            init,
            &sources,
            &snap,
            ("entry.py", INCLUDE),
            Some(child_in(&sources, "child.py")),
            &[SETUP],
        );
    }
}

#[test]
fn imported_child_rejects_local_alias_and_second_forward() {
    for (import, bridge, init, second) in [
        (
            "from child import router as original\nrouter = original",
            "",
            "",
            "",
        ),
        (
            "from bridge import router",
            "from child import router\n",
            "",
            "",
        ),
        (
            "from pkg import router",
            "",
            "from .middle import router\n",
            "from child import router\n",
        ),
    ] {
        let source = format!("{HDR}{import}\n{APP_NEW}{INCLUDE}\n");
        let sources = [
            ("entry.py", source.as_str()),
            ("child.py", CHILD),
            ("bridge.py", bridge),
            ("pkg/__init__.py", init),
            ("pkg/middle.py", second),
        ];
        let snap = run_snapshots(&sources);
        assert_refused(
            import,
            &sources,
            &snap,
            ("entry.py", INCLUDE),
            None,
            &[CHILD_UNPROVEN],
        );
    }
}

#[test]
fn constructor_prefix_refuses_a_mount_with_a_prefix_reason() {
    let source = format!("{HDR}from child import router\n{APP_NEW}{INCLUDE}\n");
    let child = "from fastapi import APIRouter\nbase = '/known'\nrouter = APIRouter(prefix=base)\n";
    let sources = [("entry.py", source.as_str()), ("child.py", child)];
    let snap = run_snapshots(&sources);
    assert_refused(
        "constructor prefix",
        &sources,
        &snap,
        ("entry.py", INCLUDE),
        Some(owner_in(
            &sources,
            "child.py",
            "router",
            "APIRouter(prefix=base)",
            0,
        )),
        &[("prefix", "variable_prefix")],
    );
    assert!(snap.rejections.is_empty());
}

#[test]
fn unrelated_include_and_route_list_write_leave_app_sequence_intact() {
    let source = format!("{HDR}{APP_NEW}len(())\nclass Bucket:\n    routes = []\n    include_router = staticmethod(bool)\nBucket.routes[0:0] = []\nBucket.include_router(True)\n@app.get('/kept')\ndef kept(): pass\n");
    let sources = [("entry.py", source.as_str())];
    let snap = run_snapshots(&sources);
    assert!(snap.mounts.is_empty());
    assert!(snap.stops.is_empty());
    assert_eq!(paths(&snap, &app_in(&sources, "entry.py")), ["/kept"]);
}

#[test]
fn failed_submodule_import_cuts_off_waiting_entry() {
    let source = format!("{HDR}{APP_NEW}router = APIRouter()\nfrom pkg import bad\n{INCLUDE}\n");
    let bad = "from fastapi import APIRouter\nrouter = APIRouter(prefix='bad')\n";
    let sources = [
        ("entry.py", source.as_str()),
        ("pkg/__init__.py", ""),
        ("pkg/bad.py", bad),
    ];
    let snap = run_snapshots(&sources);
    assert_refused(
        "native cutoff in imported submodule",
        &sources,
        &snap,
        ("entry.py", INCLUDE),
        Some(child_in(&sources, "entry.py")),
        &[SETUP],
    );
    assert_eq!(snap.rejections.len(), 1);
    assert_eq!(
        snap.rejections[0].site,
        site_of(&sources, "pkg/bad.py", ("APIRouter(prefix='bad')", 0))
    );
    assert_eq!(snap.rejections[0].reason, "unsupported_registration");
    assert!(snap.rejections[0].app.is_none());
}

#[test]
fn nested_import_write_withholds_duplicate_child_rejection() {
    let entry = format!("{HDR}{APP_NEW}import consumer\n");
    let duplicate = "app.include_router(router, router=router)";
    let consumer = format!("{HDR}{APP_NEW}from child import router\nimport writer\n{duplicate}\n");
    for (write, reason) in [
        ("router.routes[:] = []", SETUP.1),
        ("pass", "unsupported_registration"),
    ] {
        let writer = format!("from child import router\n{write}\n");
        let sources = [
            ("entry.py", entry.as_str()),
            ("consumer.py", consumer.as_str()),
            ("child.py", CHILD),
            ("writer.py", writer.as_str()),
        ];
        let snap = indexed(&sources, &[], Some("entry:app"));
        let site = site_of(&sources, "consumer.py", (duplicate, 0));
        let app = app_in(&sources, "consumer.py");
        if write == "pass" {
            assert_eq!(snap.rejections.len(), 1);
            let rejection = &snap.rejections[0];
            assert_eq!(
                (&rejection.site, &rejection.app, rejection.reason.as_str()),
                (&site, &Some(app), reason)
            );
        } else {
            assert!(snap.rejections.is_empty());
            assert_eq!(snap.stops.len(), 1);
            let stop = &snap.stops[0];
            assert_eq!(
                (&stop.owner, &stop.site, stop.reason.as_str()),
                (&app, &site, reason)
            );
        }
    }
}

#[test]
fn own_entry_replaces_and_keeps_its_projection() {
    let other = format!("{HDR}{APP_NEW}import writer\nimport middle\n");
    let after = "@app.get('/after')";
    let bad = "APIRouter(prefix='bad')";
    let middle = format!(
        "{HDR}from child import router\n{APP_NEW}@app.get('/before')\ndef before(): pass\n\
         {INCLUDE}\nbad = {bad}\napp.include_router(bad)\n\
         app.router.routes[:] = []\n{after}\ndef after(): pass\n"
    );
    let sources = [
        ("a_entry.py", other.as_str()),
        ("child.py", CHILD),
        ("middle.py", middle.as_str()),
        (
            "writer.py",
            "from child import router\nrouter.routes[:] = []\n",
        ),
        ("z_entry.py", other.as_str()),
    ];
    let imported_only = indexed(&sources, &[], Some("a_entry:app"));
    assert_refused(
        "import replay observes the earlier route-list write",
        &sources,
        &imported_only,
        ("middle.py", INCLUDE),
        Some(child_in(&sources, "child.py")),
        &[SETUP],
    );

    let snap = run_snapshots(&sources);
    let app = app_in(&sources, "middle.py");
    let line = line_of(&sources, "middle.py", INCLUDE);
    assert_copied(
        "the module's own entry has an independent child history",
        &sources,
        &snap,
        ("middle.py", INCLUDE),
        (app.clone(), child_in(&sources, "child.py")),
        lit("/v1"),
        &[copy("/v1/x", "child.py", GET_X, format!("{line}.0"))],
    );
    assert_eq!(paths(&snap, &app), ["/before", "/v1/x"]);
    assert!(snap.stops.iter().all(|stop| stop.owner != app));
    assert_eq!(snap.rejections.len(), 1);
    let rejection = &snap.rejections[0];
    assert_eq!(rejection.site, site_of(&sources, "middle.py", (bad, 0)));
    assert_eq!(rejection.app, Some(app));
    assert_eq!(rejection.reason, "unsupported_registration");
    assert_eq!(
        snap.facts
            .iter()
            .filter(|fact| fact.site == site_of(&sources, "middle.py", (after, 0)))
            .count(),
        1
    );
}

#[test]
fn foreign_app_router_list_write_stops_only_its_owner() {
    let before = "@app.get('/before')";
    let entry =
        format!("{HDR}{APP_NEW}import owner\nimport writer\n@app.get('/kept')\ndef kept(): pass\n");
    let owner = format!("{HDR}{APP_NEW}{before}\ndef before(): pass\n");
    let sources = [
        ("entry.py", entry.as_str()),
        ("owner.py", owner.as_str()),
        (
            "writer.py",
            "from owner import app\napp.router.routes[:] = []\n",
        ),
    ];
    let snap = indexed(&sources, &[], Some("entry:app"));
    let app = app_in(&sources, "owner.py");
    assert_eq!(paths(&snap, &app), ["/before"]);
    assert_eq!(paths(&snap, &app_in(&sources, "entry.py")), ["/kept"]);
    assert_eq!(snap.stops.len(), 1);
    let stop = &snap.stops[0];
    assert_eq!(stop.owner, app);
    assert_eq!(
        stop.site,
        site_of(&sources, "entry.py", ("import writer", 0))
    );
    assert_eq!(stop.reason, SETUP.1);
}

#[test]
fn shared_traversal_budget_withholds_later_mounts() {
    let steady = format!("{HDR}{APP_NEW}import filler\n@app.get('/kept')\ndef kept(): pass\n");
    let tail = format!(
        "{HDR}{APP_NEW}router = APIRouter()\n{GET_X}\ndef x(): pass\nimport filler\n{INCLUDE}\n"
    );
    // A steady entry costs 1,024 replay steps, including resolving the final from-import
    // member and visiting the registration. The tail spends two steps on the local router
    // before importing filler, so the first exhausted step is the from-import member.
    let filler = "import math\n".repeat(1_013) + "from values import marker\n";
    let names: Vec<_> = (0..255)
        .map(|index| format!("entry_{index:03}.py"))
        .collect();
    let mut sources: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), steady.as_str()))
        .collect();
    sources.extend([
        ("filler.py", filler.as_str()),
        ("values.py", "marker = True\n"),
        ("y_entry.py", tail.as_str()),
        ("zpkg/__init__.py", ""),
        ("zpkg/entry.py", tail.as_str()),
    ]);
    let snap = run_snapshots(&sources);
    assert_eq!(paths(&snap, &app_in(&sources, "entry_254.py")), ["/kept"]);
    for file in ["y_entry.py", "zpkg/entry.py"] {
        assert_refused(
            file,
            &sources,
            &snap,
            (file, INCLUDE),
            Some(child_in(&sources, file)),
            &[SETUP],
        );
    }
    assert!(snap.rejections.is_empty());
}

#[test]
fn empty_prefix_validation_exhausts_visits_before_copying() {
    let mut source = format!("{HDR}{APP_NEW}r0 = APIRouter()\n@r0.get('/x')\ndef x(): pass\n");
    // Doubling through r15 produces 65,534 copies. Each costs two visits with an empty
    // include prefix. Two more copies from r1 consume the last four visits exactly.
    for level in 1..=15 {
        let previous = level - 1;
        source.push_str(&format!("r{level} = APIRouter()\nr{level}.include_router(r{previous})\nr{level}.include_router(r{previous})\n"));
    }
    let exhausted = "app.include_router(r0)";
    source.push_str(&format!("app.include_router(r1)\n{exhausted}\n"));
    let sources = [("entry.py", source.as_str())];
    let files = parsed(&sources);
    let bindings = index_python_view(&files, true);
    let snap = product::collect(&bindings, 65_536);
    let app = &snap.sequences[&app_in(&sources, "entry.py")];
    assert_eq!(
        app.slots
            .iter()
            .map(|slot| slot.path.as_str())
            .collect::<Vec<_>>(),
        ["/x", "/x"]
    );
    assert_eq!(
        app.stop,
        Some((
            site_of(&sources, "entry.py", (exhausted, 0)),
            Reason::ExpansionTruncated
        ))
    );
    assert!(snap.rejections.is_empty());
}
