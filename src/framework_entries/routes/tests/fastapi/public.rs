use super::*;
use crate::api::{nav_session, NavOptions};
use crate::navigation::routes::{list, RouteFormat};
use crate::repo_loader::SkipReason;
use serde_json::Value;

const IMPORTS: &str = "from fastapi import FastAPI, APIRouter\n";
const APP: &str = "FastAPI(docs_url=None, redoc_url=None, openapi_url=None)";
const UNSUPPORTED: Reason = Reason::UnsupportedRegistration;

fn query(sources: &[(&str, &str)], entry: Option<&str>) -> Result<RouteTable, EntryError> {
    let files = parsed(sources);
    for file in files.values() {
        assert_eq!(file.parse_error_count, 0, "fixture syntax in {}", file.path);
    }
    routes(
        &files,
        &CallGraph::empty(),
        &ManifestSnapshot::default(),
        entry.map(RootSelector::parse).transpose()?,
    )
}

fn inferred(source: &str) -> RouteTable {
    query(&[("app.py", source)], None).unwrap()
}

fn active(table: &RouteTable, proven: usize, unproven: usize, candidates: usize, mounts: usize) {
    let summary = table.summary();
    assert_eq!(
        summary.enabled_adapters,
        [Framework::FastApi, Framework::Flask].into(),
        "missing FastAPI activation: {summary:?}"
    );
    assert_eq!(summary.registrations, proven + unproven, "{summary:?}");
    assert_eq!(summary.proven, proven, "{summary:?}");
    assert_eq!(summary.unproven, unproven, "{summary:?}");
    assert_eq!(summary.candidates, candidates, "{summary:?}");
    assert_eq!(summary.mounts, mounts, "{summary:?}");
    for row in table
        .routes()
        .iter()
        .filter(|r| r.framework == Framework::FastApi)
    {
        let wire = serde_json::to_value(row).unwrap();
        assert!(wire.get("conflicts").is_none(), "{wire}");
        assert!(wire.get("superseded_keys").is_none(), "{wire}");
        for path in wire["paths"].as_array().unwrap() {
            assert_eq!(path.get("shadowed"), Some(&Value::Null), "{path}");
            assert_eq!(path["binding_blocked"], "any", "{path}");
        }
    }
}

fn site(sources: &[(&str, &str)], file: &str, text: &str) -> Site {
    let start_byte = byte_of(sources, file, (text, 0));
    Site {
        file: file.into(),
        start_byte,
        end_byte: start_byte + text.len(),
        line: line_at(sources, file, start_byte),
    }
}

fn app_id(sources: &[(&str, &str)], binding: &str, nth: usize) -> RouterId {
    router_id(sources, ("app.py", binding, ("FastAPI(", nth)))
}

fn router_receiver(identity: RouterId) -> Receiver {
    Receiver::Router {
        identity,
        proof: None,
    }
}

fn unproven(reason: Reason) -> Receiver {
    Receiver::Unproven { reason }
}

fn row_at<'a>(table: &'a RouteTable, site: &Site) -> &'a Route {
    let found: Vec<_> = table.routes().iter().filter(|r| &r.site == site).collect();
    assert_eq!(
        found.len(),
        1,
        "expected one source row at {site:?}: {found:?}"
    );
    assert_eq!(found[0].framework, Framework::FastApi);
    found[0]
}

fn row_with_path<'a>(table: &'a RouteTable, literal: &str) -> &'a Route {
    let found: Vec<_> = table
        .routes()
        .iter()
        .filter(|r| {
            r.framework == Framework::FastApi
                && r.declaration
                    .as_ref()
                    .and_then(|d| d.path.literal.as_deref())
                    == Some(literal)
        })
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected one FastAPI row for {literal:?}: {found:?}"
    );
    found[0]
}

fn full_paths(row: &Route) -> Vec<(&RouterId, &str)> {
    row.paths
        .iter()
        .filter_map(|p| match &p.status {
            ExposureStatus::Full { value } => Some((p.root.as_ref().unwrap(), value.as_str())),
            _ => None,
        })
        .collect()
}

