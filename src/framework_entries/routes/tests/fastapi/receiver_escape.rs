//! Lane 12 option A' (DESIGN 12.9), FastAPI rows through the staged registration facts: a
//! receiver's escape withholds that object's OWN registrations and nothing else.
//!
//! `f1..f8` are NEW expectations, RED on the pre-A' product (the receiver is graded
//! `receiver_unproven` through the parent-to-child taint walk, the blanket child escape at an
//! opaque `include_router`, or the component-wide route-API belt). `c1..c4` are CONTROLS.
//! Each NEW row first proves its clean baseline (the same fixture without the escaping use).
//!
//! Not expressible here: the staged facts carry no include/mount fact (`include_escape_is_scoped`
//! pins "no include fact"), so F8 can pin only the child's proved registration, its leaf path as
//! written (no mount prefix), and the absence of any include fact; the effective prefix,
//! installed path, `install_site` and application are Flask-listing fields with no staged
//! FastAPI counterpart before checkpoint 2b. A FastAPI factory app has no entry here
//! (`setup_activation_unproven` only), which does not affect the child's receiver grade.
use super::*;

const VIEWS: &str =
    "from fastapi import APIRouter\nrouter = APIRouter()\n@router.get('/x')\ndef h(): pass\n";

/// The declaration fact whose written path is `literal`.
#[track_caller]
fn at<'g>(got: &'g Collected, literal: &str) -> &'g FastApiFact {
    let found: Vec<_> = got
        .facts
        .iter()
        .filter(|f| f.path.as_ref().and_then(|p| p.literal.as_deref()) == Some(literal))
        .collect();
    let [fact] = found.as_slice() else {
        panic!(
            "expected exactly one fact for {literal}, got {} of {} [{}]",
            found.len(),
            got.facts.len(),
            describe(got)
        );
    };
    fact
}

fn is_proved(fact: &FastApiFact) -> bool {
    fact.receiver.is_some()
        && matches!(fact.callback, Some(Cb::Resolved { .. }))
        && !fact.reasons.iter().any(|(field, _)| *field == "receiver")
}

#[track_caller]
fn assert_proved(got: &Collected, literal: &str, binding: &str, why: &str) {
    let fact = at(got, literal);
    assert!(
        is_proved(fact),
        "{why}: expected a proved {binding} registration for {literal}; receiver {:?}, callback {:?}, reasons {:?}",
        fact.receiver,
        fact.callback,
        fact.reasons
    );
    assert_eq!(fact.receiver.as_ref().unwrap().binding, binding, "{why}");
}

#[track_caller]
fn assert_unproven(got: &Collected, literal: &str, why: &str) {
    let fact = at(got, literal);
    assert!(fact.receiver.is_none(), "{why}: {:?}", fact.receiver);
    assert!(
        fact.reasons
            .contains(&("receiver", "receiver_unproven".to_owned())),
        "{why}: {:?}",
        fact.reasons
    );
}

/// A module-level app: the staged FastAPI view proves no factory-local parent (no entry is
/// evaluated), so a clean baseline exists only for module-level apps.
fn module_app(before: &str, after: &str) -> String {
    format!(
        "from fastapi import FastAPI\nfrom ext import Ext, serve\nfrom views import router\napp = FastAPI()\n{before}app.include_router(router)\n{after}"
    )
}

/// The child's own registration is proved with `before`/`after` around the mount, and the clean
/// baseline (no extra use) is proved too.
#[track_caller]
fn child_proved_with(before: &str, after: &str, why: &str) {
    let clean = run(&[("app.py", &module_app("", "")), ("views.py", VIEWS)]);
    assert_proved(&clean, "/x", "router", "baseline");
    let got = run(&[("app.py", &module_app(before, after)), ("views.py", VIEWS)]);
    assert_proved(&got, "/x", "router", why);
}

// ---- F1 ---------------------------------------------------------------------------------------

/// F1 (FastAPI): a router mounted with `include_router` on a module-level app handed to an
/// extension, `Ext(app)`.
#[test]
fn f1_fastapi_extension_call_on_the_module_app() {
    child_proved_with("Ext(app)\n", "", "Ext(app) before the mount");
}

