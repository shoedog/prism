//! Test-only canonical dump of source facts. There is no product serializer, CLI or stderr hook.
use super::snapshots::{collect_snapshots, Mount, Prefix, Rejection, Slot, Snapshots, Stop};
use super::*;
use serde_json::{json, Value};

fn cb_value(callback: &Option<Cb>) -> Value {
    match callback {
        None => Value::Null,
        Some(Cb::Resolved {
            file,
            name,
            start_line,
            start_byte,
        }) => {
            json!({"status":"resolved","file":file,"name":name,"start_line":start_line,"start_byte":start_byte})
        }
        Some(Cb::Unresolved) => json!({"status":"unresolved"}),
    }
}

fn receiver_value(fact: &FastApiFact) -> Value {
    match &fact.receiver {
        Some(identity) => {
            let mut value = serde_json::to_value(identity).unwrap();
            value["status"] = json!("router");
            value
        }
        None => json!({
            "status": "unproven",
            "attributed": fact.attributed,
            "reason": fact.reasons.iter().find(|(field, _)| *field == "receiver").map(|(_, r)| r),
        }),
    }
}

/// Canonical compact JSONL, final LF, one object per fact then per refusal. Top-level keys are
/// in the order below; nested objects use serde_json's sorted key order; nulls are explicit.
pub(super) fn dump(facts: &[FastApiFact], refusals: &[Refusal]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut facts: Vec<&FastApiFact> = facts.iter().collect();
    facts.sort_by(|a, b| a.position.cmp(&b.position));
    for fact in facts {
        let mut reasons: Vec<_> = fact
            .reasons
            .iter()
            .map(|(field, reason)| json!({"field": field, "reason": reason}))
            .collect();
        reasons.sort_by_key(|value| value.to_string());
        let fields: [(&str, Value); 14] = [
            ("site", serde_json::to_value(&fact.site).unwrap()),
            (
                "position",
                json!([fact.position.0, fact.position.1, fact.position.2]),
            ),
            ("receiver", receiver_value(fact)),
            ("receiver_kind", json!(fact.receiver_kind)),
            ("family", json!(fact.family)),
            ("protocol", serde_json::to_value(fact.protocol).unwrap()),
            ("path", serde_json::to_value(&fact.path).unwrap()),
            ("methods", serde_json::to_value(&fact.methods).unwrap()),
            ("methods_text", json!(fact.methods_text)),
            (
                "default_methods",
                serde_json::to_value(&fact.default_methods).unwrap(),
            ),
            ("callback", cb_value(&fact.callback)),
            ("callback_text", json!(fact.callback_text)),
            ("setup_guard", json!(fact.setup_guard)),
            ("reasons", Value::Array(reasons)),
        ];
        let body: Vec<String> = fields
            .iter()
            .map(|(key, value)| match (*key, &fact.site) {
                // `site` keys are in source order; every other nested object is key-sorted.
                ("site", site) => format!(
                    "\"site\":{{\"file\":{},\"start_byte\":{},\"end_byte\":{},\"line\":{}}}",
                    json!(site.file),
                    site.start_byte,
                    site.end_byte,
                    site.line
                ),
                _ => format!("\"{key}\":{value}"),
            })
            .collect();
        out.extend(format!("{{{}}}\n", body.join(",")).bytes());
    }
    let mut refusals = refusals.to_vec();
    refusals.sort();
    for refusal in refusals {
        out.extend(
            format!(
                "{{\"kind\":{},\"file\":{},\"start_byte\":{},\"end_byte\":{},\"reason\":{}}}\n",
                json!(refusal.kind),
                json!(refusal.file),
                refusal.start_byte,
                refusal.end_byte,
                json!(refusal.reason)
            )
            .bytes(),
        );
    }
    out
}

/// Fresh index per call, inputs inserted in the given order.
fn regenerate(sources: &[(&str, &str)], reversed: bool) -> Vec<u8> {
    let mut ordered = sources.to_vec();
    if reversed {
        ordered.reverse();
    }
    let got = collect(&parsed(&ordered));
    dump(&got.facts, &got.refusals)
}

