//! The seven FastAPI matrix fixtures, admitted privately for their registration facts only.
//! Historical exposure, mount, operation and dispatch assertions stay deferred.
use super::*;
use std::collections::BTreeSet;

const FA01: &str = include_str!("../../../../../tests/routes_matrix/fa01/app.py");
const FA04: &str = include_str!("../../../../../tests/routes_matrix/fa04/app.py");
const FA05: &str = include_str!("../../../../../tests/routes_matrix/fa05/app.py");
const FA06: &str = include_str!("../../../../../tests/routes_matrix/fa06/app.py");
const ES2_10: &str = include_str!("../../../../../tests/routes_matrix/es2-10/app.py");
const ES2_11: &str = include_str!("../../../../../tests/routes_matrix/es2-11/app.py");
const ES3_10: &str = include_str!("../../../../../tests/routes_matrix/es3-10/app.py");

const APP: &str = "FastAPI(docs_url";

fn fa01() -> Vec<Exp> {
    vec![exp("app.py")
        .site("@app.get(\"/items/{id}\")")
        .family("verb")
        .recv("app.py", "app", APP)
        .path("\"/items/{id}\"", "/items/{id}")
        .m(&["GET"])
        .cb("app.py", "item", "@app.get(", "item")]
}

fn fa04() -> Vec<Exp> {
    vec![exp("app.py")
        .site("@app.api_route(\"/items\", methods=[\"GET\", \"POST\"])")
        .family("api_route")
        .recv("app.py", "app", APP)
        .path("\"/items\"", "/items")
        .mw(&["GET", "POST"], "[\"GET\", \"POST\"]")
        .cb("app.py", "items", "@app.api_route(", "items")]
}

fn fa05() -> Vec<Exp> {
    vec![exp("app.py")
        .site("app.add_api_route(\"/x\", update_item, methods=[\"PUT\"])")
        .family("add_api_route")
        .recv("app.py", "app", APP)
        .path("\"/x\"", "/x")
        .mw(&["PUT"], "[\"PUT\"]")
        .cb("app.py", "update_item", "def update_item", "update_item")]
}

fn fa06() -> Vec<Exp> {
    vec![exp("app.py")
        .site("@app.websocket(\"/ws\")")
        .family("websocket")
        .ws()
        .recv("app.py", "app", APP)
        .path("\"/ws\"", "/ws")
        .cb("app.py", "updates", "@app.websocket(", "updates")]
}

fn es2_10() -> Vec<Exp> {
    vec![
        exp("app.py")
            .router()
            .site("feed.add_api_route(\"/status\", describe, methods=[\"GET\"])")
            .family("add_api_route")
            .recv("app.py", "feed", "APIRouter(prefix")
            .path("\"/status\"", "/status")
            .mw(&["GET"], "[\"GET\"]")
            .cb("app.py", "describe", "def describe", "describe")
            .pos("feed.add_api_route(", 0),
        exp("app.py")
            .router()
            .site("feed.add_api_websocket_route(path=\"/status\", endpoint=stream)")
            .family("add_api_websocket_route")
            .ws()
            .recv("app.py", "feed", "APIRouter(prefix")
            .path("\"/status\"", "/status")
            .cb("app.py", "stream", "async def stream", "stream")
            .pos("feed.add_api_websocket_route(", 0),
    ]
}

fn es2_11() -> Vec<Exp> {
    vec![exp("app.py")
        .site("@app.api_route(\"/queue\", methods=[\"GET\", EXTRA_METHOD])")
        .family("api_route")
        .recv("app.py", "app", APP)
        .path("\"/queue\"", "/queue")
        .munk("[\"GET\", EXTRA_METHOD]")
        .reason("methods", "non_literal_methods")
        .cb("app.py", "queue", "@app.api_route(", "queue")]
}

fn es3_10() -> Vec<Exp> {
    vec![
        exp("app.py")
            .site("@app.api_route('/reserved', methods=[], operation_id='reserved')")
            .family("api_route")
            .recv("app.py", "app", APP)
            .path("'/reserved'", "/reserved")
            .mw(&[], "[]")
            .cb(
                "app.py",
                "reserved",
                "@app.api_route('/reserved'",
                "reserved",
            ),
        exp("app.py")
            .site("@app.api_route('/ready')")
            .family("api_route")
            .recv("app.py", "app", APP)
            .path("'/ready'", "/ready")
            .default_get()
            .cb("app.py", "ready", "@app.api_route('/ready'", "ready"),
    ]
}

fn row(label: &str, source: &str, want: Vec<Exp>, counts: (usize, usize, usize)) {
    let sources = [("app.py", source)];
    let got = run(&sources);
    assert_counts(label, &got, counts);
    check(label, &sources, &got, &want);
}

#[test]
fn fa01_verb() {
    row("fa01", FA01, fa01(), (1, 1, 1));
}

#[test]
fn fa04_api_route() {
    row("fa04", FA04, fa04(), (1, 1, 1));
}

#[test]
fn fa05_add_api_route() {
    row("fa05", FA05, fa05(), (1, 1, 1));
}

#[test]
fn fa06_websocket() {
    row("fa06", FA06, fa06(), (1, 1, 1));
}

#[test]
fn es2_10_protocols() {
    // The include at line 15 is deferred: two registration facts, no include fact.
    row("es2-10", ES2_10, es2_10(), (2, 2, 2));
}

#[test]
fn es2_11_unknown_methods() {
    row("es2-11", ES2_11, es2_11(), (1, 1, 1));
}

#[test]
fn es3_10_empty_and_default() {
    // CP1 facts only: the known-empty declaration and the null-plus-GET default. The
    // amendment's later all-method dispatch prediction is not a CP1 fact.
    row("es3-10", ES3_10, es3_10(), (2, 2, 2));
}

#[test]
fn matrix_totals_and_method_classes() {
    let fixtures = [
        ("fa01", FA01),
        ("fa04", FA04),
        ("fa05", FA05),
        ("fa06", FA06),
        ("es2-10", ES2_10),
        ("es2-11", ES2_11),
        ("es3-10", ES3_10),
    ];
    let (mut total, mut classes) = ((0, 0, 0), [0usize; 5]);
    let mut allocations = BTreeSet::new();
    for (id, source) in fixtures {
        let got = run(&[("app.py", source)]);
        let c = counts(&got);
        total = (total.0 + c.0, total.1 + c.1, total.2 + c.2);
        for fact in &got.facts {
            allocations.insert((id, fact.receiver.clone()));
            match (&fact.methods, &fact.default_methods, fact.protocol) {
                (_, _, Protocol::Websocket) => classes[4] += 1,
                (Some(MethodSet::Known { known }), _, _) if known.is_empty() => classes[2] += 1,
                (Some(MethodSet::Known { .. }), _, _) => classes[0] += 1,
                (Some(MethodSet::Unknown { .. }), _, _) => classes[3] += 1,
                (None, Some(_), _) => classes[1] += 1,
                _ => {}
            }
        }
    }
    assert_eq!(total, (9, 9, 9), "matrix sums");
    assert_eq!(allocations.len(), 7, "distinct allocations across fixtures");
    // explicit / default / empty / unknown / websocket
    assert_eq!(classes, [4, 1, 1, 1, 2], "method classes");
}