fn diagnostic(table: &RouteTable, site: Site, reason: Reason) {
    let expected = Diagnostic { site, reason };
    assert!(
        table.summary().diagnostics.contains(&expected),
        "missing {expected:?}: {:?}",
        table.summary().diagnostics
    );
}

#[test]
fn source_rows_keep_protocol_methods_callbacks_and_byte_spans() {
    let first = "app.add_api_route('/default', h)";
    let second = "app.add_api_websocket_route('/socket', endpoint=ws)";
    let empty = "@app.api_route('/empty', methods=[], operation_id='empty')";
    let get = "@app.get('/socket')";
    let source = format!(
        "{IMPORTS}app = {APP}\ndef h(): pass\nasync def ws(socket): pass\n\
         {first}; {second}\n{empty}\ndef empty(): pass\n{get}\ndef read(): pass\n"
    );
    let sources = [("app.py", source.as_str())];
    let table = inferred(&source);
    active(&table, 4, 0, 0, 0);
    let app = app_id(&sources, "app", 0);
    let first_site = site(&sources, "app.py", first);
    let second_site = site(&sources, "app.py", second);
    assert_eq!(first_site.line, second_site.line);
    assert!(first_site.end_byte < second_site.start_byte);
    for (text, protocol, literal, methods, default, callback) in [
        (
            first,
            "http",
            "/default",
            json!(null),
            json!({"known":["GET"]}),
            "h",
        ),
        (
            second,
            "websocket",
            "/socket",
            json!(null),
            Value::Null,
            "ws",
        ),
        (
            empty,
            "http",
            "/empty",
            json!({"known":[]}),
            Value::Null,
            "empty",
        ),
        (
            get,
            "http",
            "/socket",
            json!({"known":["GET"]}),
            Value::Null,
            "read",
        ),
    ] {
        let row = row_at(&table, &site(&sources, "app.py", text));
        assert_eq!(row.receiver, router_receiver(app.clone()));
        let wire = serde_json::to_value(row).unwrap();
        assert_eq!(wire["protocol"], protocol);
        assert_eq!(
            wire["path"],
            json!({"raw":format!("'{literal}'"), "literal":literal})
        );
        assert_eq!(wire.get("methods"), Some(&methods));
        assert_eq!(
            wire.get("default_methods"),
            default.as_object().map(|_| &default)
        );
        assert_eq!(row.reason, None);
        assert_eq!(row.candidate, None);
        assert_eq!(full_paths(row), [(&app, literal)]);
        let [slot] = row.callbacks.as_slice() else {
            panic!("{text}: {:?}", row.callbacks)
        };
        let CallbackStatus::Resolved { identity, .. } = &slot.status else {
            panic!("{slot:?}")
        };
        assert_eq!(slot.position, 0);
        assert_eq!(slot.delegate, None);
        assert_eq!(identity.name, callback);
        assert_eq!(identity.file, "app.py");
        let anchor = match callback {
            "h" => "def h(",
            "ws" => "async def ws(",
            _ => text,
        };
        assert_eq!(identity.start_byte, source.find(anchor).unwrap());
    }
}

#[test]
fn overlaps_keep_both_installations_without_dispatch_credit() {
    let source = format!(
        "{IMPORTS}app = {APP}\n@app.get('/items/{{item}}')\ndef param(item): pass\n\
         @app.get('/items/new')\ndef literal(): pass\n"
    );
    let table = inferred(&source);
    active(&table, 2, 0, 0, 0);
    let sources = [("app.py", source.as_str())];
    let app = app_id(&sources, "app", 0);
    for path in ["/items/{item}", "/items/new"] {
        assert_eq!(full_paths(row_with_path(&table, path)), [(&app, path)]);
    }
    assert!(table.summary().diagnostics.is_empty());
    assert!(table.summary().failed_roots.is_empty());
}