fn at(source: &str, text: &str) -> usize {
    source.find(text).unwrap()
}

#[test]
fn wrapper_stack_dump_is_exact_and_order_independent() {
    let source = format!("{A}@app.get('/a')\n@wrap\n@app.post('/b')\n{H}");
    let files = [("app.py", source.as_str())];
    let statement = at(&source, "@app.get('/a')");
    let ctor = at(&source, "App()");
    let line_get = source[..statement].matches('\n').count() + 1;
    let post = at(&source, "@app.post('/b')");
    let receiver = format!(
        "{{\"binding\":\"app\",\"construction_byte\":{ctor},\"file\":\"app.py\",\"invocations\":[],\"status\":\"router\"}}"
    );
    let get_site = format!(
        "{{\"file\":\"app.py\",\"start_byte\":{statement},\"end_byte\":{},\"line\":{line_get}}}",
        statement + "@app.get('/a')".len()
    );
    let post_site = format!(
        "{{\"file\":\"app.py\",\"start_byte\":{post},\"end_byte\":{},\"line\":{}}}",
        post + "@app.post('/b')".len(),
        line_get + 2
    );
    let def = at(&source, "def h()");
    let post_line = |site: &str,
                     ordinal: usize,
                     verb: &str,
                     path: &str,
                     callback: &str,
                     text: &str,
                     reasons: &str| {
        format!(
            "{{\"site\":{site},\"position\":[\"app.py\",{statement},{ordinal}],\"receiver\":{receiver},\"receiver_kind\":\"FastApiApp\",\"family\":\"verb\",\"protocol\":\"http\",\"path\":{{\"literal\":\"{path}\",\"raw\":\"'{path}'\"}},\"methods\":{{\"known\":[\"{verb}\"]}},\"methods_text\":null,\"default_methods\":null,\"callback\":{callback},\"callback_text\":\"{text}\",\"setup_guard\":null,\"reasons\":{reasons}}}\n"
        )
    };
    let _ = def;
    let resolved = format!(
        "{{\"file\":\"app.py\",\"name\":\"h\",\"start_byte\":{statement},\"start_line\":{line_get},\"status\":\"resolved\"}}"
    );
    let golden = format!(
        "{}{}",
        post_line(&post_site, 0, "POST", "/b", &resolved, "h", "[]"),
        post_line(
            &get_site,
            2,
            "GET",
            "/a",
            "{\"status\":\"unresolved\"}",
            "h",
            "[{\"field\":\"callback\",\"reason\":\"inner_decorator\"}]"
        )
        .replace(
            "\"path\":{\"literal\":\"/a\"",
            "\"path\":{\"literal\":\"/a\""
        )
    );
    let first = regenerate(&files, false);
    assert_eq!(
        String::from_utf8(first.clone()).unwrap(),
        golden,
        "golden bytes"
    );
    assert_eq!(first, regenerate(&files, true), "reversed insertion order");
    assert_eq!(first, regenerate(&files, false), "fresh index, second run");
    assert_eq!(*first.last().unwrap(), b'\n');
}

