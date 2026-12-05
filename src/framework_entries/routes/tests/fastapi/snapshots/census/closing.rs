//! cp2a closing-round rows (DESIGN 12.8 C1..C6, F1..F5). Each tightening row is RED on the
//! unfolded producer (the admission it removes); each control is admitted and stays green.
use super::*;

fn run(sources: &[(&str, &str)]) -> Snapshots {
    collect_snapshots(&parsed(sources))
}

fn router_of(sources: &[(&str, &str)]) -> RouterId {
    owner(sources, "app.py", "router", "APIRouter()", 0)
}

/// `/ok`, then `extra`, then `/after`, on a plain router.
fn around(imports: &str, defs: &str, extra: &str) -> String {
    format!(
        "{imports}{APP_NEW}{defs}router = APIRouter()\n@router.get(\"/ok\")\ndef a(): pass\n\
         {extra}@router.get(\"/after\")\ndef c(): pass\n"
    )
}

/// Admitted: every slot kept and no stop. Stopped: only `/ok` kept and one stop.
fn verdict(source: &str, extra_files: &[(&'static str, &'static str)]) -> (Vec<String>, usize) {
    let mut sources: Vec<(&str, &str)> = extra_files.to_vec();
    sources.push(other());
    sources.push(("app.py", source));
    let snap = run(&sources);
    (paths(&snap, &router_of(&sources)), snap.stops.len())
}

fn expect_stop(
    label: &str,
    source: &str,
    files: &[(&'static str, &'static str)],
    bad: &mut Vec<String>,
) {
    let (got, stops) = verdict(source, files);
    if got != strs(&["/ok"]) || stops != 1 {
        bad.push(format!(
            "{label}: want stop after /ok, got {got:?} stops={stops}"
        ));
    }
}

fn expect_admit(
    label: &str,
    source: &str,
    files: &[(&'static str, &'static str)],
    bad: &mut Vec<String>,
) {
    let (got, stops) = verdict(source, files);
    if got != strs(&["/ok", "/bad", "/after"]) || stops != 0 {
        bad.push(format!("{label}: want admitted, got {got:?} stops={stops}"));
    }
}

// ---- a. F1: in-repo import under a module-level compound statement ---------------------------------

const MODELS: (&str, &str) = ("core/models.py", "User = 1\n");

