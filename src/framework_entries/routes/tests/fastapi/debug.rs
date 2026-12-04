//! Test-only canonical dump of source facts. There is no product serializer, CLI or stderr hook.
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