/// F1 (FastAPI): `ext.init_app(app)` on a module-level app.
#[test]
fn f1_fastapi_extension_init_app_on_the_module_app() {
    child_proved_with("ext = Ext()\next.init_app(app)\n", "", "ext.init_app(app)");
}

/// F1 (FastAPI): the handoff behind the mount.
#[test]
fn f1_fastapi_extension_handoff_after_the_mount() {
    child_proved_with("", "Ext(app)\n", "Ext(app) after the mount");
}

/// F1 (FastAPI): same-file router on a module-level app handed to an extension.
#[test]
fn f1_fastapi_same_file_router_on_an_app_handed_to_an_extension() {
    let source = |handoff: &str| {
        format!(
            "from fastapi import FastAPI, APIRouter\nfrom ext import Ext\napp = FastAPI()\nrouter = APIRouter()\n@router.get('/x')\ndef h(): pass\n{handoff}app.include_router(router)\n"
        )
    };
    assert_proved(&run(&[("app.py", &source(""))]), "/x", "router", "baseline");
    let got = run(&[("app.py", &source("Ext(app)\n"))]);
    assert_proved(&got, "/x", "router", "same-file router");
}

/// F1 (FastAPI), factory form: the app is built in a factory. No clean baseline exists in the
/// staged view (a factory-local parent is never proved), so this row also exercises the F8
/// unproven-parent rule: RED today for both reasons.
#[test]
fn f1_fastapi_extension_call_on_the_factory_built_app() {
    let app = "from fastapi import FastAPI\nfrom ext import Ext\nfrom views import router\ndef create_app():\n    app = FastAPI()\n    Ext(app)\n    app.include_router(router)\n    return app\n";
    let got = run(&[("app.py", app), ("views.py", VIEWS)]);
    assert_proved(&got, "/x", "router", "factory app, Ext(app)");
}

// ---- F2 ---------------------------------------------------------------------------------------

/// F2 (FastAPI): the app handed to a test client, `TestClient(app)`.
#[test]
fn f2_fastapi_test_client_on_the_module_app() {
    child_proved_with("client = TestClient(app)\n", "", "TestClient(app)");
}

/// F2 (FastAPI): the app handed to a server launcher, `uvicorn.run(app)` / `serve(app)`.
#[test]
fn f2_fastapi_server_launcher_on_the_module_app() {
    child_proved_with("uvicorn.run(app)\n", "", "uvicorn.run(app)");
    child_proved_with("serve(app)\n", "", "serve(app)");
}

/// F2 (FastAPI) CONTROL-LIKE: `uvicorn.run('m:app')` hands a string, and `app.openapi()` is a
/// method call on the app: neither escapes the app, GREEN today and after.
#[test]
fn f2_fastapi_string_target_and_method_calls_are_not_an_escape() {
    child_proved_with("uvicorn.run('m:app')\n", "", "uvicorn.run('m:app')");
    child_proved_with("app.openapi()\n", "", "app.openapi()");
}

// ---- F3 ---------------------------------------------------------------------------------------

/// F3 (FastAPI): the app handed to an in-repo helper `setup(app)` (empty body, then a body that
/// only reads the app).
#[test]
fn f3_fastapi_in_repo_helper_receives_the_app() {
    for helper in [
        "def setup(app): pass\n",
        "def setup(app):\n    app.title = 'x'\n",
    ] {
        let app = "from fastapi import FastAPI\nfrom helpers import setup\nfrom views import router\ndef create_app():\n    app = FastAPI()\n    setup(app)\n    app.include_router(router)\n    return app\n";
        let got = run(&[("app.py", app), ("helpers.py", helper), ("views.py", VIEWS)]);
        assert_proved(&got, "/x", "router", "setup(app)");
    }
}

// ---- F4 ---------------------------------------------------------------------------------------

/// F4 (FastAPI): the child is the argument of `P.include_router(child)` with `P` a formal
/// parameter.
#[test]
fn f4_fastapi_include_on_a_formal_parameter() {
    assert_proved(&run(&[("views.py", VIEWS)]), "/x", "router", "baseline");
    let reg =
        "from views import router\ndef register(parent):\n    parent.include_router(router)\n";
    let got = run(&[("reg.py", reg), ("views.py", VIEWS)]);
    assert_proved(&got, "/x", "router", "imported child");
    let local = format!("{VIEWS}def register(parent):\n    parent.include_router(router)\n");
    assert_proved(&run(&[("views.py", &local)]), "/x", "router", "local child");
}

