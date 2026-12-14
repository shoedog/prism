//! Limit rows and controls of O-A (PLAN-OA "Limits"; #1056 L16, the #1055 constructor gap).
//! Everything refused today stays refused: each control is GREEN on main and must stay green.
use super::*;

const APP_TEXT: &str =
    "from fastapi import FastAPI\napp = FastAPI()\n@app.get('/x')\ndef x(): pass\n";

/// L16: a module or package named `fastapi` at an applicable import base blocks native proof.
/// The entry sits in `src/app/` (a package, so its base is `src/`) and `src/fastapi.py` or
/// `src/fastapi/__init__.py` is on that base: no proved receiver, no fact (as for the root
/// shadow). RED (main only looks at the repository root). Census: 0 files or directories named
/// `fastapi` in 27 applications (limit row, expected refusal).
#[test]
fn l16_fastapi_below_the_root_on_the_import_base_blocks_native_proof() {
    for shadow in ["src/fastapi.py", "src/fastapi/__init__.py"] {
        let files = [
            (shadow, "class FastAPI: pass\n"),
            ("src/app/__init__.py", ""),
            ("src/app/main.py", APP_TEXT),
        ];
        let got = run(&files);
        assert_eq!(
            got.facts
                .iter()
                .filter(|f| f.receiver.is_some())
                .map(|f| f.site.line)
                .collect::<Vec<_>>(),
            Vec::<usize>::new(),
            "{shadow}: no proved receiver"
        );
        assert_eq!(got.facts.len(), 0, "{shadow}: the lookalike yields no fact");
        let snap = run_snapshots(&files);
        assert_eq!(snap.sequences.len(), 0, "{shadow}: no certified sequence");
    }
}

/// Control for L16: a `fastapi` module that is NOT on the entry's import base (`other/` beside
/// `src/`) does not shadow the library: the registration stays proved. GREEN-ON-MAIN.
#[test]
fn l16_control_fastapi_off_the_import_base_is_native() {
    let files = [
        ("other/fastapi.py", "class FastAPI: pass\n"),
        ("src/app/__init__.py", ""),
        ("src/app/main.py", APP_TEXT),
    ];
    let got = run(&files);
    assert_eq!(got.facts.len(), 1, "one registration fact");
    assert!(got.facts[0].receiver.is_some(), "receiver proved");
    assert_eq!(got.facts[0].receiver_kind, Some("FastApiApp"));
}

const TRY_FASTAPI: &str =
    "try:\n    from fastapi import FastAPI\nexcept ImportError:\n    raise RuntimeError('x')\n";
const TRY_ROUTER: &str =
    "try:\n    from fastapi import APIRouter\nexcept ImportError:\n    raise RuntimeError('x')\n";

/// The FastAPI constructor gap shares #1055's refused-constructor witness (Flask
/// `r01_try_import_lists_candidates_and_one_diagnostic`): a constructor imported where the
/// static-binding certificate refuses it (a `try`) keeps its registrations as CANDIDATES (a fact
/// with an unproven receiver, reason `receiver_unproven`, never a proven row) and the refused
/// import is one diagnostic at the imported name. Both constructor kinds. RED (today no fact).
/// Census: 0 refused native constructors in the 27 applications (limit row).
#[test]
fn constructor_gap_try_import_keeps_candidates_and_one_refusal_for_both_kinds() {
    let cases = [
        (
            "FastAPI",
            format!("{TRY_FASTAPI}app = FastAPI()\n@app.get('/a')\ndef a(): pass\n@app.post('/b')\ndef b(): pass\n"),
            "FastAPI",
        ),
        (
            "APIRouter",
            format!("{TRY_ROUTER}router = APIRouter()\n@router.get('/a')\ndef a(): pass\n@router.post('/b')\ndef b(): pass\n"),
            "APIRouter",
        ),
    ];
    for (label, source, name) in cases {
        let got = run(&[("main.py", source.as_str())]);
        assert_eq!(
            got.facts.len(),
            2,
            "{label}: both registrations are candidates"
        );
        for fact in &got.facts {
            assert!(
                fact.receiver.is_none(),
                "{label}: never proven: {:?}",
                fact.receiver
            );
            assert_eq!(
                fact.reasons
                    .iter()
                    .filter(|(f, _)| *f == "receiver")
                    .collect::<Vec<_>>(),
                vec![&("receiver", "receiver_unproven".to_owned())],
                "{label}: exact receiver reason"
            );
        }
        let at = source.find(name).unwrap();
        assert_eq!(
            got.refusals,
            vec![Refusal {
                kind: "import",
                file: "main.py".into(),
                start_byte: at,
                end_byte: at + name.len(),
                reason: "nested_single".into(),
            }],
            "{label}: one import refusal at the imported name"
        );
    }
}