#[test]
fn imported_receiver_dump_is_exact_and_order_independent() {
    let app = "from owner import router as r\n@r.get('/i')\ndef h(): pass\n";
    let files = [("owner.py", OWNER), ("app.py", app)];
    let ctor = at(OWNER, "R()");
    let site = at(app, "@r.get('/i')");
    let golden = format!(
        "{{\"site\":{{\"file\":\"app.py\",\"start_byte\":{site},\"end_byte\":{},\"line\":2}},\"position\":[\"app.py\",{site},0],\"receiver\":{{\"binding\":\"router\",\"construction_byte\":{ctor},\"file\":\"owner.py\",\"invocations\":[],\"status\":\"router\"}},\"receiver_kind\":\"ApiRouter\",\"family\":\"verb\",\"protocol\":\"http\",\"path\":{{\"literal\":\"/i\",\"raw\":\"'/i'\"}},\"methods\":{{\"known\":[\"GET\"]}},\"methods_text\":null,\"default_methods\":null,\"callback\":{{\"file\":\"app.py\",\"name\":\"h\",\"start_byte\":{site},\"start_line\":2,\"status\":\"resolved\"}},\"callback_text\":\"h\",\"setup_guard\":null,\"reasons\":[]}}\n",
        site + "@r.get('/i')".len()
    );
    let first = regenerate(&files, false);
    assert_eq!(
        String::from_utf8(first.clone()).unwrap(),
        golden,
        "golden bytes"
    );
    assert_eq!(first, regenerate(&files, true), "reversed insertion order");
    assert_eq!(first, regenerate(&files, false), "fresh index, second run");
}

// ---- snapshot records (checkpoint 2a) -------------------------------------------------------------

fn site_json(site: &Site) -> String {
    format!(
        "{{\"file\":{},\"start_byte\":{},\"end_byte\":{},\"line\":{}}}",
        json!(site.file),
        site.start_byte,
        site.end_byte,
        site.line
    )
}

fn id_json(id: &RouterId, status: bool) -> String {
    let mut value = serde_json::to_value(id).unwrap();
    if status {
        value["status"] = json!("router");
    }
    value.to_string()
}

fn opt_id_json(id: &Option<RouterId>) -> String {
    id.as_ref().map_or("null".into(), |id| id_json(id, true))
}

fn prefix_json(prefix: &Prefix) -> Value {
    match prefix {
        Prefix::Absent => json!({"status": "absent"}),
        Prefix::Literal(value) => json!({"status": "literal", "value": value}),
        Prefix::Unevaluated(text) => json!({"status": "unevaluated", "text": text}),
    }
}

fn mount_line(mount: &Mount) -> String {
    let version = mount.version.as_ref().map_or("null".into(), |v| {
        format!(
            "{{\"allocation\":{},\"complete\":{},\"len\":{},\"stop\":{}}}",
            id_json(&v.allocation, false),
            v.complete,
            v.len,
            json!(v.stop)
        )
    });
    format!(
        "{{\"kind\":\"mount\",\"site\":{},\"position\":{},\"parent\":{},\"child\":{},\"prefix\":{},\"guard\":{},\"version\":{}}}\n",
        site_json(&mount.site),
        json!([mount.position.0, mount.position.1, mount.position.2]),
        opt_id_json(&mount.parent),
        opt_id_json(&mount.child),
        prefix_json(&mount.prefix),
        json!(mount.guard),
        version
    )
}

fn slot_line(slot: &Slot) -> String {
    let via = slot.via.as_ref().map_or("null".into(), |via| {
        format!(
            "{{\"site\":{},\"child_ordinal\":{},\"child_owner\":{},\"child_index\":{}}}",
            site_json(&via.site),
            via.child_ordinal,
            id_json(&via.child_owner, false),
            via.child_index
        )
    });
    format!(
        "{{\"kind\":\"slot\",\"owner\":{},\"index\":{},\"origin\":{},\"family\":{},\"protocol\":{},\"methods\":{},\"default_methods\":{},\"callback\":{},\"stored_path\":{},\"position\":{},\"via\":{}}}\n",
        id_json(&slot.owner, false),
        slot.index,
        site_json(&slot.origin),
        json!(slot.family),
        serde_json::to_value(slot.protocol).unwrap(),
        serde_json::to_value(&slot.methods).unwrap(),
        serde_json::to_value(&slot.default_methods).unwrap(),
        cb_value(&slot.callback),
        json!(slot.stored_path),
        json!([slot.position.0, slot.position.1, slot.position.2, slot.position.3]),
        via
    )
}

fn rejection_line(rejection: &Rejection) -> String {
    format!(
        "{{\"kind\":\"rejection\",\"site\":{},\"app\":{},\"reason\":{}}}\n",
        site_json(&rejection.site),
        opt_id_json(&rejection.app),
        json!(rejection.reason)
    )
}