/// F4 (FastAPI): `P` is `self.x`.
#[test]
fn f4_fastapi_include_on_a_self_attribute() {
    let setup = "from views import router\nclass Setup:\n    def __init__(self, app):\n        self.app = app\n    def go(self):\n        self.app.include_router(router)\n";
    let got = run(&[("setup.py", setup), ("views.py", VIEWS)]);
    assert_proved(&got, "/x", "router", "self.app");
}

// ---- F5 ---------------------------------------------------------------------------------------

/// F5 (FastAPI): an attribute store on the app, `holder.app = app`, with a router mounted on it.
#[test]
fn f5_fastapi_attribute_store_of_the_app() {
    let source = |store: &str| {
        format!(
            "from fastapi import FastAPI\nfrom reg import holder\nfrom views import router\napp = FastAPI()\n{store}app.include_router(router)\n"
        )
    };
    let clean = run(&[("app.py", &source("")), ("views.py", VIEWS)]);
    assert_proved(&clean, "/x", "router", "baseline");
    let got = run(&[
        ("app.py", &source("holder.app = app\n")),
        ("views.py", VIEWS),
    ]);
    assert_proved(&got, "/x", "router", "holder.app = app");
}

// ---- F6 ---------------------------------------------------------------------------------------

/// F6 (FastAPI): a belt-only store (`x.get = f`) on an unresolved owner in an import-connected
/// file: the certified router and app registrations elsewhere stay proved.
#[test]
fn f6_fastapi_route_api_store_on_an_unresolved_owner_in_the_component() {
    let app = "from fastapi import FastAPI\nfrom views import router\napp = FastAPI()\napp.include_router(router)\n@app.get('/y')\ndef g(): pass\n";
    let other = |body: &str| format!("from thing import x\nfrom views import h\n{body}");
    let clean = run(&[
        ("app.py", app),
        ("views.py", VIEWS),
        ("other.py", &other("pass\n")),
    ]);
    assert_proved(&clean, "/x", "router", "baseline router");
    assert_proved(&clean, "/y", "app", "baseline app");
    for store in [
        "x.get = h\n",
        "x.include_router = h\n",
        "setattr(x, 'post', h)\n",
    ] {
        let got = run(&[
            ("app.py", app),
            ("views.py", VIEWS),
            ("other.py", &other(store)),
        ]);
        assert_proved(&got, "/x", "router", store);
        assert_proved(&got, "/y", "app", store);
    }
}

// ---- F7 ---------------------------------------------------------------------------------------

/// F7 (FastAPI), parent-to-child: a refused parent, a child included on it and a grandchild
/// included on the child: the child's and grandchild's registrations are proved.
#[test]
fn f7_fastapi_refused_parent_does_not_taint_its_included_children() {
    let source = "from fastapi import APIRouter\nfrom ext import Ext\nouter = APIRouter()\nmid = APIRouter()\nleaf = APIRouter()\nExt(outer)\nouter.include_router(mid)\nmid.include_router(leaf)\n@outer.get('/o')\ndef o(): pass\n@mid.get('/m')\ndef m(): pass\n@leaf.get('/l')\ndef l(): pass\n";
    let clean = run(&[("r.py", &source.replace("Ext(outer)\n", ""))]);
    assert_proved(&clean, "/m", "mid", "baseline");
    let got = run(&[("r.py", source)]);
    assert_unproven(&got, "/o", "the escaped parent itself");
    assert_proved(&got, "/m", "mid", "child");
    assert_proved(&got, "/l", "leaf", "grandchild");
}

// ---- F8 ---------------------------------------------------------------------------------------