/// Controls of the #1055 witness: exclusions that stay nothing. A positive `TYPE_CHECKING`
/// import is never bound at run time (r13b), a spoof that is not FastAPI (r12) and a repository
/// module named `fastapi` (r14) list no candidate. GREEN-ON-MAIN.
#[test]
fn constructor_gap_controls_spoof_and_type_checking_stay_excluded() {
    let tc =
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from fastapi import FastAPI\n\
              app = FastAPI()\n@app.get('/x')\ndef x(): pass\n";
    let spoof =
        "try:\n    from other import FastAPI\nexcept ImportError:\n    raise RuntimeError('x')\n\
                 app = FastAPI()\n@app.get('/x')\ndef x(): pass\n";
    let shadow = format!("{TRY_FASTAPI}app = FastAPI()\n@app.get('/x')\ndef x(): pass\n");
    let cases: [(&str, Vec<(&str, &str)>); 3] = [
        ("TYPE_CHECKING", vec![("main.py", tc)]),
        ("spoof", vec![("main.py", spoof)]),
        (
            "own fastapi module",
            vec![
                ("main.py", shadow.as_str()),
                ("fastapi.py", "class FastAPI: pass\n"),
            ],
        ),
    ];
    for (label, files) in cases {
        let got = run(&files);
        assert_eq!(got.facts.len(), 0, "{label}: no fact, no candidate");
        assert_eq!(got.refusals, vec![], "{label}: no diagnostic");
    }
}

/// Refusals that stay (PLAN-OA "Controls"): a child of unproved identity gets
/// `mount_child_unproven`, no copy, whatever the import spelling. Each fixture imports a name
/// that is NOT a certified in-repo `APIRouter` allocation: star import, rebound name, library
/// child, function formal, factory return, loop target. GREEN-ON-MAIN. Census: star, rebound,
/// formal, loop, library and function-local children are 0 in the ten applications of DESIGN 12.5;
/// the 8 unresolved children of YIELD 1a (non-test) are the factory and call-expression forms.
#[test]
fn unproved_children_keep_mount_child_unproven() {
    let unproven = ("child", "mount_child_unproven");
    let include = "app.include_router(router, prefix=\"/v1\")";
    let factory = "from fastapi import APIRouter\ndef make():\n    return APIRouter()\n\
                   router = make()\n@router.get(\"/x\")\ndef x(): pass\n";
    let rebound = "from fastapi import APIRouter\nrouter = APIRouter()\nrouter = object()\n\
                   @router.get(\"/x\")\ndef x(): pass\n";
    let cases: [(&str, String, Vec<(&str, &str)>); 4] = [
        (
            "star import",
            format!("{HDR}from owner import *\n{APP_NEW}{include}\n"),
            vec![("owner.py", CHILD)],
        ),
        (
            "library child",
            format!("{HDR}from fastapi_users import router\n{APP_NEW}{include}\n"),
            vec![],
        ),
        (
            "factory return",
            format!("{HDR}from owner import router\n{APP_NEW}{include}\n"),
            vec![("owner.py", factory)],
        ),
        (
            "rebound in its module",
            format!("{HDR}from owner import router\n{APP_NEW}{include}\n"),
            vec![("owner.py", rebound)],
        ),
    ];
    for (label, app, mut files) in cases {
        files.push(("app.py", app.as_str()));
        let snap = run_snapshots(&files);
        let mount = mount_of(&snap, &files, "app.py", include);
        let got: Vec<_> = mount
            .reasons
            .iter()
            .map(|(r, w)| (*r, w.as_str()))
            .collect();
        assert_eq!(got, vec![unproven], "{label}: exact refusal reasons");
        assert_eq!(mount_copies(&snap, mount).len(), 0, "{label}: no copy");
        assert!(
            mount.version.as_ref().is_none_or(|v| !v.complete),
            "{label}: no complete version"
        );
    }
}