fn stop_line(stop: &Stop) -> String {
    format!(
        "{{\"kind\":\"stop\",\"owner\":{},\"index\":{},\"site\":{},\"reason\":{}}}\n",
        id_json(&stop.owner, false),
        stop.index,
        site_json(&stop.site),
        json!(stop.reason)
    )
}

/// Fact and import-refusal lines as `dump`, then mounts in site order, slots by allocation and
/// sequence index, mount refusals in site/role order, rejections in site order, then stops.
pub(super) fn dump_snapshots(snap: &Snapshots) -> Vec<u8> {
    let mut out = dump(&snap.facts, &snap.import_refusals);
    let mut mounts: Vec<&Mount> = snap.mounts.iter().collect();
    mounts.sort_by(|a, b| a.site.cmp(&b.site));
    for mount in &mounts {
        out.extend(mount_line(mount).bytes());
    }
    for slot in snap.sequences.values().flatten() {
        out.extend(slot_line(slot).bytes());
    }
    for mount in &mounts {
        let mut reasons = mount.reasons.clone();
        reasons.sort();
        for (role, reason) in reasons {
            out.extend(
                format!(
                    "{{\"kind\":\"mount_refusal\",\"site\":{},\"role\":{},\"reason\":{}}}\n",
                    site_json(&mount.site),
                    json!(role),
                    json!(reason)
                )
                .bytes(),
            );
        }
    }
    let mut rejections: Vec<&Rejection> = snap.rejections.iter().collect();
    rejections.sort_by(|a, b| a.site.cmp(&b.site));
    for rejection in rejections {
        out.extend(rejection_line(rejection).bytes());
    }
    for stop in &snap.stops {
        out.extend(stop_line(stop).bytes());
    }
    out
}

fn regenerate_snapshots(sources: &[(&str, &str)], reversed: bool) -> Vec<u8> {
    let mut ordered = sources.to_vec();
    if reversed {
        ordered.reverse();
    }
    dump_snapshots(&collect_snapshots(&parsed(&ordered)))
}

/// Source-derived JSON pieces for the goldens.
struct Gold<'a> {
    sources: &'a [(&'a str, &'a str)],
}

impl Gold<'_> {
    fn site(&self, file: &str, text: &str, nth: usize) -> (usize, String) {
        let start = byte_of(self.sources, file, (text, nth));
        let line = line_at(self.sources, file, start);
        (
            start,
            format!(
                "{{\"file\":\"{file}\",\"start_byte\":{start},\"end_byte\":{},\"line\":{line}}}",
                start + text.len()
            ),
        )
    }
    fn id(&self, file: &str, binding: &str, ctor: &str, status: bool) -> String {
        let byte = byte_of(self.sources, file, (ctor, 0));
        let status = if status { ",\"status\":\"router\"" } else { "" };
        format!(
            "{{\"binding\":\"{binding}\",\"construction_byte\":{byte},\"file\":\"{file}\",\"invocations\":[]{status}}}"
        )
    }
}