/// F8 (FastAPI): mount by position on an unproven parent. The child's own registration is
/// proved, but it keeps its leaf path as written (`/x`, not `/v2/x`) and the staged facts hold
/// no include fact (the mount supplies no prefix and no application).
#[test]
fn f8_fastapi_include_by_position_gives_the_child_no_prefix_or_application() {
    let escaped = "from fastapi import FastAPI\nfrom ext import Ext\nfrom views import router\ndef make():\n    app = FastAPI()\n    Ext(app)\n    app.include_router(router, prefix='/v2')\n    return app\n";
    let formal = "from views import router\ndef init_app(app):\n    app.include_router(router, prefix='/v2')\n";
    for (label, source) in [("escaped factory app", escaped), ("formal parent", formal)] {
        let got = run(&[("app.py", source), ("views.py", VIEWS)]);
        assert_proved(&got, "/x", "router", label);
        assert_eq!(
            got.facts.len(),
            1,
            "{label}: no include fact [{}]",
            describe(&got)
        );
        assert_eq!(
            at(&got, "/x").path.as_ref().unwrap().raw,
            "'/x'",
            "{label}: written path"
        );
    }
}

// ---- controls -----------------------------------------------------------------------------------

/// C1 (FastAPI) CONTROL: registrations made directly on the object that escaped stay
/// `receiver_unproven` (the handoff before or after, or an attribute store).
#[test]
fn c1_fastapi_direct_registrations_on_the_escaped_app_stay_unproven() {
    for source in [
        "from fastapi import FastAPI\nfrom ext import Ext\napp = FastAPI()\nExt(app)\n@app.get('/y')\ndef g(): pass\n",
        "from fastapi import FastAPI\nfrom ext import Ext\napp = FastAPI()\n@app.get('/y')\ndef g(): pass\nExt(app)\n",
        "from fastapi import FastAPI\nfrom reg import holder\napp = FastAPI()\nholder.app = app\n@app.get('/y')\ndef g(): pass\n",
    ] {
        assert_unproven(&run(&[("app.py", source)]), "/y", source);
    }
}

/// C2 (FastAPI) CONTROL: a route-API attribute assigned on the receiver itself refuses that
/// receiver: `router.get = f`, `router.routes = ..`, a literal `setattr`, and
/// `app.include_router = opaque`.
#[test]
fn c2_fastapi_route_api_assigned_on_the_receiver_itself_refuses_it() {
    for write in [
        "router.get = replacement\n",
        "router.routes = []\n",
        "setattr(router, 'post', replacement)\n",
    ] {
        let source = format!("{VIEWS}def replacement(): pass\n{write}");
        assert_unproven(&run(&[("views.py", &source)]), "/x", write);
    }
    let app = "from fastapi import FastAPI\napp = FastAPI()\ndef opaque(*a, **k): pass\napp.include_router = opaque\n@app.get('/y')\ndef g(): pass\n";
    assert_unproven(
        &run(&[("app.py", app)]),
        "/y",
        "app.include_router = opaque",
    );
}

/// C2 (FastAPI) CONTROL: a child handed directly to an explicitly replaced `include_router`
/// stays refused (the replacement receives it).
#[test]
fn c2_fastapi_replaced_include_member_hands_the_child_to_the_replacement() {
    let source = "from fastapi import FastAPI\nfrom views import router\napp = FastAPI()\ndef opaque(*a, **k): pass\napp.include_router = opaque\napp.include_router(router)\n";
    let got = run(&[("app.py", source), ("views.py", VIEWS)]);
    assert_unproven(&got, "/x", "child of a replaced include_router");
}

/// C4 (FastAPI) CONTROL: an object's escape changes no other object's grade. Two sibling
/// routers, one handed to a call, the other proved, with and without a shared parent.
#[test]
fn c4_fastapi_sibling_routers_are_graded_independently() {
    let source = "from fastapi import APIRouter\nfrom ext import Api\nescaped = APIRouter()\nkept = APIRouter()\nApi(escaped)\n@escaped.get('/e')\ndef e(): pass\n@kept.get('/k')\ndef k(): pass\n";
    let got = run(&[("rs.py", source)]);
    assert_unproven(&got, "/e", "the escaped sibling");
    assert_proved(&got, "/k", "kept", "the other sibling");

    let mounted = format!(
        "from fastapi import FastAPI\napp = FastAPI()\n{source}app.include_router(escaped)\napp.include_router(kept)\n"
    );
    let got = run(&[("rs.py", &mounted)]);
    assert_unproven(&got, "/e", "escaped sibling, included");
    assert_proved(&got, "/k", "kept", "kept sibling, included");
}
