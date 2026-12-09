//! cp2a census fold tests (FIX-LIST F1-F4 plus KEEP controls). Fixtures are shaped like the real
//! files the census read: multi-file repos, ordinary top imports, metadata keywords, `{param}`
//! paths. Every FIX test is RED on the unfolded producer; every K test pins a refusal that stays.
use super::*;

const HDR: &str = "from fastapi import APIRouter, FastAPI\n";
const APP_NEW: &str = "app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n";

fn owner(sources: &[(&str, &str)], file: &str, binding: &str, ctor: &str, nth: usize) -> RouterId {
    router_id(sources, (file, binding, (ctor, nth)))
}

fn app_of(sources: &[(&str, &str)]) -> RouterId {
    owner(sources, "app.py", "app", APP_CTOR, 0)
}

fn stop_reasons(snap: &Snapshots) -> Vec<String> {
    snap.stops.iter().map(|s| s.reason.clone()).collect()
}

fn slots_anywhere(snap: &Snapshots) -> usize {
    snap.sequences.values().map(|s| s.len()).sum()
}

fn other() -> (&'static str, &'static str) {
    ("other.py", "VALUE = 1\n")
}

// ---- F1: the import barrier ---------------------------------------------------------------------

#[test]
fn top_imports_are_transparent() {
    // login.py shape: ordinary top imports (stdlib, pydantic, in-repo) all precede the allocation.
    let source = format!(
        "import logging\nimport asyncio\nfrom typing import Any\nfrom pydantic import BaseModel\n\
         from core.config import settings\n{HDR}\nlogger = logging.getLogger(__name__)\n{APP_NEW}\
         router = APIRouter(prefix=\"/login\")\n\n@router.post(\"/access-token\")\ndef login(): pass\n\n\
         app.include_router(router)\n"
    );
    let sources = [
        ("core/config.py", "settings = 1\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter(prefix", 0);
    assert_eq!(
        paths(&snap, &router),
        strs(&["/login/access-token"]),
        "router slots"
    );
    assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "no stop");
    assert_eq!(
        paths(&snap, &app_of(&sources)),
        strs(&["/login/access-token"]),
        "app copy"
    );
    assert_eq!(snap.mounts.len(), 1);
    assert!(snap.mounts[0]
        .version
        .as_ref()
        .is_some_and(|v| v.complete && v.len == 1));
}