#[test]
fn reciprocal_snapshot_dump_is_exact_and_order_independent() {
    let source = include_str!("../../../../../tests/routes_matrix/es1-18/app.py");
    let files = [("app.py", source)];
    let g = Gold { sources: &files };
    let (app, items, mirror) = (
        ("app", "FastAPI(docs_url"),
        ("items", "APIRouter(tags=[\"items\"])"),
        ("mirror", "APIRouter(tags=[\"mirror\"])"),
    );
    let id = |(b, c): (&str, &str), status| g.id("app.py", b, c, status);
    let version = |owner: (&str, &str), len: usize| {
        format!(
            "{{\"allocation\":{},\"complete\":true,\"len\":{len},\"stop\":null}}",
            id(owner, false)
        )
    };
    let lit = |v: &str| format!("{{\"status\":\"literal\",\"value\":\"{v}\"}}");
    let mut golden = String::new();
    // Mounts, in site order.
    let inc = [
        (
            "mirror.include_router(items, prefix=\"/first\")",
            mirror,
            items,
            "/first",
            1,
        ),
        (
            "items.include_router(mirror, prefix=\"/mirror\")",
            items,
            mirror,
            "/mirror",
            2,
        ),
        (
            "app.include_router(items, prefix=\"/api\")",
            app,
            items,
            "/api",
            3,
        ),
    ];
    let mut sites = vec![];
    for (text, parent, child, prefix, len) in inc {
        let (byte, site) = g.site("app.py", text, 0);
        golden += &format!(
            "{{\"kind\":\"mount\",\"site\":{site},\"position\":[\"app.py\",{byte},0],\"parent\":{},\"child\":{},\"prefix\":{},\"guard\":null,\"version\":{}}}\n",
            id(parent, true),
            id(child, true),
            lit(prefix),
            version(child, len)
        );
        sites.push((byte, site));
    }
    // Slots: app first (lowest construction byte), then items, then mirror.
    let get_items = g.site("app.py", "@items.get(\"/items\")", 0);
    let get_health = g.site("app.py", "@mirror.get(\"/health\")", 0);
    let cb = |text: &str, name: &str| {
        let (byte, _) = g.site("app.py", text, 0);
        let line = line_at(&files, "app.py", byte);
        format!("{{\"file\":\"app.py\",\"name\":\"{name}\",\"start_byte\":{byte},\"start_line\":{line},\"status\":\"resolved\"}}")
    };
    let slot = |owner,
                index: usize,
                origin: &(usize, String),
                name: &str,
                text: &str,
                path: &str,
                pos: String,
                via: String| {
        format!(
            "{{\"kind\":\"slot\",\"owner\":{},\"index\":{index},\"origin\":{},\"family\":\"verb\",\"protocol\":\"http\",\"methods\":{{\"known\":[\"GET\"]}},\"default_methods\":null,\"callback\":{},\"stored_path\":\"{path}\",\"position\":{pos},\"via\":{via}}}\n",
            id(owner, false),
            origin.1,
            cb(text, name)
        )
    };
    let via = |n: usize, ord: usize, child, index: usize| {
        format!(
            "{{\"site\":{},\"child_ordinal\":{ord},\"child_owner\":{},\"child_index\":{index}}}",
            sites[n].1,
            id(child, false)
        )
    };
    let copy_pos = |n: usize, k: usize| format!("[\"app.py\",{},0,{k}]", sites[n].0);
    let direct = |origin: &(usize, String)| format!("[\"app.py\",{},0,null]", origin.0);
    let (ti, th) = ("@items.get(\"/items\")", "@mirror.get(\"/health\")");
    golden += &slot(
        app,
        0,
        &get_items,
        "list_items",
        ti,
        "/api/items",
        copy_pos(2, 0),
        via(2, 0, items, 0),
    );
    golden += &slot(
        app,
        1,
        &get_health,
        "health",
        th,
        "/api/mirror/health",
        copy_pos(2, 1),
        via(2, 1, items, 1),
    );
    golden += &slot(
        app,
        2,
        &get_items,
        "list_items",
        ti,
        "/api/mirror/first/items",
        copy_pos(2, 2),
        via(2, 2, items, 2),
    );
    golden += &slot(
        items,
        0,
        &get_items,
        "list_items",
        ti,
        "/items",
        direct(&get_items),
        "null".into(),
    );
    golden += &slot(
        items,
        1,
        &get_health,
        "health",
        th,
        "/mirror/health",
        copy_pos(1, 0),
        via(1, 0, mirror, 0),
    );
    golden += &slot(
        items,
        2,
        &get_items,
        "list_items",
        ti,
        "/mirror/first/items",
        copy_pos(1, 1),
        via(1, 1, mirror, 1),
    );
    golden += &slot(
        mirror,
        0,
        &get_health,
        "health",
        th,
        "/health",
        direct(&get_health),
        "null".into(),
    );
    golden += &slot(
        mirror,
        1,
        &get_items,
        "list_items",
        ti,
        "/first/items",
        copy_pos(0, 0),
        via(0, 0, items, 0),
    );

    let got = regenerate_snapshots(&files, false);
    let facts = dump(&collect(&parsed(&files)).facts, &[]);
    let mut want = facts.clone();
    want.extend(golden.bytes());
    assert_eq!(
        String::from_utf8(got.clone()).unwrap(),
        String::from_utf8(want).unwrap(),
        "golden bytes"
    );
    assert_eq!(
        got,
        regenerate_snapshots(&files, true),
        "reversed insertion order"
    );
    assert_eq!(
        got,
        regenerate_snapshots(&files, false),
        "fresh index, second run"
    );
    assert_eq!(*got.last().unwrap(), b'\n');
}

