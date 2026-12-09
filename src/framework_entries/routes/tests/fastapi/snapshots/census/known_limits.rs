//! Known limits of the staged replay, one regression per row of #1056 (L17/L18, L24-L30, L25
//! correction and L31 comments). Each is GREEN on the base: it pins today's outcome so a later
//! change to it is seen. Contract C1 describes an application whose module bodies run to
//! completion at import, so these rows (a failing copy, an empty `methods` set without an id
//! generator, a non-callable dependency, a malformed `responses`, a path or prefix without its
//! leading slash) are not modelled as native failures: no partial-copy or rejection semantics
//! exist and no install tail is withheld for them. Zero census incidence (3c-lite plan, R3).
use super::*;

const HD: &str = "from fastapi import APIRouter, Depends, FastAPI\n\
                  app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n";
const SIBLING: &str = "sib = APIRouter()\n@sib.get(\"/s\")\ndef s(): pass\n";
const CHILD: &str = "child = APIRouter()\n@child.get(\"/ok\")\ndef a(): pass\n\
                     @child.get(\"/{id}\")\ndef b(): pass\n";

fn mount_of<'a>(snap: &'a Snapshots, source: &str, include: &str) -> &'a Mount {
    let site = site_of(&[("app.py", source)], "app.py", (include, 0));
    let found: Vec<_> = snap.mounts.iter().filter(|m| m.site == site).collect();
    assert_eq!(found.len(), 1, "one mount record at {include:?}");
    found[0]
}

fn snap(source: &str, limit: usize) -> Snapshots {
    collect_snapshots_limited(&parsed(&[("app.py", source)]), limit)
}

fn named(source: &str, binding: &str, ctor: &str, nth: usize) -> RouterId {
    owner(&[("app.py", source)], "app.py", binding, ctor, nth)
}

fn app(source: &str) -> RouterId {
    named(source, "app", APP_CTOR, 0)
}

fn sib(source: &str) -> RouterId {
    let before = source[..source.find("sib = APIRouter()").unwrap()]
        .matches("APIRouter()")
        .count();
    named(source, "sib", "APIRouter()", before)
}

/// The stop reasons of one owner, in order.
fn stops_of(snap: &Snapshots, owner: &RouterId) -> Vec<(usize, String)> {
    snap.stops
        .iter()
        .filter(|stop| &stop.owner == owner)
        .map(|stop| (stop.index, stop.reason.clone()))
        .collect()
}

fn unsupported(index: usize) -> Vec<(usize, String)> {
    vec![(index, "unsupported_registration".into())]
}