#[test]
fn external_import_between_allocation_and_site_is_transparent() {
    // An external module's body cannot name this module's router statically (no in-repo witness
    // for `logging`, `pydantic`, `fastapi`).
    for (label, between) in [
        ("stdlib", "import logging\n"),
        ("pydantic", "from pydantic import BaseModel\n"),
        ("fastapi alias", "import fastapi as fa\n"),
        ("dotted external", "import os.path\n"),
    ] {
        let source = format!(
            "{HDR}{APP_NEW}router = APIRouter()\n{between}\n@router.get(\"/items\")\ndef h(): pass\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(paths(&snap, &router), strs(&["/items"]), "{label}: slot");
        assert_eq!(
            stop_reasons(&snap),
            Vec::<String>::new(),
            "{label}: no stop"
        );
    }
}

#[test]
fn in_repo_import_between_allocation_and_site_still_stops() {
    // K1: only an import whose body is not replayed stays a barrier (see F1 amended below).
    let cases: [(&str, &str, Vec<(&str, &str)>); 3] = [
        (
            "sibling module",
            "from core.models import User\n",
            vec![("core/models.py", "User = 1\n")],
        ),
        (
            "package root deeper than the repo root (basename anywhere)",
            "from app.models import User\n",
            vec![("backend/app/models.py", "User = 1\n")],
        ),
        (
            "directory witness",
            "import services.mail\n",
            vec![("services/mail.py", "x = 1\n")],
        ),
    ];
    for (label, import, mut extra) in cases {
        let source = format!(
            "{HDR}{APP_NEW}router = APIRouter()\n{import}\n@router.get(\"/items\")\ndef h(): pass\n"
        );
        extra.push(other());
        extra.push(("app.py", source.as_str()));
        let snap = collect_snapshots(&parsed(&extra));
        let router = owner(&extra, "app.py", "router", "APIRouter()", 0);
        // DESIGN 12.8 F1 (amended): a replayed in-repo import that writes nothing on the router is
        // transparent; only the unresolved import (backend/app/models.py) stays a barrier.
        if label.starts_with("package root") {
            assert_eq!(
                paths(&snap, &router),
                Vec::<String>::new(),
                "{label}: no slot"
            );
            assert_eq!(
                stop_reasons(&snap),
                strs(&["setup_order_unproven"]),
                "{label}: one setup-order stop"
            );
        } else {
            assert_eq!(
                paths(&snap, &router),
                strs(&["/items"]),
                "{label}: slot kept"
            );
            assert_eq!(
                stop_reasons(&snap),
                Vec::<String>::new(),
                "{label}: no stop"
            );
        }
    }
}

#[test]
fn in_repo_import_after_the_allocation_keeps_both_sites() {
    // The registrations before and after the transparent import both keep their slots.
    let source = format!(
        "{HDR}{APP_NEW}router = APIRouter()\n@router.get(\"/before\")\ndef h(): pass\n\
         from core.models import User\n@router.get(\"/after\")\ndef g(): pass\n"
    );
    let sources = [
        ("core/models.py", "User = 1\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    // DESIGN 12.8 F1 (amended): a replayed in-repo import that writes nothing on the router is transparent.
    assert_eq!(paths(&snap, &router), strs(&["/before", "/after"]));
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

#[test]
fn external_import_before_a_constructor_rejection_does_not_hide_it() {
    let source = format!(
        "import os\nimport logging\n{}",
        ES2_12.replace("prefix=\"/feed\"", "prefix=\"/feed/\"")
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    assert_eq!(
        snap.rejections.len(),
        1,
        "one constructor rejection: {:?}",
        snap.rejections
    );
    assert_eq!(
        snap.rejections[0].site,
        site_of(&sources, "app.py", ("APIRouter(prefix=\"/feed/\")", 0)),
        "rejection points at the constructor"
    );
    assert_eq!(snap.rejections[0].app, Some(app_of(&sources)));
}

#[test]
fn in_repo_import_before_a_constructor_no_longer_hides_the_rejection() {
    // DESIGN 12.8 F1 (amended): a replayed in-repo import that writes nothing on the router is transparent.
    let source = format!(
        "from core.models import User\n{}",
        ES2_12.replace("prefix=\"/feed\"", "prefix=\"/feed/\"")
    );
    let sources = [
        ("core/models.py", "User = 1\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    assert_eq!(snap.rejections.len(), 1, "{:?}", snap.rejections);
    assert_eq!(
        snap.rejections[0].site,
        site_of(&sources, "app.py", ("APIRouter(prefix=\"/feed/\")", 0)),
        "rejection points at the constructor"
    );
}

// ---- F3: path parameters ------------------------------------------------------------------------

#[test]
fn path_parameters_compile() {
    let source = format!(
        "{HDR}{APP_NEW}router = APIRouter()\n\
         @router.get(\"/{{item_id}}\")\ndef a(): pass\n\
         @router.get(\"/reports/{{report_id:int}}\")\ndef b(): pass\n\
         @router.get(\"/files/{{p:path}}\")\ndef c(): pass\n\
         @router.put(\"/{{org}}/members/{{user_id:uuid}}/{{ratio:float}}/{{name:str}}\")\ndef d(): pass\n\
         app.include_router(router, prefix=\"/v1\")\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    let leaf = [
        "/{item_id}",
        "/reports/{report_id:int}",
        "/files/{p:path}",
        "/{org}/members/{user_id:uuid}/{ratio:float}/{name:str}",
    ];
    assert_eq!(paths(&snap, &router), strs(&leaf), "router slots");
    assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "no stop");
    let copies: Vec<String> = leaf.iter().map(|p| format!("/v1{p}")).collect();
    assert_eq!(paths(&snap, &app_of(&sources)), copies, "app copies");
}

#[test]
fn unknown_converters_and_duplicate_names_stay_refused() {
    // K2 plus the certificate's other refusals: a plain slot first, then the refused path.
    for (label, path) in [
        ("unknown converter", "/{session_id:session}"),
        ("duplicate name", "/{id}/x/{id}"),
        ("stray open brace", "/a{b"),
        ("empty braces", "/{}"),
    ] {
        let source = format!(
            "{HDR}{APP_NEW}router = APIRouter()\n@router.get(\"/ok\")\ndef a(): pass\n\
             @router.get(\"{path}\")\ndef b(): pass\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(
            paths(&snap, &router),
            strs(&["/ok"]),
            "{label}: only the plain slot"
        );
        assert_eq!(stop_reasons(&snap).len(), 1, "{label}: one stop");
    }
}

#[test]
fn composed_duplicate_parameter_names_refuse_the_copy() {
    // `/{org}` under prefix `/{org}` raises "Duplicated param name" in Starlette.
    let source = format!(
        "{HDR}{APP_NEW}router = APIRouter()\n@router.get(\"/{{org}}\")\ndef a(): pass\n\
         app.include_router(router, prefix=\"/{{org}}\")\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    assert_eq!(
        paths(&snap, &app_of(&sources)),
        Vec::<String>::new(),
        "no composed copy"
    );
    assert_eq!(snap.copies().len(), 0);
}

// ---- F2: metadata keywords ----------------------------------------------------------------------

#[test]
fn metadata_keywords_are_ignorable() {
    let source = format!(
        "from fastapi import status\n{HDR}\n\
         class UserPublic:\n    id: int\n\nclass ORJSONResponse:\n    pass\n\n\
         {APP_NEW}router = APIRouter()\n\n\
         @router.get(\"/me\", response_model=UserPublic,\n\
         \x20   status_code=status.HTTP_200_OK, summary=\"Read me\", tags=[\"users\"],\n\
         \x20   openapi_extra={{\"x-k\": \"v\"}}, responses={{404: {{\"description\": \"nf\"}}}},\n\
         \x20   response_class=ORJSONResponse, deprecated=True, include_in_schema=False,\n\
         \x20   response_model_exclude_none=True)\ndef me(): pass\n\n\
         @router.post(\"/{{item_id}}\", response_model=list[UserPublic] | None, summary=\"x\")\n\
         def post_item(): pass\n\n\
         @router.api_route(\"/any\", methods=[\"GET\"], tags=[\"t\"], dependencies=[])\n\
         def any_route(): pass\n\n\
         def h(): pass\n\
         router.add_api_route(\"/added\", h, response_model=UserPublic, summary=\"s\")\n\
         app.include_router(router)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    assert_eq!(
        paths(&snap, &router),
        strs(&["/me", "/{item_id}", "/any", "/added"]),
        "slots with metadata keywords"
    );
    assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "no stop");
    assert_eq!(snap.copies().len(), 4);
}

#[test]
fn constructor_metadata() {
    // embed_server.py shape plus APIRouter(responses=..), include_in_schema on both.
    let source = format!(
        "{HDR}\
         app = FastAPI(title=\"Embed\", version=\"1.0\", include_in_schema=False)\n\
         api = APIRouter(prefix=\"/api\", responses={{404: {{\"description\": \"Not found\"}}}},\n\
         \x20   include_in_schema=False)\n\n\
         @app.get(\"/health\", summary=\"Health\")\ndef health(): pass\n\n\
         @api.get(\"/x\")\ndef x(): pass\n\
         app.include_router(api)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let app = owner(&sources, "app.py", "app", "FastAPI(title", 0);
    let api = owner(&sources, "app.py", "api", "APIRouter(prefix", 0);
    assert_eq!(paths(&snap, &api), strs(&["/api/x"]), "router slot");
    assert_eq!(
        paths(&snap, &app),
        strs(&["/health", "/api/x"]),
        "app slots"
    );
    assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "no stop");
}

#[test]
fn non_inert_or_unlisted_metadata_stays_refused() {
    // K5: uncertified calls in `dependencies=` stay refused (certified Depends/Security: F2b below).
    let cases = [
        ("call value", "summary=_(\"x\")"),
        (
            "uncertified call in dependencies",
            "dependencies=[MyDepends(x)]",
        ),
        ("unique id callback", "generate_unique_id_function=make_id"),
        ("route_class_override", "route_class_override=Timed"),
        ("keyword splat", "**opts"),
        ("unlisted keyword", "mystery=1"),
        ("responses not dict of dicts", "responses={404: \"nf\"}"),
        (
            "call value in response_model",
            "response_model=make_model()",
        ),
    ];
    for (label, keyword) in cases {
        let source = format!(
            "from fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}router = APIRouter()\n\
             @router.get(\"/ok\")\ndef a(): pass\n\
             router.add_api_route(\"/bad\", a, {keyword})\n\
             @router.get(\"/after\")\ndef b(): pass\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(
            paths(&snap, &router),
            strs(&["/ok"]),
            "{label}: sequence cut at the refusal"
        );
        assert_eq!(stop_reasons(&snap).len(), 1, "{label}: one stop");
    }
}

#[test]
fn constructor_keywords_that_stay_refused() {
    // K3 route_class, K4 lifespan, and an empty title (FastAPI.setup asserts a truthy title).
    let cases = [
        (
            "route_class",
            "router = APIRouter(route_class=Timed)\n",
            "router",
        ),
        ("lifespan", "app2 = FastAPI(lifespan=lifespan)\n", "app2"),
        (
            "empty title",
            "app2 = FastAPI(title=\"\", version=\"1\")\n",
            "app2",
        ),
        ("on_startup", "app2 = FastAPI(on_startup=[boot])\n", "app2"),
    ];
    for (label, line, binding) in cases {
        let source = format!("{HDR}{APP_NEW}{line}@{binding}.get(\"/ok\")\ndef a(): pass\n");
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let bad = snap
            .sequences
            .iter()
            .find(|(id, _)| id.binding == binding)
            .map_or(0, |(_, s)| s.len());
        assert_eq!(bad, 0, "{label}: no slot on the refused constructor");
    }
}

// ---- F4: a refused child mount leaves the parent's version incomplete ------------------------------

const F4_BASE: &str = "class Settings:\n    ENVIRONMENT = \"local\"\nsettings = Settings()\n\
                       leaf = APIRouter()\nmiddle = APIRouter()\n\n\
                       @leaf.get(\"/x\")\ndef x(): pass\n";

#[test]
fn refused_child_mount_leaves_version_incomplete() {
    let source = format!(
        "{HDR}{APP_NEW}{F4_BASE}\nif settings.ENVIRONMENT == \"local\":\n\
         \x20   middle.include_router(leaf, prefix=\"/v1\")\n\napp.include_router(middle)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let middle = owner(&sources, "app.py", "middle", "APIRouter()", 1);
    assert_eq!(snap.mounts.len(), 2);
    assert_eq!(
        snap.mounts[0].reasons,
        vec![("setup", "setup_guard_unproven".to_string())],
        "the guarded inner mount is mount-only"
    );
    assert_eq!(
        paths(&snap, &middle),
        Vec::<String>::new(),
        "nothing written on middle"
    );
    assert!(
        snap.stops.iter().all(|s| s.owner != middle),
        "middle's sequence has no stop: the uncertainty lives in the downstream version"
    );
    let outer = &snap.mounts[1];
    assert!(
        outer.version.as_ref().is_some_and(|v| !v.complete),
        "no complete version after a refused earlier mount into the child: {:?}",
        outer.version
    );
    assert_eq!(
        outer.reasons,
        vec![("setup", "setup_order_unproven".to_string())],
        "outer include is mount-only"
    );
    assert_eq!(
        paths(&snap, &app_of(&sources)),
        Vec::<String>::new(),
        "no app copies"
    );
}

#[test]
fn unguarded_child_mount_keeps_a_complete_version() {
    // Control for F4: the same file without the `if` composes `/v1/x` into the app.
    let source = format!(
        "{HDR}{APP_NEW}{F4_BASE}\nmiddle.include_router(leaf, prefix=\"/v1\")\n\napp.include_router(middle)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    assert_eq!(paths(&snap, &app_of(&sources)), strs(&["/v1/x"]));
    assert!(snap.mounts[1]
        .version
        .as_ref()
        .is_some_and(|v| v.complete && v.len == 1));
}

#[test]
fn cross_module_child_is_copied_and_the_parent_version_complete() {
    // K6: full-stack api/main.py shape. DESIGN 12.8 F1 (amended): a replayed in-repo import that
    // writes nothing on the router is transparent, so the child is copied through both parents.
    let child = "from fastapi import APIRouter\nrouter = APIRouter()\n\n@router.get(\"/x\")\ndef x(): pass\n";
    let source = format!(
        "from routes.private import router as private_router\n{HDR}{APP_NEW}\
         middle = APIRouter()\nmiddle.include_router(private_router, prefix=\"/v1\")\n\
         app.include_router(middle)\n"
    );
    let sources = [
        ("routes/private.py", child),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    assert_eq!(snap.mounts.len(), 2);
    assert!(
        snap.mounts[0].reasons.is_empty(),
        "cross-module child mount is admitted: {:?}",
        snap.mounts[0].reasons
    );
    assert!(snap.mounts[0].version.as_ref().is_some_and(|v| v.complete));
    assert_eq!(snap.copies().len(), 2, "one copy per parent");
    assert_eq!(paths(&snap, &app_of(&sources)), strs(&["/v1/x"]));
    assert!(
        snap.mounts[1]
            .version
            .as_ref()
            .is_some_and(|v| v.complete && v.len == 1),
        "outer version complete: {:?}",
        snap.mounts[1].version
    );
}

#[test]
fn real_file_shape_combines_the_folds() {
    // users.py shape end to end: top imports (stdlib, pydantic, in-repo), metadata keywords,
    // `{item_id}` paths, a constructor with `responses=`, then the include. RED on the unfolded
    // producer for three independent reasons (F1, F2, F3), green once all three land.
    let source = format!(
        "import logging\nimport asyncio\nfrom typing import Any\nfrom pydantic import BaseModel\n\
         from core.deps import get_db\nfrom fastapi import status\n{HDR}\n\
         logger = logging.getLogger(__name__)\n\nclass ItemPublic(BaseModel):\n    id: int\n\n\
         {APP_NEW}router = APIRouter(prefix=\"/items\", tags=[\"items\"],\n\
         \x20   responses={{404: {{\"description\": \"Not found\"}}}})\n\n\
         @router.get(\"/{{item_id}}\", response_model=ItemPublic, summary=\"Read\",\n\
         \x20   status_code=status.HTTP_200_OK, openapi_extra={{\"x\": 1}})\ndef read(): pass\n\n\
         @router.delete(\"/{{item_id}}\", status_code=status.HTTP_204_NO_CONTENT)\ndef drop(): pass\n\n\
         app.include_router(router, prefix=\"/api\")\n"
    );
    let sources = [
        ("core/deps.py", "def get_db(): pass\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter(prefix", 0);
    assert_eq!(
        paths(&snap, &router),
        strs(&["/items/{item_id}", "/items/{item_id}"])
    );
    assert_eq!(
        paths(&snap, &app_of(&sources)),
        strs(&["/api/items/{item_id}", "/api/items/{item_id}"])
    );
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

// ---- F2b: `dependencies=` of import-proven Depends/Security (DESIGN 12.8, FIX-LIST 11) ---------------

fn dep_fixture(imports: &str, dep: &str, site: &str) -> String {
    let head = format!(
        "import logging\nfrom typing import Any\n{imports}\n{APP_NEW}router = APIRouter()\n\
         def get_user(): pass\n\n@router.get(\"/ok\")\ndef a(): pass\n"
    );
    let bad = match site {
        "decorator" => format!(
            "@router.get(\"/bad\", dependencies={dep}, response_model=list[int])\ndef b(): pass\n"
        ),
        "api_route" => format!(
            "@router.api_route(\"/bad\", methods=[\"GET\"], dependencies={dep})\ndef b(): pass\n"
        ),
        _ => format!("router.add_api_route(\"/bad\", a, dependencies={dep})\n"),
    };
    format!("{head}{bad}@router.get(\"/after\")\ndef c(): pass\n")
}

#[test]
fn certified_dependencies_are_transparent() {
    let std = "from fastapi import APIRouter, Depends, FastAPI, Security\n\
               from core import deps\n";
    let alias = "from fastapi import APIRouter, FastAPI\nfrom fastapi import Depends as D\n";
    let modalias = "import fastapi as fa\nfrom fastapi import APIRouter, FastAPI\n";
    let cases = [
        ("list", std, "[Depends(get_user)]"),
        ("tuple", std, "(Depends(get_user),)"),
        ("empty list", std, "[]"),
        ("Security", std, "[Security(get_user)]"),
        (
            "Security scopes literal",
            std,
            "[Security(get_user, scopes=[\"a\"])]",
        ),
        ("dotted path", std, "[Depends(deps.get_user)]"),
        ("several", std, "[Depends(get_user), Security(deps.other)]"),
        ("alias D", alias, "[D(get_user)]"),
        ("module alias fa", modalias, "[fa.Depends(get_user)]"),
    ];
    for site in ["decorator", "api_route", "add_api_route"] {
        for (label, imports, dep) in cases {
            let source = dep_fixture(imports, dep, site);
            let sources = [
                ("core/__init__.py", ""),
                ("core/deps.py", "def get_user(): pass\ndef other(): pass\n"),
                other(),
                ("app.py", source.as_str()),
            ];
            let snap = collect_snapshots(&parsed(&sources));
            let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
            assert_eq!(
                paths(&snap, &router),
                strs(&["/ok", "/bad", "/after"]),
                "{site} {label}: all slots"
            );
            assert_eq!(
                stop_reasons(&snap),
                Vec::<String>::new(),
                "{site} {label}: no stop"
            );
        }
    }
}

#[test]
fn uncertified_dependencies_stay_refused() {
    let std = "from fastapi import APIRouter, Depends, FastAPI\n";
    let cases: [(&str, &str, &str); 8] = [
        ("call in value", std, "make_deps()"),
        ("nested call", std, "[Depends(make())]"),
        ("lambda", std, "[lambda: 1]"),
        ("comprehension", std, "[Depends(f) for f in fs]"),
        ("uncertified callee", std, "[MyDepends(get_user)]"),
        (
            "Depends from an in-repo module",
            "from fastapi import APIRouter, FastAPI\nfrom core.mine import Depends\n",
            "[Depends(get_user)]",
        ),
        (
            "Depends shadowed by a local def",
            "from fastapi import APIRouter, Depends, FastAPI\n\
             def Depends(f):\n    return f\n",
            "[Depends(get_user)]",
        ),
        (
            "nested call in keyword",
            std,
            "[Depends(get_user, use_cache=flag())]",
        ),
    ];
    for site in ["decorator", "api_route", "add_api_route"] {
        for (label, imports, dep) in cases {
            let source = dep_fixture(imports, dep, site);
            let sources = [
                ("core/__init__.py", ""),
                ("core/mine.py", "def Depends(f): return f\n"),
                other(),
                ("app.py", source.as_str()),
            ];
            let snap = collect_snapshots(&parsed(&sources));
            let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
            let got = paths(&snap, &router);
            assert!(
                !got.contains(&"/bad".to_string()) && !got.contains(&"/after".to_string()),
                "{site} {label}: refused at /bad and nothing after it, got {got:?}"
            );
            assert!(!stop_reasons(&snap).is_empty(), "{site} {label}: a stop");
        }
    }
}

#[test]
fn repository_own_fastapi_module_does_not_certify_depends() {
    // The repository's own `fastapi` package supplies Depends; the router comes from the real
    // library through a differently named import so the router itself stays recognised.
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
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    // Never certified: no slot for /bad whatever the router's own recognition does.
    assert!(
        !paths(&snap, &router).contains(&"/bad".to_string()),
        "/bad must not be admitted through a repository-owned Depends"
    );
    // Admitted control: the same module shape on the installed library admits both slots, so the
    // refusal above comes from the repository-owned `fastapi`, not from the fixture.
    let control = source.replace("fastapi_real", "fastapi");
    let sources = [other(), ("app.py", control.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    assert_eq!(paths(&snap, &router), strs(&["/ok", "/bad"]));
}

// Replaces `dependencies_stay_refused_on_constructors_and_includes` (my own earlier test, superseded
// by the controller's unified rule: the keyword is transparent on constructors and includes too).
const PUBLIC_ERRORS_DEF: &str = "PUBLIC_ERRORS = {404: {\"description\": \"nf\"}}\n";

#[test]
fn dependencies_are_transparent_on_constructors() {
    let heads = [
        ("prefix tags deps", "APIRouter(prefix=\"/agent\", tags=[\"agent\"], dependencies=[Depends(require_product_user)])", "APIRouter(prefix"),
        ("deps only", "APIRouter(dependencies=[Depends(_principal_writes)])", "APIRouter(dependencies"),
        ("deps and responses name", "APIRouter(dependencies=[Depends(_principal_writes)], responses=PUBLIC_ERRORS)", "APIRouter(dependencies"),
        ("name valued", "APIRouter(dependencies=_MANAGE)", "APIRouter(dependencies"),
    ];
    for (label, ctor, key) in heads {
        let source = format!(
            "import logging\nfrom typing import Any\nfrom fastapi import APIRouter, Depends, FastAPI\n\
             {APP_NEW}{PUBLIC_ERRORS_DEF}def require_product_user(): pass\n\
             def _principal_writes(): pass\n_MANAGE = [Depends(_principal_writes)]\n\
             router = {ctor}\n@router.get(\"/ok\")\ndef a(): pass\napp.include_router(router)\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", key, 0);
        assert_eq!(
            paths(&snap, &router),
            strs(&[if label.starts_with("prefix") {
                "/agent/ok"
            } else {
                "/ok"
            }]),
            "{label}: constructor slot"
        );
        assert_eq!(
            stop_reasons(&snap),
            Vec::<String>::new(),
            "{label}: no stop"
        );
        assert_eq!(
            paths(&snap, &app_of(&sources)).len(),
            1,
            "{label}: app copy"
        );
    }
}

#[test]
fn dependencies_are_transparent_on_include_router() {
    for (label, dep) in [
        ("depends", "[Depends(get_user)]"),
        ("name", "_MANAGE"),
        ("tuple", "(Depends(get_user),)"),
    ] {
        let source = format!(
            "import logging\nfrom fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}\
             def get_user(): pass\n_MANAGE = [Depends(get_user)]\nrouter = APIRouter()\n\
             @router.get(\"/ok\")\ndef a(): pass\n\
             app.include_router(router, prefix=\"/v1\", dependencies={dep})\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        assert_eq!(
            paths(&snap, &app_of(&sources)),
            strs(&["/v1/ok"]),
            "{label}: include copy"
        );
        assert_eq!(
            stop_reasons(&snap),
            Vec::<String>::new(),
            "{label}: no stop"
        );
    }
}

#[test]
fn name_valued_dependencies_on_registrations_are_transparent() {
    // tick-stock shape: `_MANAGE = [Depends(x)]` above, `dependencies=_MANAGE` on registrations.
    for site in ["decorator", "api_route", "add_api_route"] {
        let std = "from fastapi import APIRouter, Depends, FastAPI\n_MANAGE = [Depends(print)]\n";
        let source = dep_fixture(std, "_MANAGE", site);
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(
            paths(&snap, &router),
            strs(&["/ok", "/bad", "/after"]),
            "{site}: all slots"
        );
        assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "{site}: no stop");
    }
}

#[test]
fn dependencies_with_inert_splats_are_transparent() {
    let source = dep_fixture(
        "from fastapi import APIRouter, Depends, FastAPI\nimport core.deps as cd\n",
        "[*BASE, *cd.EXTRA, Depends(get_user)]",
        "decorator",
    );
    let sources = [
        ("core/__init__.py", ""),
        ("core/deps.py", "EXTRA = []\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    assert_eq!(paths(&snap, &router), strs(&["/ok", "/bad", "/after"]));
}

#[test]
fn dependencies_still_refused_on_constructors_and_includes_when_not_inert() {
    let cases = [
        ("call in value", "make_deps()"),
        ("nested call", "[Depends(make())]"),
        ("comprehension", "[Depends(f) for f in fs]"),
        ("lambda", "[lambda: 1]"),
        ("uncertified callee", "[MyDepends(f)]"),
    ];
    for (label, dep) in cases {
        let ctor = format!(
            "from fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}\
             router = APIRouter(dependencies={dep})\n@router.get(\"/ok\")\ndef a(): pass\n"
        );
        let sources = [other(), ("app.py", ctor.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter(dependencies", 0);
        assert_eq!(
            paths(&snap, &router),
            Vec::<String>::new(),
            "{label}: constructor"
        );
        let inc = format!(
            "from fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}router = APIRouter()\n\
             @router.get(\"/ok\")\ndef a(): pass\n\
             app.include_router(router, dependencies={dep})\n"
        );
        let sources = [other(), ("app.py", inc.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        assert_eq!(snap.copies().len(), 0, "{label}: include_router: no copies");
    }
    // FastAPI(...) keeps refusing (zero incidence).
    let app2 = format!(
        "from fastapi import APIRouter, Depends, FastAPI\n{APP_NEW}\
         app2 = FastAPI(dependencies=[Depends(get_user)])\n@app2.get(\"/ok\")\ndef a(): pass\n"
    );
    let sources = [other(), ("app.py", app2.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let n = snap
        .sequences
        .iter()
        .find(|(id, _)| id.binding == "app2")
        .map_or(0, |(_, s)| s.len());
    assert_eq!(n, 0, "FastAPI(dependencies=..) stays refused");
}

// ---- B: inert value grammar -----------------------------------------------------------------------

#[test]
fn bare_name_and_dotted_values_are_inert() {
    let source = format!(
        "import logging\nfrom fastapi import APIRouter, FastAPI\nfrom core import deps\n\
         {APP_NEW}{PUBLIC_ERRORS_DEF}router = APIRouter(responses=PUBLIC_ERRORS)\n\n\
         @router.get(\"/a\", responses=deps.COMMON_ERRORS, summary=\"A\")\ndef a(): pass\n\
         @router.get(\"/b\", responses=PUBLIC_ERRORS)\ndef b(): pass\n\
         app.include_router(router)\n"
    );
    let sources = [
        ("core/__init__.py", ""),
        ("core/deps.py", "COMMON_ERRORS = {}\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter(responses", 0);
    assert_eq!(paths(&snap, &router), strs(&["/a", "/b"]));
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

#[test]
fn dict_splats_and_name_keys_are_inert() {
    let source = format!(
        "import logging\nfrom fastapi import APIRouter, FastAPI\nfrom core import consts\n\
         {APP_NEW}I18N_KEY = \"x-i18n\"\nCREATED_RESPONSES = {{}}\nrouter = APIRouter()\n\n\
         @router.post(\"\", summary=\"Create an API key\",\n\
         \x20   openapi_extra={{I18N_KEY: \"api_keys_create\", **CREATED_RESPONSES}})\ndef c(): pass\n\
         @router.post(\"/d\", openapi_extra={{consts.KEY: 1, **consts.EXTRA}})\ndef d(): pass\n\
         app.include_router(router, prefix=\"/keys\")\n"
    );
    let sources = [
        ("core/__init__.py", ""),
        ("core/consts.py", "KEY = 'k'\nEXTRA = {}\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
    assert_eq!(paths(&snap, &router), strs(&["", "/d"]));
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

#[test]
fn responses_entry_values_that_are_names_are_inert() {
    // Yuxi events.py shape: an entry value that is a name or dotted path (its shape is out of
    // model), on a registration and on a constructor.
    let source = format!(
        "import logging\nfrom fastapi import APIRouter, FastAPI\nfrom core import deps\n\
         {APP_NEW}{PUBLIC_ERRORS_DEF}SSE_RESPONSE = {{\"description\": \"stream\"}}\n\
         router = APIRouter(responses={{200: SSE_RESPONSE}})\n\n\
         @router.get(\"/events\", responses={{200: SSE_RESPONSE}})\ndef events(): pass\n\
         @router.get(\"/more\", responses={{200: deps.SSE, 404: PUBLIC_ERRORS}})\ndef more(): pass\n\
         app.include_router(router)\n"
    );
    let sources = [
        ("core/__init__.py", ""),
        ("core/deps.py", "SSE = {}\n"),
        other(),
        ("app.py", source.as_str()),
    ];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter(responses", 0);
    assert_eq!(paths(&snap, &router), strs(&["/events", "/more"]));
    assert_eq!(stop_reasons(&snap), Vec::<String>::new());
}

#[test]
fn responses_entry_values_that_are_literal_non_dicts_stay_refused() {
    for (label, entry) in [
        ("number", "{200: 5}"),
        ("list display", "{200: [1]}"),
        ("string", "{200: \"x\"}"),
    ] {
        let source = format!(
            "from fastapi import APIRouter, FastAPI\n{APP_NEW}router = APIRouter()\n\
             @router.get(\"/ok\")\ndef a(): pass\n\
             router.add_api_route(\"/bad\", a, responses={entry})\n\
             @router.get(\"/after\")\ndef b(): pass\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(paths(&snap, &router), strs(&["/ok"]), "{label}: cut");
        assert_eq!(stop_reasons(&snap).len(), 1, "{label}: one stop");
    }
}

#[test]
fn non_inert_values_stay_refused() {
    let cases = [
        ("call", "openapi_extra=build()"),
        ("splat of call", "openapi_extra={**make()}"),
        ("splat of expression", "openapi_extra={**(a or b)}"),
        ("comprehension", "openapi_extra={k: 1 for k in ks}"),
        ("lambda", "summary=lambda: 1"),
        ("f-string with call", "summary=f\"{make()}\""),
        ("call in dict value", "openapi_extra={\"k\": make()}"),
    ];
    for (label, keyword) in cases {
        let source = format!(
            "from fastapi import APIRouter, FastAPI\n{APP_NEW}router = APIRouter()\n\
             @router.get(\"/ok\")\ndef a(): pass\n\
             router.add_api_route(\"/bad\", a, {keyword})\n\
             @router.get(\"/after\")\ndef b(): pass\n"
        );
        let sources = [other(), ("app.py", source.as_str())];
        let snap = collect_snapshots(&parsed(&sources));
        let router = owner(&sources, "app.py", "router", "APIRouter()", 0);
        assert_eq!(paths(&snap, &router), strs(&["/ok"]), "{label}: cut");
        assert_eq!(stop_reasons(&snap).len(), 1, "{label}: one stop");
    }
}

#[test]
fn constructor_without_prefix_gives_the_bare_leaf() {
    // The other side of the prefixed-constructor row: no `prefix=` leaves the leaf as written.
    let source = format!(
        "from fastapi import APIRouter, Depends, FastAPI\n\
         {APP_NEW}def guard(): pass\n\
         router = APIRouter(dependencies=[Depends(guard)])\n\
         @router.get(\"/ok\")\ndef a(): pass\napp.include_router(router)\n"
    );
    let sources = [other(), ("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let router = owner(&sources, "app.py", "router", "APIRouter(dependencies", 0);
    assert_eq!(
        paths(&snap, &router),
        strs(&["/ok"]),
        "bare leaf without a constructor prefix"
    );
    assert_eq!(stop_reasons(&snap), Vec::<String>::new(), "no stop");
}
mod closing;
mod known_limits;
mod regress;