/// An imported PARENT stays refused (0 incidence: imported parents are a limit row). The copy
/// needs a local parent. GREEN-ON-MAIN.
#[test]
fn imported_parent_stays_refused() {
    let parent = "from fastapi import APIRouter\nparent = APIRouter()\n";
    let app = format!(
        "{HDR}from parent import parent\nfrom owner import router\n{APP_NEW}\
         parent.include_router(router, prefix=\"/v1\")\n"
    );
    let sources = [
        ("owner.py", CHILD),
        ("parent.py", parent),
        ("app.py", app.as_str()),
    ];
    let snap = run_snapshots(&sources);
    let mount = mount_of(
        &snap,
        &sources,
        "app.py",
        "parent.include_router(router, prefix=\"/v1\")",
    );
    assert_eq!(
        mount_copies(&snap, mount).len(),
        0,
        "no copy into an imported parent"
    );
    assert!(!mount.reasons.is_empty(), "refused: {:?}", mount.reasons);
    assert_eq!(snap.copies().len(), 0, "no copy anywhere");
}

/// A sibling object's escape does not withhold the child (DESIGN 12.9: escape keyed to the
/// affected object) and a replaced member does: an escape of `other` (a second router of the
/// child's module passed to an unknown call) leaves the child's copy intact (RED on main for the
/// cross-module copy); a traced replacement of the child's own registration method defeats the
/// exemption and refuses (GREEN-ON-MAIN, `setup_order_unproven`). Census: 5 nested apps gain
/// proofs (#1059); escapes on newly traced allocations are expected losses only.
#[test]
fn escape_is_keyed_to_the_affected_object() {
    let sibling =
        "from fastapi import APIRouter\nimport ext\nrouter = APIRouter()\nother = APIRouter()\n\
                   ext.use(other)\n@router.get(\"/x\")\ndef x(): pass\n";
    let app = format!("{HDR}from owner import router\n{APP_NEW}{INCLUDE_V1}\n");
    let sources = [("owner.py", sibling), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    let line = line_of(&sources, "app.py", INCLUDE_V1);
    assert_copied(
        "sibling escape",
        &sources,
        &snap,
        ("app.py", INCLUDE_V1),
        (app_in(&sources, "app.py"), child_in(&sources, "owner.py")),
        Prefix::Literal("/v1".into()),
        &[copy("/v1/x", "owner.py", GET_X, format!("{line}.0"))],
    );
}

/// See `escape_is_keyed_to_the_affected_object`: the replacement half. A traced replacement of the
/// called member leaves the child's identity unproved: `mount_child_unproven`, no child. GREEN-ON-MAIN.
#[test]
fn replaced_registration_member_defeats_the_exemption() {
    let app = format!("{HDR}from owner import router\n{APP_NEW}{INCLUDE_V1}\n");
    let replaced = "from fastapi import APIRouter\nimport ext\nrouter = APIRouter()\n\
                    router.add_api_route = ext.wrap(router.add_api_route)\n\
                    @router.get(\"/x\")\ndef x(): pass\n";
    let sources = [("owner.py", replaced), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    assert_refused(
        "replaced member",
        &sources,
        &snap,
        ("app.py", INCLUDE_V1),
        None,
        &[("child", "mount_child_unproven")],
    );
}

const INCLUDE_V1: &str = "app.include_router(router, prefix=\"/v1\")";

/// C5 control: a direct write to the route list on a child leaves no copy of that child as proved
/// (the sequence omits `Mount` entries and direct route-list writes stop admission). The child's
/// registrations before the write stay, the include is refused. GREEN-ON-MAIN.
/// Census: `.routes` writes 9 sites in 5 applications, almost all under tests (#1056 L23).
#[test]
fn route_list_write_on_the_child_stays_refused() {
    let owner =
        "from fastapi import APIRouter\nrouter = APIRouter()\n@router.get(\"/x\")\ndef x(): pass\n\
                 router.routes.append(object())\n";
    let app = format!("{HDR}from owner import router\n{APP_NEW}{INCLUDE_V1}\n");
    let sources = [("owner.py", owner), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    let mount = mount_of(&snap, &sources, "app.py", INCLUDE_V1);
    assert_eq!(mount_copies(&snap, mount).len(), 0, "no copy");
    assert!(!mount.reasons.is_empty(), "refused: {:?}", mount.reasons);
}