#[test]
fn known_limit_l17_second_copy_failure() {
    // #1056 L17: the second child slot `/{id}` composes into a duplicate parameter, so the whole
    // include is refused. Zero copies, the parent stops at the include, no proved rejection.
    let include = "app.include_router(child, prefix=\"/{id}\")";
    let source = format!("{HD}{CHILD}{include}\n");
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(snap.copies().len(), 0, "zero copies at any level");
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    let sources = [("app.py", source.as_str())];
    assert_eq!(
        snap.stops[0].site,
        site_of(&sources, "app.py", (include, 0)),
        "the stop is at the include"
    );
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l24_failed_copy_leaves_later_router() {
    // #1056 L24: after the same failed copy, a registration on a different router is replayed
    // as if the application had not failed: the sibling slots survive.
    let source = format!(
        "{HD}{CHILD}app.include_router(child, prefix=\"/{{id}}\")\n{SIBLING}\
         @sib.get(\"/t\")\ndef t(): pass\n"
    );
    let snap = snap(&source, usize::MAX);
    assert_eq!(snap.copies().len(), 0, "the failed copy pushes nothing");
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert_eq!(paths(&snap, &sib(&source)), strs(&["/s", "/t"]));
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l25_empty_methods_stops_one_receiver() {
    // #1056 L25 (corrected): `methods=[]` without an operation id derives nothing under the
    // default id generator. One reason and one receiver stop, no rejection, a sibling continues.
    let source = format!("{HD}def h(): pass\napp.add_api_route(\"/x\", h, methods=[])\n{SIBLING}");
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert_eq!(
        paths(&snap, &sib(&source)),
        strs(&["/s"]),
        "sibling continues"
    );
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l26_noncallable_dependency_is_admitted() {
    // #1056 L26: `Depends(1)` binds the native signature and its argument is inert, so the slot
    // is admitted although native FastAPI would fail at the first request.
    let source = format!("{HD}@app.get(\"/x\", dependencies=[Depends(1)])\ndef h(): pass\n");
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), strs(&["/x"]));
    assert!(snap.stops.is_empty(), "no stop: {:?}", snap.stops);
    assert!(snap.rejections.is_empty());
}

#[test]
fn known_limit_l27_nondict_response_stops_one_receiver() {
    // #1056 L27: a `responses` entry that is not a dict stops the registering receiver only.
    let source = format!("{HD}@app.get(\"/x\", responses={{200: 5}})\ndef h(): pass\n{SIBLING}");
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert_eq!(
        paths(&snap, &sib(&source)),
        strs(&["/s"]),
        "sibling continues"
    );
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l31_named_escape_prefix_misses_cutoff() {
    // #1056 L31: a `\N{..}` escape in a constructor prefix is not decoded, so the prefix is
    // unproved (`variable_prefix` on the mount) and the router stops. It is not a native
    // rejection. Since the #1061 review fold, a position after a refused include into the same
    // parent is withheld (the parent stops), so the later sibling include gives no slot either.
    let source = format!(
        "{HD}bad = APIRouter(prefix=\"\\N{{LATIN SMALL LETTER A}}\")\n@bad.get(\"/x\")\ndef h(): pass\n\
         {SIBLING}app.include_router(bad)\napp.include_router(sib)\n"
    );
    let snap = snap(&source, usize::MAX);
    let bad = named(&source, "bad", "APIRouter(prefix", 0);
    assert_eq!(paths(&snap, &bad), Vec::<String>::new());
    assert_eq!(stops_of(&snap, &bad), unsupported(0));
    assert_eq!(
        paths(&snap, &app(&source)),
        Vec::<String>::new(),
        "later slot withheld after the refused include"
    );
    let mount = mount_of(&snap, &source, "app.include_router(bad)");
    assert_eq!(mount.reasons, [("prefix", "variable_prefix".to_owned())]);
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l2_websocket_methods_stops_one_receiver() {
    // #1056 L2: `methods=` on a WebSocket registration stops the receiver, not the module.
    let source =
        format!("{HD}@app.websocket(\"/ws\", methods=[\"GET\"])\ndef h(): pass\n{SIBLING}");
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert_eq!(
        paths(&snap, &sib(&source)),
        strs(&["/s"]),
        "sibling continues"
    );
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l6_opaque_append_hides_empty_path_preflight() {
    // #1056 L6: the child stores a `""` slot and the include has an empty prefix. Without an
    // opaque `.routes.append(...)` that is a proved native rejection (the control). With one
    // before the include the mount is refused (`setup_order_unproven`) and no preflight
    // rejection is recorded.
    let hidden = format!(
        "{HD}child = APIRouter()\n@child.get(\"\")\ndef a(): pass\n\
         child.routes.append(object())\napp.include_router(child)\n{SIBLING}"
    );
    let snap_hidden = snap(&hidden, usize::MAX);
    let mount = mount_of(&snap_hidden, &hidden, "app.include_router(child)");
    assert_eq!(
        mount.reasons,
        [("setup", "setup_order_unproven".to_owned())]
    );
    assert!(
        snap_hidden.rejections.is_empty(),
        "{:?}",
        snap_hidden.rejections
    );
    assert_eq!(snap_hidden.copies().len(), 0);
    assert_eq!(paths(&snap_hidden, &sib(&hidden)), strs(&["/s"]));

    let plain = format!(
        "{HD}child = APIRouter()\n@child.get(\"\")\ndef a(): pass\napp.include_router(child)\n{SIBLING}"
    );
    let snap_plain = snap(&plain, usize::MAX);
    assert_eq!(
        snap_plain.rejections.len(),
        1,
        "control: the preflight rejects"
    );
}

#[test]
fn known_limit_l7_slashless_child_refuses_include() {
    // #1056 L7: a child slot `bad` through an empty-prefix include composes to a path without
    // its leading slash. The include is refused, the parent stops, no rooted copy, no rejection.
    let include = "app.include_router(child)";
    let source = format!(
        "{HD}child = APIRouter()\n@child.get(\"bad\")\ndef a(): pass\n{include}\n{SIBLING}"
    );
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(snap.copies().len(), 0);
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert!(
        snap.rejections.is_empty(),
        "no rejection: {:?}",
        snap.rejections
    );
}

#[test]
fn known_limit_l18_slashless_first_drops_later_valid_copy() {
    // #1056 L18: `bare` before `/ok` through an empty-prefix include: validation fails at the
    // first slot, so neither copy appears.
    let source = format!(
        "{HD}child = APIRouter()\n@child.get(\"bare\")\ndef a(): pass\n\
         @child.get(\"/ok\")\ndef b(): pass\napp.include_router(child)\n{SIBLING}"
    );
    let snap = snap(&source, usize::MAX);
    assert_eq!(paths(&snap, &app(&source)), Vec::<String>::new());
    assert_eq!(snap.copies().len(), 0, "neither copy appears");
    assert_eq!(stops_of(&snap, &app(&source)), unsupported(0));
    assert!(snap.rejections.is_empty());
}

#[test]
fn known_limit_l28_slashless_copy_budget_order() {
    // #1056 L28: child `/ok` then `bare`, an empty-prefix include into the app, then the same
    // child under `/v` into the app and into a second parent.
    let source = format!(
        "{HD}child = APIRouter()\n@child.get(\"/ok\")\ndef a(): pass\n\
         @child.get(\"bare\")\ndef b(): pass\nsecond = APIRouter()\n\
         app.include_router(child)\napp.include_router(child, prefix=\"/v\")\n\
         second.include_router(child, prefix=\"/v\")\n"
    );
    let sources = [("app.py", source.as_str())];
    let first = "app.include_router(child)";
    let second = named(&source, "second", "APIRouter()", 1);

    // A budget that fits both slots validates `bare` and refuses the first mount whole: the
    // first refusal is the slashless path, the same parent stops, and the refused mount spent
    // no copy allowance (the second parent still copies both slots).
    let snap2 = snap(&source, 2);
    assert_eq!(paths(&snap2, &app(&source)), Vec::<String>::new());
    assert_eq!(stops_of(&snap2, &app(&source)), unsupported(0));
    assert_eq!(snap2.stops[0].site, site_of(&sources, "app.py", (first, 0)));
    assert_eq!(paths(&snap2, &second), strs(&["/v/ok", "/vbare"]));
    let later = mount_of(&snap2, &source, "app.include_router(child, prefix=\"/v\")");
    assert_eq!(
        later.reasons,
        [("setup", "setup_order_unproven".to_owned())]
    );
    assert!(snap2.rejections.is_empty());

    // A budget of one copy breaks before `bare` is validated: `/ok` is copied and the parent
    // stops with the budget reason, not the slashless one (the copy-budget order).
    let snap1 = snap(&source, 1);
    assert_eq!(paths(&snap1, &app(&source)), strs(&["/ok"]));
    assert_eq!(
        stops_of(&snap1, &app(&source)),
        vec![(1, "expansion_truncated".to_owned())]
    );
    assert!(snap1.rejections.is_empty());
}