fn f1_barrier(label: &str, wrapper: &str) {
    let source = around(HDR, "", wrapper);
    let sources = [MODELS, other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    assert_eq!(
        paths(&snap, &router_of(&sources)),
        strs(&["/ok"]),
        "{label}: the later local route is not in a stop-free sequence"
    );
    assert_eq!(
        stop_reasons(&snap),
        strs(&["setup_order_unproven"]),
        "{label}"
    );
}

#[test]
fn f1_import_under_module_level_for_is_a_barrier() {
    f1_barrier(
        "for",
        "for i in range(1):\n    from core.models import User\n",
    );
}

#[test]
fn f1_import_under_module_level_while_is_a_barrier() {
    f1_barrier("while", "while False:\n    from core.models import User\n");
}

#[test]
fn f1_import_under_module_level_class_is_a_barrier() {
    f1_barrier("class", "class K:\n    from core.models import User\n");
}

#[test]
fn f1_import_under_module_level_match_is_a_barrier() {
    f1_barrier(
        "match",
        "match 1:\n    case 1:\n        from core.models import User\n",
    );
}

#[test]
fn f1_controls_dormant_def_body_and_plain_external_import() {
    // An import inside a def body is dormant (a lambda cannot hold an import statement); a plain
    // module-level external import stays transparent.
    for (label, wrapper) in [
        ("def", "def f():\n    from core.models import User\n"),
        (
            "async def",
            "async def f():\n    from core.models import User\n",
        ),
        ("external import", "import logging\n"),
    ] {
        let source = around(HDR, "", wrapper);
        let sources = [MODELS, other(), ("app.py", source.as_str())];
        let snap = run(&sources);
        assert_eq!(
            paths(&snap, &router_of(&sources)),
            strs(&["/ok", "/after"]),
            "{label}: slots admitted"
        );
        assert_eq!(
            stop_reasons(&snap),
            Vec::<String>::new(),
            "{label}: no stop"
        );
    }
}

// ---- b. F2: inert values -------------------------------------------------------------------------------

const TYPING: &str = "from typing import Any, Dict, List, Literal, Optional\n";

fn b_source(keyword: &str) -> String {
    let imports = format!("{TYPING}{HDR}");
    let defs = "class X: pass\nclass Y: pass\nmeta = {}\ncfg = {}\ndef f(v): return v\n";
    around(
        &imports,
        defs,
        &format!("router.add_api_route(\"/bad\", a, {keyword})\n"),
    )
}

#[test]
fn b_non_inert_metadata_values_stop() {
    let mut bad = vec![];
    for (label, keyword) in [
        ("openapi_extra binop", "openapi_extra=meta | {}"),
        ("openapi_extra subscript", "openapi_extra=cfg[\"x\"]"),
        ("response_model call", "response_model=f(X)"),
        ("response_model binop", "response_model=X + Y"),
        ("tags binop", "tags=[\"a\"] + [\"b\"]"),
        ("tags subscript", "tags=cfg[\"t\"]"),
        ("summary binop", "summary=\"a\" + \"b\""),
        ("summary subscript", "summary=cfg[\"s\"]"),
    ] {
        expect_stop(label, &b_source(keyword), &[], &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn b_title_binop_on_a_constructor_stops() {
    let source = format!(
        "{HDR}{APP_NEW}app2 = FastAPI(docs_url=None, redoc_url=None, openapi_url=None, title=\"a\" + \"b\")\n\
         @app2.get(\"/ok\")\ndef a(): pass\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    let n = snap
        .sequences
        .iter()
        .find(|(id, _)| id.binding == "app2")
        .map_or(0, |(_, s)| s.len());
    assert_eq!(
        n, 0,
        "FastAPI(title=<BinOp>) is not a nonempty string literal"
    );
}

#[test]
fn b_control_type_position_response_models_are_kept() {
    let mut bad = vec![];
    for (label, keyword) in [
        ("List[X]", "response_model=List[X]"),
        ("X | None", "response_model=X | None"),
        ("Dict[str, Any]", "response_model=Dict[str, Any]"),
        ("Literal", "response_model=Literal[\"a\"]"),
        ("Optional[X]", "response_model=Optional[X]"),
    ] {
        expect_admit(label, &b_source(keyword), &[], &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---- c. dependencies= bound to the native Depends/Security signature -----------------------------

fn c_run(dep: &str, site: &str) -> (Vec<String>, usize) {
    let source = dep_fixture(
        "from fastapi import APIRouter, Depends, FastAPI, Security\n",
        dep,
        site,
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    (paths(&snap, &router_of(&sources)), snap.stops.len())
}

#[test]
fn c_calls_that_do_not_bind_the_native_signature_stop() {
    let mut bad = vec![];
    for site in ["decorator", "api_route", "add_api_route"] {
        for (label, dep) in [
            ("typo keyword", "[Depends(get_user, typo=True)]"),
            ("no dependency", "[Depends()]"),
            ("Security typo", "[Security(get_user, typo=1)]"),
        ] {
            let (got, stops) = c_run(dep, site);
            if got != strs(&["/ok"]) || stops != 1 {
                bad.push(format!("{site} {label}: got {got:?} stops={stops}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn c_control_calls_that_bind_the_native_signature_are_admitted() {
    let mut bad = vec![];
    for site in ["decorator", "api_route", "add_api_route"] {
        for (label, dep) in [
            ("dependency keyword", "[Depends(dependency=get_user)]"),
            ("use_cache", "[Depends(get_user, use_cache=False)]"),
            ("Security scopes", "[Security(get_user, scopes=[\"a\"])]"),
        ] {
            let (got, stops) = c_run(dep, site);
            if got != strs(&["/ok", "/bad", "/after"]) || stops != 0 {
                bad.push(format!("{site} {label}: got {got:?} stops={stops}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---- d. responses= ---------------------------------------------------------------------------------------

fn d_source(value: &str) -> String {
    around(
        &format!("{HDR}from core import deps\n"),
        "RESP = {}\n",
        &format!("router.add_api_route(\"/bad\", a, responses={value})\n"),
    )
}

const DEPS: (&str, &str) = ("core/deps.py", "R = {}\n");
const CORE_INIT: (&str, &str) = ("core/__init__.py", "");

#[test]
fn d_top_level_values_that_are_not_mappings_stop() {
    let mut bad = vec![];
    for (label, value) in [("int", "5"), ("list", "[1]"), ("string", "\"x\"")] {
        expect_stop(label, &d_source(value), &[CORE_INIT, DEPS], &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn d_control_dict_display_name_and_dotted_path_are_admitted() {
    let mut bad = vec![];
    for (label, value) in [
        ("empty dict", "{}"),
        ("dict of dicts", "{404: {\"description\": \"nf\"}}"),
        ("name", "RESP"),
        ("dotted", "deps.R"),
    ] {
        expect_admit(label, &d_source(value), &[CORE_INIT, DEPS], &mut bad);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn d_literal_non_dict_entry_and_repeated_key_stop_without_a_rejection() {
    let mut bad = vec![];
    for (label, value) in [
        ("non-dict entry", "{200: 5}"),
        ("repeated literal key", "{200: 5, 200: {}}"),
        ("repeated key of dicts", "{200: {}, 200: {}}"),
    ] {
        let source = d_source(value);
        let sources = [CORE_INIT, DEPS, other(), ("app.py", source.as_str())];
        let snap = run(&sources);
        let got = paths(&snap, &router_of(&sources));
        if got != strs(&["/ok"]) || snap.stops.len() != 1 {
            bad.push(format!(
                "{label}: want stop, got {got:?} stops={}",
                snap.stops.len()
            ));
        }
        if !snap.rejections.is_empty() {
            bad.push(format!(
                "{label}: a stop records no rejection: {:?}",
                snap.rejections
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---- e. F5: duplicate child argument with and without a barrier import ----------------------------

const E_HEAD: &str = "from fastapi import APIRouter, FastAPI\n\
                      app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
                      r = APIRouter()\ndef h(): pass\n";

#[test]
fn f5_duplicate_child_argument_without_a_barrier_is_a_rejection() {
    let source = format!("{E_HEAD}r.add_api_route(\"/x\", h)\napp.include_router(r, router=r)\n");
    let sources = [other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
    assert_eq!(snap.rejections[0].app, Some(app_of(&sources)));
}

#[test]
fn f5_duplicate_child_argument_after_a_barrier_import_is_a_stop() {
    let include = "app.include_router(r, router=r)";
    let source =
        format!("{E_HEAD}r.add_api_route(\"/x\", h)\nfrom core.models import User\n{include}\n");
    let sources = [MODELS, other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    let app = app_of(&sources);
    assert_eq!(
        snap.rejections.len(),
        0,
        "no rejection, no FailedRoot: {:?}",
        snap.rejections
    );
    let stops: Vec<_> = snap.stops.iter().filter(|s| s.owner == app).collect();
    assert_eq!(
        stops.len(),
        1,
        "one stop on the parent app: {:?}",
        snap.stops
    );
    assert_eq!(stops[0].reason, "setup_order_unproven");
    assert_eq!(
        stops[0].site,
        site_of(&sources, "app.py", (include, 0)),
        "stop at the include"
    );
}

// ---- f. copies: composed path validation before any push ---------------------------------------------

const F_CHILD: &str = "from fastapi import APIRouter, FastAPI\n\
                       app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
                       child = APIRouter()\n\
                       @child.get(\"/ok\")\ndef a(): pass\n\
                       @child.get(\"/{id}\")\ndef b(): pass\n";

#[test]
fn f_failed_composed_path_pushes_no_copy_and_stops_the_parent_app() {
    let include = "app.include_router(child, prefix=\"/{id}\")";
    let source = format!(
        "{F_CHILD}@app.get(\"/before\")\ndef p(): pass\n{include}\n@app.get(\"/later\")\ndef q(): pass\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    let app = app_of(&sources);
    assert_eq!(
        paths(&snap, &app),
        strs(&["/before"]),
        "no partial copy, no later route"
    );
    assert_eq!(snap.copies().len(), 0, "zero copies anywhere");
    let stops: Vec<_> = snap.stops.iter().filter(|s| s.owner == app).collect();
    assert_eq!(
        stops.len(),
        1,
        "the app sequence stops at the include: {:?}",
        snap.stops
    );
    assert_eq!(stops[0].site, site_of(&sources, "app.py", (include, 0)));
}

#[test]
fn f_failed_composed_path_on_a_router_parent_leaves_no_partial_copy() {
    let source = format!(
        "{F_CHILD}parent = APIRouter()\nparent.include_router(child, prefix=\"/{{id}}\")\n\
         app.include_router(parent)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = run(&sources);
    let parent = owner(&sources, "app.py", "parent", "APIRouter()", 1);
    assert_eq!(
        paths(&snap, &parent),
        Vec::<String>::new(),
        "no copy on the parent"
    );
    assert_eq!(snap.copies().len(), 0, "no copy at any level");
    assert!(
        snap.stops.iter().any(|s| s.owner == parent),
        "the parent's sequence stops at the failed include: {:?}",
        snap.stops
    );
}

// ---- g. control: many repeated valid includes of one empty local child ----------------------------------

fn repeated_includes(n: usize) -> Snapshots {
    let mut source = String::from(
        "from fastapi import APIRouter, FastAPI\n\
         app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\nr = APIRouter()\n",
    );
    for _ in 0..n {
        source.push_str("app.include_router(r)\n");
    }
    run(&[other(), ("app.py", source.as_str())])
}

#[test]
fn g_control_many_repeated_includes_of_one_empty_child_agree() {
    for n in [3usize, 40, 300] {
        let snap = repeated_includes(n);
        assert_eq!(snap.mounts.len(), n, "n={n}: every include is a mount");
        assert!(
            snap.mounts.iter().all(|m| m
                .version
                .as_ref()
                .is_some_and(|v| v.complete && v.len == 0)
                && m.reasons.is_empty()),
            "n={n}: each reads a complete empty version"
        );
        assert_eq!(snap.copies().len(), 0, "n={n}");
        assert_eq!(snap.stops.len(), 0, "n={n}");
        assert_eq!(snap.rejections.len(), 0, "n={n}");
    }
}

// ---- h. repository-owned fastapi module: the refusal needs an admitted control --------------------------

#[test]
fn h_control_without_the_shadow_module_admits_both_slots() {
    let source = "from fastapi import APIRouter, Depends, FastAPI\n\
                  app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n\
                  router = APIRouter()\n@router.get(\"/ok\")\ndef a(): pass\n\
                  @router.get(\"/bad\", dependencies=[Depends(a)])\ndef b(): pass\n";
    let sources = [other(), ("app.py", source)];
    let snap = run(&sources);
    assert_eq!(paths(&snap, &router_of(&sources)), strs(&["/ok", "/bad"]));
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

#[test]
fn h_shadow_fixture_still_recognises_its_router_so_the_refusal_is_not_vacuous() {
    // Same fixture as `repository_own_fastapi_module_does_not_certify_depends`: it must keep
    // at least one slot (`/ok`), or the refusal there passes with zero slots.
    let source = format!(
        "from fastapi_real import APIRouter, FastAPI\nfrom fastapi import Depends\n\
         {APP_NEW}router = APIRouter()\n@router.get(\"/ok\")\ndef a(): pass\n\
         @router.get(\"/bad\", dependencies=[Depends(a)])\ndef b(): pass\n"
    );
    let sources = [
        ("fastapi/__init__.py", "def Depends(f): return f\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = run(&sources);
    assert!(
        paths(&snap, &router_of(&sources)).contains(&"/ok".to_string()),
        "the shadow fixture has zero slots, so its refusal is vacuous"
    );
}