#[test]
fn copies_share_one_origin_and_keep_orphan_suffixes() {
    let source = format!(
        "{IMPORTS}app = {APP}\nr = APIRouter(prefix='/child')\nempty = APIRouter()\n\
         @r.get('/x')\ndef x(): pass\napp.include_router(r, prefix='/v1')\n\
         app.include_router(r, prefix='/v2')\napp.include_router(empty)\n"
    );
    let sources = [("app.py", source.as_str())];
    let table = inferred(&source);
    active(&table, 1, 0, 0, 3);
    let app = app_id(&sources, "app", 0);
    let child = router_id(&sources, ("app.py", "r", ("APIRouter(", 0)));
    let empty = router_id(&sources, ("app.py", "empty", ("APIRouter(", 1)));
    let row = row_with_path(&table, "/x");
    assert_eq!(row.receiver, router_receiver(child.clone()));
    assert_eq!(
        full_paths(row),
        [(&app, "/v1/child/x"), (&app, "/v2/child/x")]
    );
    assert_eq!(row.paths.len(), 3);
    assert_eq!(row.paths[2].root, None);
    assert_eq!(
        row.paths[2].status,
        ExposureStatus::Suffix {
            value: "/child/x".into(),
            reason: Reason::NoKnownMount,
        }
    );
    for (mount, (call, receiver, prefix)) in table.mounts().iter().zip([
        (
            "app.include_router(r, prefix='/v1')",
            child.clone(),
            MountPrefix::Literal {
                value: "/v1".into(),
            },
        ),
        (
            "app.include_router(r, prefix='/v2')",
            child,
            MountPrefix::Literal {
                value: "/v2".into(),
            },
        ),
        ("app.include_router(empty)", empty, MountPrefix::Absent),
    ]) {
        assert_eq!(mount.site, site(&sources, "app.py", call));
        assert_eq!(mount.parent, router_receiver(app.clone()));
        assert_eq!(mount.child.receiver, router_receiver(receiver));
        assert_eq!(mount.prefix, prefix);
        assert_eq!((mount.alternative_ordinal, mount.child_ordinal), (0, 0));
        assert_eq!(mount.setup_guard, None);
    }
}

#[test]
fn router_only_inference_retains_composed_suffixes() {
    let source = format!(
        "{IMPORTS}p = APIRouter(prefix='/parent')\nc = APIRouter(prefix='/child')\n\
         @c.get('/x')\ndef x(): pass\np.include_router(c, prefix='/include')\n"
    );
    let table = inferred(&source);
    active(&table, 1, 0, 0, 1);
    let row = row_with_path(&table, "/x");
    assert_eq!(row.paths.len(), 2);
    for (path, suffix) in row
        .paths
        .iter()
        .zip(["/child/x", "/parent/include/child/x"])
    {
        assert_eq!(path.root, None);
        assert_eq!(
            path.status,
            ExposureStatus::Suffix {
                value: suffix.into(),
                reason: Reason::NoKnownMount,
            }
        );
    }
}

#[test]
fn empty_application_activates_inference() {
    let table = inferred(A);
    active(&table, 0, 0, 0, 0);
    assert!(table.summary().failed_roots.is_empty());
    assert!(table.summary().diagnostics.is_empty());
}

#[test]
fn guarded_include_keeps_its_site_prefix_and_guard_without_a_full_path() {
    let include = "app.include_router(r, prefix='/api')";
    let source = format!("{IMPORTS}app = {APP}\nr = APIRouter()\n@r.get('/x')\ndef x(): pass\nif enabled:\n    {include}\n");
    let table = inferred(&source);
    assert_eq!(
        table.summary().mounts,
        1,
        "missing FastAPI mount: {table:?}"
    );
    let mount = &table.mounts()[0];
    let sources = [("app.py", source.as_str())];
    assert_eq!(mount.site, site(&sources, "app.py", include));
    assert_eq!(
        mount.prefix,
        MountPrefix::Literal {
            value: "/api".into()
        }
    );
    assert_eq!(mount.setup_guard.as_deref(), Some("enabled"));
    diagnostic(&table, mount.site.clone(), Reason::SetupGuardUnproven);
    assert!(full_paths(row_with_path(&table, "/x")).is_empty());
    assert!(table.summary().failed_roots.is_empty());
}