#[test]
fn refused_import_snapshot_dump_is_exact_and_order_independent() {
    let owner = "from fastapi import APIRouter\nr = APIRouter()\n@r.get('/x')\ndef h(): pass\n";
    let app = "from fastapi import APIRouter, FastAPI\napp = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\nfrom owner import r\napp.include_router(r)\n";
    let files = [("owner.py", owner), ("app.py", app)];
    let g = Gold { sources: &files };
    let (byte, site) = g.site("app.py", "app.include_router(r)", 0);
    let child = |status| g.id("owner.py", "r", "APIRouter()", status);
    let (dbyte, origin) = g.site("owner.py", "@r.get('/x')", 0);
    let def_line = line_at(&files, "owner.py", dbyte);
    // DESIGN 12.8 F1 (amended): a replayed in-repo import that writes nothing on the router is
    // transparent: the mount has a complete version and the app holds a copy of /x.
    let golden = format!(
        "{{\"kind\":\"mount\",\"site\":{site},\"position\":[\"app.py\",{byte},0],\"parent\":{},\"child\":{},\"prefix\":{{\"status\":\"absent\"}},\"guard\":null,\"version\":{{\"allocation\":{},\"complete\":true,\"len\":1,\"stop\":null}}}}\n\
         {{\"kind\":\"slot\",\"owner\":{},\"index\":0,\"origin\":{origin},\"family\":\"verb\",\"protocol\":\"http\",\"methods\":{{\"known\":[\"GET\"]}},\"default_methods\":null,\"callback\":{{\"file\":\"owner.py\",\"name\":\"h\",\"start_byte\":{dbyte},\"start_line\":{def_line},\"status\":\"resolved\"}},\"stored_path\":\"/x\",\"position\":[\"app.py\",{byte},0,0],\"via\":{{\"site\":{site},\"child_ordinal\":0,\"child_owner\":{},\"child_index\":0}}}}\n\
         {{\"kind\":\"slot\",\"owner\":{},\"index\":0,\"origin\":{origin},\"family\":\"verb\",\"protocol\":\"http\",\"methods\":{{\"known\":[\"GET\"]}},\"default_methods\":null,\"callback\":{{\"file\":\"owner.py\",\"name\":\"h\",\"start_byte\":{dbyte},\"start_line\":{def_line},\"status\":\"resolved\"}},\"stored_path\":\"/x\",\"position\":[\"owner.py\",{dbyte},0,null],\"via\":null}}\n",
        g.id("app.py", "app", "FastAPI(docs_url", true),
        child(true),
        child(false),
        g.id("app.py", "app", "FastAPI(docs_url", false),
        child(false),
        child(false),
    );
    let got = regenerate_snapshots(&files, false);
    let mut want = dump(&collect(&parsed(&files)).facts, &[]);
    want.extend(golden.bytes());
    assert_eq!(
        String::from_utf8(got.clone()).unwrap(),
        String::from_utf8(want).unwrap(),
        "golden bytes"
    );
    assert_eq!(
        got,
        regenerate_snapshots(&files, true),
        "reversed insertion order"
    );
    assert_eq!(*got.last().unwrap(), b'\n');
}
