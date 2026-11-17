use super::*;
fn fixture() -> BTreeMap<String, crate::ast::ParsedFile> {
    [("a.c", include_str!("../fixtures/xread_arm/a.c")),
     ("b.c", include_str!("../fixtures/xread_arm/b.c")),
     ("zero.c", include_str!("../fixtures/xread_arm/zero.c"))].into_iter().map(|(f,s)|
        (f.into(), crate::ast::ParsedFile::parse(f,s,Language::C).unwrap())).collect()
}
#[test]
fn xread_arm_identity_and_combined() {
    let files = fixture();
    let refs = files.iter().map(|(k,v)| (k.clone(),v)).collect();
    let base = inventory(&refs, &crate::call_graph::c::macro_census::CMacroCensus::from_files(&files));
    assert_eq!(base["files"][2]["owners"], json!([]));
    let empty = json!({"schema":1,"mode":"replace-files","selected":[],"files":[]}); let mut outside = decode_spans(&base["files"][0]["owners"][0]["spans"]); let before = outside.clone();
    validate(&empty,&base); replace(&empty,"a.c",(0,0),&mut outside); assert_eq!(outside,before);
    let mut changed = base.clone();
    changed["files"][0]["owners"][0]["spans"] = json!([]);
    let b = &mut changed["files"][1]["owners"][0];
    let gain = b["allowed"].as_array().unwrap().iter().find(|s| s["text"]=="o" && s["line"]==3).unwrap().clone();
    b["spans"].as_array_mut().unwrap().insert(0,gain.clone()); b["spans"].as_array_mut().unwrap().push(gain.clone());
    let mut fewer = changed.clone();
    fewer["files"][1]["owners"][0]["spans"].as_array_mut().unwrap().pop();
    // Whole owner and path removals leave the neighbouring owner byte-identical.
    let duplicate = fewer.clone(); fewer["files"][1]["owners"][0]["spans"] = json!([]);
    let mut path = changed.clone();
    path["files"][1]["owners"][0]["spans"].as_array_mut().unwrap().retain(|s| s["path"]["base"]!="first");
    for doc in [&base,&changed,&duplicate,&fewer,&path] { validate(doc,&base);
        for (i,f) in doc["files"].as_array().unwrap().iter().enumerate() { for (j,o) in f["owners"].as_array().unwrap().iter().enumerate() {
            let mut actual = decode_spans(&base["files"][i]["owners"][j]["spans"]);
            replace(doc,f["file"].as_str().unwrap(),(o["owner"][0].as_u64().unwrap() as usize,o["owner"][1].as_u64().unwrap() as usize),&mut actual);
            assert_eq!(actual,decode_spans(&o["spans"]));
        }}
    }
    let mut bad = base.clone();
    for key in ["mode", "schema", "selected"] {
        bad.as_object_mut().unwrap().remove(key);
        assert!(std::panic::catch_unwind(|| validate(&bad,&base)).is_err());
        bad = base.clone();
    }
    for key in ["source_sha256", "language", "grammar", "census", "owners"] {
        bad["files"][0][key] = Value::Null;
        assert!(std::panic::catch_unwind(|| validate(&bad,&base)).is_err());
        bad = base.clone();
    }
    for key in ["text", "path", "line", "start_byte", "end_byte"] {
        bad["files"][0]["owners"][0]["spans"][0][key] = Value::Null;
        assert!(std::panic::catch_unwind(|| validate(&bad,&base)).is_err());
        bad = base.clone();
    }
}
