use super::*;
use serde_json::{json, Value};

pub(super) const IMPORTS: &str = "from fastapi import FastAPI, APIRouter\n";
pub(super) const CHILD: &str = "r = APIRouter(prefix='/child')\n@r.get('/x')\ndef x(): pass\n";
pub(super) const INCLUDE: &str = "app.include_router(r, prefix='/api')";
pub(super) const INCOMPLETE: &str = "incomplete_applications";

pub(super) fn query(
    sources: &[(&str, &str)],
    entry: Option<&str>,
) -> Result<RouteTable, EntryError> {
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

pub(super) fn site(file: &str, source: &str, anchor: &str, span: &str) -> Site {
    let start_byte = source.find(anchor).unwrap() + anchor.find(span).unwrap();
    site_at(file, source, start_byte, span.len())
}

fn site_at(file: &str, source: &str, start_byte: usize, len: usize) -> Site {
    Site {
        file: file.into(),
        start_byte,
        end_byte: start_byte + len,
        line: source[..start_byte].bytes().filter(|&b| b == b'\n').count() + 1,
    }
}

pub(super) fn app_id(file: &str, source: &str, binding: &str) -> RouterId {
    let anchor = format!("{binding} = FastAPI(");
    RouterId {
        file: file.into(),
        binding: binding.into(),
        construction_byte: source.find(&anchor).unwrap() + binding.len() + " = ".len(),
        invocations: vec![],
    }
}

pub(super) fn receiver(identity: &RouterId) -> Receiver {
    Receiver::Router {
        identity: identity.clone(),
        proof: None,
    }
}

pub(super) fn row<'a>(table: &'a RouteTable, literal: &str) -> &'a Route {
    let rows: Vec<_> = table
        .routes()
        .iter()
        .filter(|row| {
            row.framework == Framework::FastApi
                && row
                    .declaration
                    .as_ref()
                    .and_then(|d| d.path.literal.as_deref())
                    == Some(literal)
        })
        .collect();
    let [row] = rows.as_slice() else {
        panic!("expected one FastAPI source row for {literal:?}: {rows:?}");
    };
    row
}

pub(super) fn full(root: &RouterId, value: &str) -> Value {
    let mut path = suffix(value);
    path["root"] = json!(root);
    path["status"] = json!("full");
    path.as_object_mut().unwrap().remove("reason");
    path
}

pub(super) fn suffix(value: &str) -> Value {
    json!({
        "root": null, "status": "suffix", "value": value, "reason": "no_known_mount",
        "path_tokens": null, "normalized": null, "host_kind": "unconstrained", "hosts": [],
        "method_guard": {"known": ["GET"]}, "binding_blocked": "any",
        "version": null, "shadowed": null
    })
}

pub(super) fn row_result(row: &Route) -> Value {
    let wire = serde_json::to_value(row).unwrap();
    assert!(
        wire.get("superseded_keys").is_none() && wire.get("conflicts").is_none(),
        "{wire}"
    );
    assert!(
        wire.as_object()
            .unwrap()
            .keys()
            .all(|key| !key.starts_with("incomplete")),
        "{wire}"
    );
    json!([wire.get("candidate"), wire.get("reason"), wire["paths"]])
}

pub(super) fn incomplete(table: &RouteTable) -> Option<Value> {
    serde_json::to_value(table.summary())
        .unwrap()
        .get(INCOMPLETE)
        .cloned()
}

pub(super) fn record(root: &RouterId, site: Site, cause: &str) -> Value {
    json!({"root": root, "site": site, "cause": cause})
}

pub(super) fn mount_at<'a>(table: &'a RouteTable, site: &Site) -> &'a Mount {
    table
        .mounts()
        .iter()
        .find(|m| &m.site == site)
        .unwrap_or_else(|| panic!("missing mount at {site:?}: {:?}", table.mounts()))
}

#[derive(Clone, Copy)]
enum Constructor {
    App,
    Router,
}

impl Constructor {
    fn source(self, prelude: &str, args: &str) -> String {
        let allocations = match self {
            Self::App => format!("app = FastAPI({args})\nr = APIRouter(prefix='/child')\n"),
            Self::Router => format!("app = FastAPI()\nr = APIRouter({args})\n"),
        };
        format!("{IMPORTS}{prelude}{allocations}@r.get('/x')\ndef x(): pass\n{INCLUDE}\n")
    }
}