#[test]
fn constructor_traced_refusal_activates_without_a_certified_root() {
    let source = format!("{A}publish(app)\n@app.get('/held')\ndef held(): pass\n");
    let table = inferred(&source);
    active(&table, 0, 1, 1, 0);
    let row = row_with_path(&table, "/held");
    assert_eq!(row.receiver, unproven(Reason::ReceiverUnproven));
    assert!(row.paths.is_empty());
    assert_eq!(row.reason, Some(Reason::ReceiverUnproven));
}

#[test]
fn unproved_formal_keeps_declaration_and_receiver_reason_on_callback() {
    let source = format!(
        "{A}def register(router):\n    @router.get('/held')\n    def held(): pass\n\
         @app.get('/ok')\ndef ok(): pass\n"
    );
    let table = inferred(&source);
    active(&table, 1, 1, 1, 0);
    let held = row_with_path(&table, "/held");
    assert_eq!(held.receiver, unproven(Reason::ReceiverUnproven));
    assert_eq!(held.candidate, Some(true));
    assert_eq!(held.reason, Some(Reason::ReceiverUnproven));
    assert!(held.paths.is_empty());
    let [callback] = held.callbacks.as_slice() else {
        panic!("{:?}", held.callbacks)
    };
    assert_eq!(callback.position, 0);
    assert!(matches!(
        callback.status,
        CallbackStatus::Unresolved {
            reason: Reason::ReceiverUnproven,
            ..
        }
    ));
    assert_eq!(callback.delegate, None);
    assert_eq!(full_paths(row_with_path(&table, "/ok")).len(), 1);
}

#[test]
fn imports_shadows_clients_and_generic_formals_leave_flask_alone() {
    let flask = "from flask import Flask\nfl = Flask(__name__)\n@fl.get('/same')\ndef f(): pass\n";
    let baseline = inferred(flask);
    let fake = "class FastAPI:\n    def get(self, path): return lambda fn: fn\n";
    for (label, extra, shadow) in [
        ("unused import", "from fastapi import FastAPI\n".into(), false),
        ("shadowed module", "from fastapi import FastAPI\napp = FastAPI()\n@app.get('/x')\ndef x(): pass\n".into(), true),
        ("shadowed name", format!("from fastapi import FastAPI\n{fake}app = FastAPI()\n@app.get('/x')\ndef x(): pass\n"), false),
        ("test client", "from fastapi.testclient import TestClient\nasync def target(scope, receive, send): pass\nclient = TestClient(target)\nclient.get('/x')\n".into(), false),
        ("lookalike", "from elsewhere import Router\nclient = Router()\n@client.get('/x')\ndef x(): pass\n".into(), false),
        ("untraced formal", "def register(router):\n    @router.get('/x')\n    def x(): pass\n".into(), false),
    ] {
        let source = format!("{flask}{extra}");
        let mut sources = vec![("app.py", source.as_str())];
        if shadow {
            sources.push(("fastapi.py", fake));
        }
        assert_eq!(query(&sources, None).unwrap(), baseline, "{label}");
    }
}

fn check_selected(use_identity: bool) {
    let source = format!(
        "{IMPORTS}app = {APP}\nother = {APP}\nr = APIRouter()\n\
         @r.get('/child')\ndef child(): pass\napp.include_router(r, prefix='/api')\n\
         @other.get('/other')\ndef separate(): pass\n\
         from flask import Flask, Blueprint\nfl = Flask(__name__)\nbp = Blueprint('bp', __name__)\n\
         @fl.get('/flask')\ndef f(): pass\n@bp.get('/leaf')\ndef leaf(): pass\nfl.register_blueprint(bp)\n"
    );
    let sources = [("app.py", source.as_str())];
    let app = app_id(&sources, "app", 0);
    let identity = serde_json::to_string(&app).unwrap();
    let entry = if use_identity { &identity } else { "app:app" };
    let table = query(&sources, Some(entry))
        .unwrap_or_else(|error| panic!("missing public FastAPI application for {entry}: {error}"));
    assert_eq!(
        table.summary().enabled_adapters,
        [Framework::FastApi, Framework::Flask].into()
    );
    assert!(table
        .routes()
        .iter()
        .all(|r| r.framework == Framework::FastApi));
    assert_eq!(table.mounts().len(), 1);
    assert_eq!(table.mounts()[0].parent, router_receiver(app.clone()));
    assert_eq!(
        full_paths(row_with_path(&table, "/child")),
        [(&app, "/api/child")]
    );
    for row in table.routes() {
        assert!(full_paths(row).iter().all(|(root, _)| *root == &app));
    }
}

#[test]
fn module_entry_selects_only_the_evidenced_application() {
    check_selected(false);
}

#[test]
fn serialized_entry_selects_only_the_evidenced_application() {
    check_selected(true);
}

#[test]
fn ambiguous_unproven_and_non_application_selectors_refuse() {
    let router = serde_json::to_string(&router_id(
        &[("app.py", OWNER)],
        ("app.py", "router", ("R()", 0)),
    ))
    .unwrap();
    for (sources, entries) in [
        (vec![("app.py", A), ("app/__init__.py", A)], vec!["app:app"]),
        (
            vec![("app.py", OWNER)],
            vec![
                "app:router",
                router.as_str(),
                "app:app",
                "app:factory()",
                "app.js#default",
            ],
        ),
        (
            vec![("app.py", "from fastapi import FastAPI\napp = object()\n")],
            vec!["app:app"],
        ),
    ] {
        for entry in entries {
            let error = query(&sources, Some(entry)).unwrap_err();
            let wire = RouteFormat::Json.render(Err(error), true);
            assert_eq!(
                serde_json::from_str::<Value>(&wire).unwrap(),
                json!({"error": {"entry": entry, "reason": "entry_unproven"}})
            );
            assert_eq!(wire.lines().count(), 1);
        }
    }
}

#[test]
fn mixed_listing_preserves_flask_lines_and_shared_span_diagnostic() {
    let legacy = "app.add_route('/legacy', read)";
    let source = format!("{}{legacy}\n", super::binding::mixed());
    let sources = [("app.py", source.as_str()), ("owner.py", OWNER)];
    let table = query(&sources, None).unwrap();
    active(&table, 2, 1, 1, 0);
    let held = row_with_path(&table, "/held");
    assert_eq!(held.receiver, unproven(Reason::ImportedUnproven));
    assert_eq!(held.reason, Some(Reason::ImportedUnproven));
    assert!(held.paths.is_empty());

    // Keep byte offsets by replacing native FastAPI provenance with an equal-width lookalike.
    let baseline = source.replacen(
        "from fastapi import FastAPI",
        "from unknown import FastAPI",
        1,
    );
    let flask = query(
        &[
            ("app.py", &baseline),
            ("owner.py", &OWNER.replace("fastapi", "unknown")),
        ],
        None,
    )
    .unwrap();
    let shared = Diagnostic {
        site: site(&sources, "app.py", "router"),
        reason: Reason::MultiWrite,
    };
    assert_eq!(flask.summary().diagnostics, [shared.clone()]);
    assert_eq!(
        table.summary().diagnostics,
        [
            shared,
            Diagnostic {
                site: site(&sources, "app.py", legacy),
                reason: UNSUPPORTED
            }
        ],
    );
    for (format, marker) in [
        (RouteFormat::Json, "\"framework\":\"flask\""),
        (RouteFormat::Text, "framework=\"flask\""),
    ] {
        for mounts in [false, true] {
            let flask_lines = |input| {
                format
                    .render(Ok(input), mounts)
                    .lines()
                    .filter(|line| line.contains(marker))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            let expected = flask_lines(flask.clone());
            assert_eq!(expected.len(), 1);
            assert_eq!(flask_lines(table.clone()), expected);
        }
    }
}

#[test]
fn historical_install_survives_failed_mount_but_later_sibling_does_not_install() {
    let failure = "app.include_router(r, prefix='bad')";
    let sibling = "app.include_router(r, prefix='/later')";
    let source = format!(
        "{IMPORTS}app = {APP}\nr = APIRouter()\n@app.get('/before')\ndef before(): pass\n\
         @r.get('/child')\ndef child(): pass\n{failure}\n{sibling}\n"
    );
    let sources = [("app.py", source.as_str())];
    let table = inferred(&source);
    let before = row_with_path(&table, "/before");
    active(&table, 2, 0, 0, 2);
    let app = app_id(&sources, "app", 0);
    assert_eq!(full_paths(before), [(&app, "/before")]);
    assert_eq!(
        table.summary().failed_roots,
        [FailedRoot {
            root: app,
            site: site(&sources, "app.py", failure),
            reason: UNSUPPORTED,
        }]
    );
    diagnostic(&table, site(&sources, "app.py", failure), UNSUPPORTED);
    assert!(full_paths(row_with_path(&table, "/child")).is_empty());
    assert!(table
        .mounts()
        .iter()
        .any(|m| m.site == site(&sources, "app.py", sibling)));
}

#[test]
fn slashless_install_keeps_candidate_and_withholds_full() {
    let source = format!("{IMPORTS}app = {APP}\n@app.get('bare')\ndef x(): pass\n");
    let table = inferred(&source);
    active(&table, 1, 0, 1, 0);
    let row = row_with_path(&table, "bare");
    assert_eq!(row.candidate, Some(true));
    assert_eq!(row.reason, Some(UNSUPPORTED));
    assert!(full_paths(row).is_empty());
    diagnostic(&table, row.site.clone(), UNSUPPORTED);
}

fn check_trigger(constructor: &str, event: &str, evidence: &str, refused_mount: bool) {
    let source = format!(
        "{IMPORTS}from starlette.routing import Route as StarRoute\nfrom missing import router as mystery\n\
         def endpoint(request): pass\napp = {constructor}\nother = {APP}\nr = APIRouter()\n\
         @r.get('/shared')\ndef shared(): pass\n@app.get('/affected')\ndef affected(): pass\n\
         @other.get('/independent')\ndef independent(): pass\n\
         app.include_router(r, prefix='/first')\nother.include_router(r, prefix='/second')\n{event}\n"
    );
    let sources = [("app.py", source.as_str())];
    let table = inferred(&source);
    active(&table, 3, 0, 2, if refused_mount { 3 } else { 2 });
    let other = app_id(&sources, "other", 1);
    let shared = row_with_path(&table, "/shared");
    let affected = row_with_path(&table, "/affected");
    for row in [shared, affected] {
        assert_eq!(row.candidate, Some(true));
        assert_eq!(row.reason, Some(UNSUPPORTED));
    }
    assert!(affected.paths.is_empty());
    assert_eq!(full_paths(shared), [(&other, "/second/shared")]);
    assert_eq!(
        shared.paths.len(),
        2,
        "one rooted copy and the router's own suffix"
    );
    let independent = row_with_path(&table, "/independent");
    assert_eq!(independent.candidate, None);
    assert_eq!(full_paths(independent), [(&other, "/independent")]);
    let evidence = site(&sources, "app.py", evidence);
    if refused_mount {
        let mount = table.mounts().iter().find(|m| m.site == evidence).unwrap();
        assert_eq!(mount.parent, router_receiver(app_id(&sources, "app", 0)));
        assert_eq!(mount.child.receiver, unproven(Reason::MountChildUnproven));
        assert_eq!(mount.prefix, MountPrefix::Absent);
        diagnostic(&table, evidence, Reason::MountChildUnproven);
    } else {
        diagnostic(&table, evidence, UNSUPPORTED);
    }
    assert!(table.summary().failed_roots.is_empty());
}

#[test]
fn unresolved_mount_withholds_only_the_affected_app() {
    let include = "app.include_router(mystery)";
    check_trigger(APP, include, include, true);
}

#[test]
fn route_class_withholds_only_the_affected_app() {
    let write = "app.router.route_class = object";
    check_trigger(APP, write, write, false);
}

#[test]
fn route_list_write_withholds_only_the_affected_app() {
    let write = "app.router.routes.append(object())";
    check_trigger(APP, write, write, false);
}

#[test]
fn route_object_seed_withholds_only_the_affected_app() {
    let seed = "StarRoute('/seed', endpoint)";
    let app = format!("FastAPI(openapi_url=None, routes=[{seed}])");
    check_trigger(&app, "", seed, false);
}

#[test]
fn overlapping_triggers_count_each_candidate_once() {
    let source = format!(
        "{IMPORTS}from starlette.routing import Route\nfrom missing import router as mystery\n\
         def endpoint(request): pass\napp = FastAPI(openapi_url=None, routes=[Route('/seed', endpoint)])\n\
         @app.get('/x')\ndef x(): pass\napp.router.route_class = object\n\
         app.router.routes.append(object())\napp.include_router(mystery)\n"
    );
    let table = inferred(&source);
    active(&table, 1, 0, 1, 1);
    let row = row_with_path(&table, "/x");
    assert_eq!(row.reason, Some(UNSUPPORTED));
    assert!(row.paths.is_empty());
}

#[test]
fn valid_and_disabled_docs_and_static_files_create_no_public_rows() {
    for docs in ["docs_url='/docs-custom'", "docs_url=None"] {
        let mount = "app.mount('/static', StaticFiles(directory='static'))";
        let legacy = "app.add_route('/legacy', x)";
        let source = format!(
            "{IMPORTS}from fastapi.staticfiles import StaticFiles\napp = FastAPI({docs})\n\
             @app.get('/x')\ndef x(): pass\n{mount}\n{legacy}\n"
        );
        let sources = [("app.py", source.as_str())];
        let table = inferred(&source);
        active(&table, 1, 0, 0, 0);
        assert_eq!(
            full_paths(row_with_path(&table, "/x")),
            [(&app_id(&sources, "app", 0), "/x")]
        );
        assert_eq!(
            table.summary().diagnostics,
            [
                Diagnostic {
                    site: site(&sources, "app.py", mount),
                    reason: UNSUPPORTED
                },
                Diagnostic {
                    site: site(&sources, "app.py", legacy),
                    reason: UNSUPPORTED
                },
            ]
        );
    }
}

#[test]
fn invalid_docs_keeps_get_as_a_candidate_without_full() {
    let source =
        format!("{IMPORTS}app = FastAPI(docs_url=\"docs\")\n@app.get('/x')\ndef x(): pass\n");
    let table = inferred(&source);
    active(&table, 1, 0, 1, 0);
    let row = row_with_path(&table, "/x");
    assert_eq!(row.candidate, Some(true));
    assert_eq!(row.reason, Some(UNSUPPORTED));
    assert!(full_paths(row).is_empty());
    diagnostic(&table, row.site.clone(), UNSUPPORTED);
}

#[test]
fn navigation_passes_parse_failed_inventory_to_projection() {
    let include = "app.include_router(router)";
    let source = format!(
        "{IMPORTS}app = {APP}\nrouter = APIRouter()\n@router.get('/x')\ndef x(): pass\n\
         import helpers\n{include}\n"
    );
    let sources = [("app.py", source.as_str())];
    let open = |broken| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("app.py"), &source).unwrap();
        if broken {
            std::fs::write(dir.path().join("helpers.py"), "$ $ $ $\n".repeat(20)).unwrap();
        }
        let session = nav_session(
            dir.path(),
            &NavOptions {
                no_cache: true,
                ..NavOptions::default()
            },
        )
        .unwrap();
        let parse_failed = session
            .repo
            .skipped
            .iter()
            .any(|skip| skip.path == "helpers.py" && skip.reason == SkipReason::ParseFailed);
        assert_eq!(
            parse_failed, broken,
            "fixture must exercise the loader inventory"
        );
        list(&session, None).unwrap()
    };
    let broken = open(true);
    let clean = open(false);
    let site = site(&sources, "app.py", include);
    assert_eq!(
        broken.mounts().iter().map(|m| &m.site).collect::<Vec<_>>(),
        [&site]
    );
    diagnostic(&broken, site, Reason::SetupOrderUnproven);
    active(&broken, 1, 0, 1, 1);
    assert!(full_paths(row_with_path(&broken, "/x")).is_empty());
    assert!(broken.summary().failed_roots.is_empty());
    active(&clean, 1, 0, 0, 1);
    assert_eq!(
        full_paths(row_with_path(&clean, "/x")),
        [(&app_id(&sources, "app", 0), "/x")]
    );
}