fn mount_case(label: &str, sources: &[(&str, &str)]) -> (RouteTable, RouterId) {
    let (file, source) = sources[0];
    let table = query(sources, None).unwrap();
    let root = app_id(file, source, "app");
    let child = router_id(sources, (file, "r", ("APIRouter(", 0)));
    let mount = mount_at(&table, &site(file, source, INCLUDE, INCLUDE));
    assert_eq!(mount.parent, receiver(&root), "{label}: parent");
    assert_eq!(mount.child.receiver, receiver(&child), "{label}: child");
    assert_eq!(
        mount.prefix,
        MountPrefix::Literal {
            value: "/api".into()
        },
        "{label}"
    );
    assert_eq!(row(&table, "/x").receiver, receiver(&child), "{label}");
    (table, root)
}

fn admitted(
    label: &str,
    sources: &[(&str, &str)],
    suffix_path: &str,
) -> (RouteTable, RouterId, Value, Value) {
    let (table, root) = mount_case(label, sources);
    let actual = row_result(row(&table, "/x"));
    let expected = json!([
        null,
        null,
        [
            full(&root, &format!("/api{suffix_path}")),
            suffix(suffix_path)
        ]
    ]);
    (table, root, actual, expected)
}

fn admitted_keywords(constructor: Constructor, prelude: &str, cases: &[(&str, &str)]) {
    let mut differences = Vec::new();
    for &(args, suffix_path) in cases {
        let source = constructor.source(prelude, args);
        let (table, _, actual, expected) = admitted(args, &[("app.py", &source)], suffix_path);
        if actual != expected
            || incomplete(&table).is_some()
            || !table.summary().diagnostics.is_empty()
        {
            differences.push(format!("{args}: expected installed full path and no incomplete record: {expected}; got {actual}; summary={:?}", table.summary()));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn app_metadata_call_free_values_release_the_copy() {
    admitted_keywords(Constructor::App,
        "TITLE = 'Service'\nVERSION = '1.0'\nCONFIG = {'description': 'API'}\nFLAG = True\ndef handler(request, exc): pass\nclass Settings:\n    handlers = {404: handler}\n",
        &[
            ("title=(TITLE)", "/child/x"),
            ("version=f'{VERSION}'", "/child/x"),
            ("description=CONFIG['description']", "/child/x"),
            ("openapi_tags=[{'name': 'items'}]", "/child/x"),
            ("swagger_ui_parameters={'deepLinking': FLAG}", "/child/x"),
            ("include_in_schema=True if FLAG else False", "/child/x"),
            ("exception_handlers={404: handler}", "/child/x"),
            ("exception_handlers=Settings.handlers", "/child/x"),
        ]);
}

#[test]
fn documentation_urls_check_every_enabled_conditional_arm() {
    admitted_keywords(
        Constructor::App,
        "FLAG = True\n",
        &[
            (
                "openapi_url='/schema/{rev:int}' if FLAG else None",
                "/child/x",
            ),
            ("docs_url='/documentation' if FLAG else '/help'", "/child/x"),
            ("redoc_url=None if FLAG else '/reference'", "/child/x"),
            (
                "swagger_ui_oauth2_redirect_url='' if FLAG else '/oauth'",
                "/child/x",
            ),
        ],
    );
}

#[test]
// CONTROL: the legacy-admitted literal, mapping and native dependency options still copy.
fn control_literal_docs_responses_and_router_options() {
    admitted_keywords(Constructor::App, "", &[
        ("docs_url='/docs', openapi_url='/schema', redoc_url='/redoc', swagger_ui_oauth2_redirect_url='/oauth'", "/child/x"),
        ("docs_url=None, redoc_url=''", "/child/x"),
        ("openapi_url='', docs_url='not-enabled'", "/child/x"),
        ("responses={404: {'description': 'missing'}}", "/child/x"),
        ("title='Service', version='1.0', include_in_schema=False", "/child/x"),
    ]);
    admitted_keywords(
        Constructor::Router,
        "from fastapi import Depends\ndef f(): pass\n",
        &[
            ("prefix='/nested'", "/nested/x"),
            ("tags=['items']", "/x"),
            ("dependencies=[Depends(f)]", "/x"),
            ("include_in_schema=False", "/x"),
            ("responses={404: {'description': 'missing'}}", "/x"),
        ],
    );
}

#[test]
fn router_metadata_accepts_call_free_conditional() {
    admitted_keywords(
        Constructor::Router,
        "FLAG = True\n",
        &[("include_in_schema=True if FLAG else False", "/x")],
    );
}

#[test]
fn certified_and_uncertified_router_lifespans_both_install_the_child() {
    let mut differences = Vec::new();
    for (value, certified) in [("life", true), ("unproved", false)] {
        let args = format!("prefix='/child', lifespan={value}");
        let source = Constructor::Router.source("async def life(_):\n    yield\n", &args);
        let (table, root, actual, expected) = admitted(&args, &[("app.py", &source)], "/child/x");
        let expected_incomplete = (!certified).then(|| {
            json!([record(
                &root,
                site("app.py", &source, &args, value),
                "uncertified_lifespan"
            )])
        });
        let got = incomplete(&table);
        if actual != expected
            || got != expected_incomplete
            || !table.summary().diagnostics.is_empty()
        {
            differences.push(format!("{args}: expected installed full path {expected} and incomplete records {expected_incomplete:?}; got {actual} and {got:?}; diagnostics={:?}", table.summary().diagnostics));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

fn refused_keywords(constructor: Constructor, prelude: &str, cases: &[&str]) {
    let mut differences = Vec::new();
    for args in cases {
        let source = constructor.source(prelude, args);
        let table = query(&[("app.py", &source)], None).unwrap();
        let include = site("app.py", &source, INCLUDE, INCLUDE);
        let mount = mount_at(&table, &include);
        let child = router_id(&[("app.py", &source)], ("app.py", "r", ("APIRouter(", 0)));
        let row = row(&table, "/x");
        let actual = (
            mount.parent.clone(),
            mount.child.receiver.clone(),
            row.receiver.clone(),
            row_result(row),
            &table.summary().diagnostics,
        );
        let bad_child = matches!(constructor, Constructor::Router);
        let expected_diagnostic = Diagnostic {
            site: include,
            reason: if bad_child && args.starts_with("prefix=") {
                Reason::VariablePrefix
            } else {
                Reason::UnsupportedRegistration
            },
        };
        let row_expected = if bad_child {
            json!([true, "unsupported_registration", []])
        } else {
            json!([null, null, [suffix("/child/x")]])
        };
        if actual.0 != receiver(&app_id("app.py", &source, "app"))
            || actual.1 != receiver(&child)
            || actual.2 != receiver(&child)
            || actual.3 != row_expected
            || !actual.4.contains(&expected_diagnostic)
            || incomplete(&table).is_some()
        {
            differences.push(format!(
                "{args}: expected {expected_diagnostic:?} and {row_expected}; got {actual:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
// CONTROL: these values still refuse the constructor, so the include has no copy.
fn control_call_bearing_and_invalid_constructor_options_refuse() {
    let prelude = "from fastapi import Depends\ndef f(): pass\nFLAG = True\nPREFIX = '/x'\nkw = {}\nargs = ()\n";
    refused_keywords(
        Constructor::App,
        prelude,
        &[
            "title=f()",
            "version=f()",
            "description=f'{f()}'",
            "openapi_tags=[{'name': f()}]",
            "swagger_ui_parameters={'deepLinking': f()}",
            "include_in_schema=f()",
            "exception_handlers={404: f()}",
            "responses={404: {'description': f()}}",
            "docs_url=f()",
            "openapi_url=f()",
            "redoc_url=f()",
            "swagger_ui_oauth2_redirect_url=f()",
            "unknown=True",
            "title='A', title='B'",
            "**kw",
            "*args",
            "docs_url='docs'",
            "docs_url='/docs' if FLAG else 'docs'",
            "redoc_url='/ref' if FLAG else PREFIX",
            "title=''",
            "version=''",
            "responses={404: 'missing'}",
            "responses={404: {}, 404: {}}",
            "generate_unique_id_function=f",
        ],
    );
    refused_keywords(
        Constructor::Router,
        prelude,
        &[
            "prefix=f()",
            "tags=[f()]",
            "dependencies=[Depends(f())]",
            "include_in_schema=f()",
            "responses={404: {'description': f()}}",
            "responses={404: 'missing'}",
            "prefix=PREFIX",
            "generate_unique_id_function=f",
            "title='wrong constructor'",
        ],
    );
}

#[test]
fn evaluation_of_disabled_docs_arguments_still_checks_for_calls() {
    refused_keywords(
        Constructor::App,
        "def f(): pass\n",
        &[
            "openapi_url=None, docs_url=f()",
            "docs_url='', swagger_ui_oauth2_redirect_url=f()",
        ],
    );
}

fn lifespan_case(
    prelude: &str,
    value: &str,
    other_files: &[(&str, &str)],
    certified: bool,
) -> Option<String> {
    const KEYWORD: &str = "lifespan=";
    let args = format!("{KEYWORD}{value}");
    let source = Constructor::App.source(prelude, &args);
    let mut sources = vec![("app.py", source.as_str())];
    sources.extend_from_slice(other_files);
    let (table, root, actual, expected) = admitted(&args, &sources, "/child/x");
    let want = (!certified).then(|| {
        let start = source.find(&args).unwrap() + KEYWORD.len();
        json!([record(
            &root,
            site_at("app.py", &source, start, value.len()),
            "uncertified_lifespan",
        )])
    });
    let got = incomplete(&table);
    (actual != expected || got != want || !table.summary().diagnostics.is_empty()).then(|| {
        format!("{prelude}{args}: expected installed full path {expected} and incomplete records {want:?}; got {actual} and {got:?}; diagnostics={:?}", table.summary().diagnostics)
    })
}

fn local_lifespans(cases: &[(&str, bool)]) {
    let differences: Vec<_> = cases
        .iter()
        .filter_map(|&(body, certified)| {
            lifespan_case(&format!("def life(_):\n{body}\n"), "life", &[], certified)
        })
        .collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn lifespan_requires_one_reaching_repository_definition() {
    let differences: Vec<_> = [
        ("async def life(app):\n    yield\n", "life", &[][..], true),
        ("from hooks import life\n", "life", &[("hooks.py", "def life(app): pass\n")][..], true),
        ("import hooks as h\n", "h.life", &[("hooks.py", "from contextlib import asynccontextmanager as context\n@context\nasync def life(app):\n    yield\n")][..], true),
        ("", "missing", &[][..], false),
        ("def life(app): pass\nlife = replacement\n", "life", &[][..], false),
        ("def make(): pass\n", "make()", &[][..], false),
        ("def wrapper(f): return f\n@wrapper\nasync def life(app):\n    yield\n", "life", &[][..], false),
        ("def life(*, app): pass\n", "life", &[][..], false),
    ].into_iter().filter_map(|(prelude, value, files, certified)| lifespan_case(prelude, value, files, certified)).collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn lifespan_formal_uses_are_lexically_bound_and_state_only() {
    local_lifespans(&[
        ("    pass", true),
        ("    value = _.state.item", true),
        ("    _.state.item = 1", true),
        ("    observe(_.state.item)", true),
        ("    values = [observe(_) for _ in ()]", true),
        ("    observe(_)", false),
        ("    holder.app = _", false),
        ("    return _", false),
        ("    alias = _", false),
        ("    _ = None", false),
        ("    observe(_.routes)", false),
    ]);
}

#[test]
fn lifespan_forbids_route_sites_even_on_another_receiver() {
    local_lifespans(&[
        ("    registry.state.item = 1", true),
        ("    @registry.get('/hook')\n    def hook(): pass", false),
        ("    registry.add_api_route('/hook', endpoint)", false),
        ("    registry.include_router(child)", false),
        ("    registry.mount('/sub', child)", false),
        ("    observe(registry.routes)", false),
        ("    registry.router.routes.append(item)", false),
    ]);
}

#[test]
fn unproved_empty_router_lifespan_marks_both_destinations_once() {
    let source = format!(
        "{IMPORTS}app = FastAPI()\nother = FastAPI()\nr = APIRouter(lifespan=missing)\n\
         app.include_router(r)\napp.include_router(r)\nother.include_router(r)\n"
    );
    let table = query(&[("app.py", &source)], None).unwrap();
    let app = app_id("app.py", &source, "app");
    let other = app_id("app.py", &source, "other");
    let child = router_id(&[("app.py", &source)], ("app.py", "r", ("APIRouter(", 0)));
    assert_eq!(table.routes(), []);
    assert_eq!(
        table
            .mounts()
            .iter()
            .map(|m| (m.parent.clone(), m.child.receiver.clone(), m.prefix.clone()))
            .collect::<Vec<_>>(),
        [(&app, &child), (&app, &child), (&other, &child)].map(|(parent, child)| (
            receiver(parent),
            receiver(child),
            MountPrefix::Absent
        ))
    );
    let lifespan = site("app.py", &source, "lifespan=missing", "missing");
    assert_eq!(
        incomplete(&table),
        Some(json!([
            record(&app, lifespan.clone(), "uncertified_lifespan"),
            record(&other, lifespan, "uncertified_lifespan"),
        ])),
        "missing sorted, deduplicated incomplete records for zero-slot destinations"
    );
    assert_eq!(table.summary().diagnostics, []);
}

#[test]
fn known_limit_lifespan_does_not_enter_a_helper_that_changes_the_global_app() {
    // Out of contract: the helper mutates the live route list when lifespan runs.
    // The certificate reads only life, where unused is never referenced.
    let difference = lifespan_case(
        "def clear_routes():\n    app.router.routes.clear()\nasync def life(unused):\n    clear_routes()\n    yield\n",
        "life", &[], true,
    );
    assert_eq!(difference, None, "{}", difference.as_deref().unwrap_or(""));
}
