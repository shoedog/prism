use super::*;

#[test]
fn xread_arm_owner_span_oracle_and_keywords() {
    fn check(p: &crate::ast::ParsedFile) {
        let row=file_inventory("owner",p,"census");
        for (n, o) in p.all_functions().into_iter().filter(|n|p.dfg_owner_name(n).is_some())
            .zip(row["owners"].as_array().unwrap()) {
            let (a,b)=p.node_line_range(&n);
            let expected=p.assignment_lvalue_spans_on_lines(&n,&(a..=b).collect());
            assert_eq!(o["spans"],json!(expected.iter().map(|s|span_value(p,s)).collect::<Vec<_>>()));
            for s in &expected {
                assert!(o["allowed"].as_array().unwrap().contains(&span_value(p,s)));
            }
        }
        let decoded=validate_file(&row,row.clone());
        for o in row["owners"].as_array().unwrap() {
            let key=(o["owner"][0].as_u64().unwrap() as usize,o["owner"][1].as_u64().unwrap() as usize);
            assert_eq!(decoded[&key],decode_spans(&o["spans"]));
        }
    }
    for (language,source) in [
        (Language::Java,"class T { int f(){\n Object obj=new Object(){\n int m(){int z=1;return z;}\n }; return 0;} }"),
        (Language::Java,"class T { int f(){ Object obj=new Object(){ int m(){return 1;} }; return 0;} }"),
        (Language::Java,"class T { int f(){\n class L {int m(){int z=1;return z;}}\n Runnable r=()->{int x=1;};return 0;} }"),
        (Language::Cpp,"int f(){\n auto l=[](){int x=1;return x;};\n struct L {\n int m(){int z=1;return z;}\n } l2;return l();}"),
        (Language::Cpp,"struct T {int x; T(int y) try : x(y) {int z=y;} catch(...) {x=0;}};"),
        (Language::C,"int f(){\n int g(){int x=1;return x;}\n return g();}"),
    ] { check(&crate::ast::ParsedFile::parse("owner",source,language).unwrap()); }
    // All fixtures, collecting every refusal rather than stopping at the first.
    // The survey arm checkout has no #818 fixtures: XREAD_FIXTURE_ROOT names the test branch's directory.
    let root=std::path::PathBuf::from(std::env::var("XREAD_FIXTURE_ROOT").expect("XREAD_FIXTURE_ROOT=<prism-818>/tests/fixtures/dfg_xread"));
    let mut failures=vec![];let mut count=0;
    for (dir,language) in [("c",Language::C),("cpp",Language::Cpp),("java",Language::Java)] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path=entry.unwrap().path();if !path.is_file(){continue;}count+=1;
            if std::panic::catch_unwind(||check(&crate::ast::ParsedFile::parse("owner",&std::fs::read_to_string(&path).unwrap(),language).unwrap())).is_err(){failures.push(path);}
        }
    }
    assert_eq!(count,134);assert!(failures.is_empty(),"all refused span catalogues: {failures:?}");
    // A same-line enclosing declaration contributes raw keyword spans to m.
    let p=crate::ast::ParsedFile::parse("owner","class T { int f(){ Object obj=new Object(){ int m(){return 1;} }; return 0;} }",Language::Java).unwrap();
    let row=file_inventory("owner",&p,"census");
    let m=row["owners"].as_array().unwrap().iter().find(|o|o["owner"][2]=="m").unwrap();
    assert!(m["spans"].as_array().unwrap().iter().any(|s|s["text"]=="return"));
    assert!(m["spans"].as_array().unwrap().iter().any(|s|s["start_byte"].as_u64().unwrap()<m["owner"][0].as_u64().unwrap()));
    let mut changed=row.clone();
    let m=changed["owners"].as_array_mut().unwrap().iter_mut().find(|o|o["owner"][2]=="m").unwrap();
    let keyword=m["spans"].as_array().unwrap().iter().find(|s|s["text"]=="return").unwrap().clone();
    m["spans"]=json!([keyword.clone(),keyword]); // ordered multiplicity is legal
    validate_file(&changed,row.clone());
    changed["owners"].as_array_mut().unwrap().iter_mut().find(|o|o["owner"][2]=="m").unwrap()["spans"][0]["text"]=json!("forged");
    assert!(std::panic::catch_unwind(||validate_file(&changed,row)).is_err());
}

#[test]
fn xread_arm_producer_owner_forms() {
    for (language,source,names) in [
        (Language::Cpp,"template<int N> int get(){return N;} int f(){return 0;}",vec!["get","get","f"]),
        (Language::Cpp,"template<class T> struct Box {};",vec![]),
        (Language::Java,"class T { static { int x=1; } { int y=2; } T(){} void f(){ Runnable r=()->{}; Object o=new Object(){ void g(){} }; } }",vec!["T","f","g"]),
        (Language::Java,"class T { int f(){return 1;} int f(int x){return x;} }",vec!["f","f"]),
    ] {
        let p=crate::ast::ParsedFile::parse("owner",source,language).unwrap();
        let row=file_inventory("owner",&p,"census");
        let rows=row["owners"].as_array().unwrap();
        assert_eq!(rows.iter().map(|o|o["owner"][2].as_str().unwrap()).collect::<Vec<_>>(),names);
        let decoded=validate_file(&row,row.clone());
        assert_eq!(decoded.len(),rows.len());
        for owner in rows {
            let key=(owner["owner"][0].as_u64().unwrap() as usize,owner["owner"][1].as_u64().unwrap() as usize);
            assert_eq!(decoded[&key],decode_spans(&owner["spans"]));
        }
    }
}
fn fixture() -> BTreeMap<String, crate::ast::ParsedFile> {
    [
        ("a.c", include_str!("../fixtures/xread_arm/a.c")),
        ("b.c", include_str!("../fixtures/xread_arm/b.c")),
        ("zero.c", include_str!("../fixtures/xread_arm/zero.c")),
    ]
    .into_iter()
    .map(|(f, s)| {
        (
            f.into(),
            crate::ast::ParsedFile::parse(f, s, Language::C).unwrap(),
        )
    })
    .collect()
}
#[test]
fn xread_arm_identity_and_combined() {
    let files = fixture();
    let refs = files.iter().map(|(k, v)| (k.clone(), v)).collect();
    let base = inventory(
        &refs,
        &crate::call_graph::c::macro_census::CMacroCensus::from_files(&files),
    );
    assert_eq!(base["files"][2]["owners"], json!([]));
    let empty = json!({"schema":1,"mode":"replace-files","selected":[],"files":[]});
    let mut outside = decode_spans(&base["files"][0]["owners"][0]["spans"]);
    let before = outside.clone();
    validate(&empty, &base);
    replace(&empty, "a.c", (0, 0), &mut outside);
    assert_eq!(outside, before);
    let mut changed = base.clone();
    changed["files"][0]["owners"][0]["spans"] = json!([]);
    let b = &mut changed["files"][1]["owners"][0];
    let gain = b["allowed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["text"] == "o" && s["line"] == 3)
        .unwrap()
        .clone();
    b["spans"].as_array_mut().unwrap().insert(0, gain.clone());
    b["spans"].as_array_mut().unwrap().push(gain.clone());
    let mut fewer = changed.clone();
    fewer["files"][1]["owners"][0]["spans"]
        .as_array_mut()
        .unwrap()
        .pop();
    // Whole owner and path removals leave the neighbouring owner byte-identical.
    let duplicate = fewer.clone();
    fewer["files"][1]["owners"][0]["spans"] = json!([]);
    let mut path = changed.clone();
    path["files"][1]["owners"][0]["spans"]
        .as_array_mut()
        .unwrap()
        .retain(|s| s["path"]["base"] != "first");
    for doc in [&base, &changed, &duplicate, &fewer, &path] {
        validate(doc, &base);
        for (i, f) in doc["files"].as_array().unwrap().iter().enumerate() {
            for (j, o) in f["owners"].as_array().unwrap().iter().enumerate() {
                let mut actual = decode_spans(&base["files"][i]["owners"][j]["spans"]);
                replace(
                    doc,
                    f["file"].as_str().unwrap(),
                    (
                        o["owner"][0].as_u64().unwrap() as usize,
                        o["owner"][1].as_u64().unwrap() as usize,
                    ),
                    &mut actual,
                );
                assert_eq!(actual, decode_spans(&o["spans"]));
            }
        }
    }
    let mut bad = base.clone();
    for key in ["mode", "schema", "selected"] {
        bad.as_object_mut().unwrap().remove(key);
        assert!(std::panic::catch_unwind(|| validate(&bad, &base)).is_err());
        bad = base.clone();
    }
    for key in ["source_sha256", "language", "grammar", "census", "owners"] {
        bad["files"][0][key] = Value::Null;
        assert!(std::panic::catch_unwind(|| validate(&bad, &base)).is_err());
        bad = base.clone();
    }
    for key in ["text", "path", "line", "start_byte", "end_byte"] {
        bad["files"][0]["owners"][0]["spans"][0][key] = Value::Null;
        assert!(std::panic::catch_unwind(|| validate(&bad, &base)).is_err());
        bad = base.clone();
    }
}

#[test]
fn xread_arm_streaming_roundtrip_and_refusals() {
    let files = fixture();
    let refs = files.iter().map(|(k, v)| (k.clone(), v)).collect();
    let census = crate::call_graph::c::macro_census::CMacroCensus::from_files(&files);
    let base = inventory(&refs, &census);
    let mut bytes = Vec::new();
    write_inventory(&mut bytes, &refs, &input_digest(&refs, &census));
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), base);
    // Reverse top-level field order, strict framing and zero owners.
    for text in [
        String::from_utf8(bytes).unwrap(),
        format!(
            "{{\"files\":{},\"selected\":{},\"mode\":\"replace-files\",\"schema\":1}}",
            base["files"], base["selected"]
        ),
    ] {
        let decoded = read_intervention(text.as_bytes(), |name| {
            base["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["file"] == name)
                .unwrap()
                .clone()
        });
        assert!(decoded["zero.c"].is_empty());
        assert_eq!(decoded.len(), 3);
        for suffix in ["x", "{}"] {
            assert!(std::panic::catch_unwind(|| read_intervention(
                format!("{text}{suffix}").as_bytes(),
                |name| base["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["file"] == name)
                    .unwrap()
                    .clone()
            ))
            .is_err());
        }
    }
    for text in [
        "{}",
        "{\"schema\":1,\"schema\":1}",
        "{\"schema\":true,\"mode\":\"replace-files\",\"selected\":[],\"files\":[]}",
        "{\"schema\":1.0,\"mode\":\"replace-files\",\"selected\":[],\"files\":[]}",
        "{\"schema\":1,\"mode\":\"replace-files\",\"selected\":[],\"files\":[],\"extra\":0}",
        "{\"schema\":1,\"mode\":\"replace-files\",\"selected\":[\"a.c\"],\"files\":[]}",
    ] {
        assert!(std::panic::catch_unwind(|| read_intervention(
            text.as_bytes(),
            |_| unreachable!()
        ))
        .is_err());
    }
    // Selection may be empty/subset/reordered; file and owner order bind spans exactly.
    for indices in [vec![], vec![2], vec![1, 0], vec![0, 0]] {
        let rows: Vec<_> = indices.iter().map(|i| base["files"][*i].clone()).collect();
        let doc = json!({"schema":1,"mode":"replace-files","selected":rows.iter().map(|r| &r["file"]).collect::<Vec<_>>(),"files":rows});
        let result = std::panic::catch_unwind(|| validate(&doc, &base));
        assert_eq!(result.is_err(), indices == vec![0, 0]);
    }
}

// Keep S0d's full-scope generator as an independent wire/digest oracle, test-only.
fn inventory(
    files: &BTreeMap<String, &crate::ast::ParsedFile>,
    census: &crate::call_graph::c::macro_census::CMacroCensus,
) -> Value {
    let mut shared = BTreeMap::new();
    let inputs: Vec<_> = files
        .iter()
        .map(|(f, p)| {
            let key = (
                p.c_census_texts()
                    .map(|t| std::sync::Arc::as_ptr(t) as usize),
                p.c_census_lost()
                    .map(|t| std::sync::Arc::as_ptr(t) as usize),
            );
            let extra = shared.entry(key).or_insert_with(|| {
                hash(
                    &serde_json::to_vec(&json!([
                        p.c_census_texts().map(|t| &**t),
                        p.c_census_lost().map(|t| &**t)
                    ]))
                    .unwrap(),
                )
            });
            json!([f, hash(p.source.as_bytes()), p.language, extra])
        })
        .collect();
    let census = hash(
        &serde_json::to_vec(&json!(["dfg-build-inputs-v1", inputs, census.digest()])).unwrap(),
    );
    let records: Vec<_> = files.iter().filter(|(_,p)| matches!(p.language,Language::C|Language::Cpp|Language::Java)).map(|(f,p)| {
        let mut nodes = vec![p.tree.root_node()];
        let mut candidates = Vec::new();
        while let Some(n) = nodes.pop() {
            nodes.extend(n.named_children(&mut n.walk()));
            if matches!(n.kind(),"identifier"|"field_identifier"|"field_expression"|"subscript_expression"|"field_access"|"array_access") {
                for path in p.recorded_write_paths(n) { candidates.push(span_value(p,&PathSpan {
                    path,line:n.start_position().row+1,start_byte:n.start_byte(),end_byte:n.end_byte()})); }
            }
        }
        let owners: Vec<_> = p.all_functions().into_iter().filter_map(|n| {
            let name = p.dfg_owner_name(&n)?;
            let (a,b) = p.node_line_range(&n);
            let spans: Vec<_> = p.assignment_lvalue_spans_on_lines(&n,&(a..=b).collect()).iter().map(|s| span_value(p,s)).collect();
            let mut allowed: Vec<_> = candidates.iter().filter(|s| s["start_byte"].as_u64().unwrap() >= n.start_byte() as u64 && s["end_byte"].as_u64().unwrap() <= n.end_byte() as u64).cloned().chain(spans.iter().cloned()).collect();
            allowed.sort_by_key(Value::to_string); allowed.dedup();
            Some(json!({"owner":[n.start_byte(),n.end_byte(),name],"allowed":allowed,"spans":spans}))
        }).collect();
        json!({"file":f,"source_sha256":hash(p.source.as_bytes()),"language":p.language,
            "grammar":env!("GRAMMAR_FINGERPRINT"),"census":census,"owners":owners})
    }).collect();
    json!({"schema":1,"mode":"replace-files","selected":records.iter().map(|r| &r["file"]).collect::<Vec<_>>(),"files":records})
}
fn validate(doc: &Value, base: &Value) -> Replacements {
    let index: BTreeMap<_, _> = base["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["file"].as_str().unwrap(), r))
        .collect();
    read_intervention(doc.to_string().as_bytes(), |name| {
        (*index.get(name).expect("unknown file")).clone()
    })
}
fn replace(doc: &Value, file: &str, owner: (usize, usize), spans: &mut Vec<PathSpan>) {
    super::replace(&validate(doc, doc), file, owner, spans);
}

#[test]
fn xread_arm_incremental_read_and_indexed_replacement() {
    // The reader refuses to supply the next file until validation consumed the previous one.
    use std::cell::Cell;
    struct Gated<'a> {
        bytes: &'a [u8],
        pos: usize,
        gate: usize,
        opened: &'a Cell<bool>,
    }
    impl Read for Gated<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            assert!(
                self.pos <= self.gate || self.opened.get(),
                "read ahead of file validation"
            );
            if self.pos == self.bytes.len() || out.is_empty() {
                return Ok(0);
            }
            out[0] = self.bytes[self.pos];
            self.pos += 1;
            Ok(1)
        }
    }
    let mut files = fixture();
    let texts = std::sync::Arc::new(BTreeMap::from([(
        "escaped\".h".into(),
        "#define É 1\n".into(),
    )]));
    let lost = std::sync::Arc::new(BTreeSet::from(["missing.h".into()]));
    for p in files.values_mut() {
        p.set_c_census_texts(texts.clone());
        p.set_c_census_lost(lost.clone());
    }
    let refs = files.iter().map(|(k, v)| (k.clone(), v)).collect();
    let census = crate::call_graph::c::macro_census::CMacroCensus::from_files(&files);
    let base = inventory(&refs, &census);
    let mut dumped = Vec::new();
    write_inventory(&mut dumped, &refs, &input_digest(&refs, &census));
    assert_eq!(serde_json::from_slice::<Value>(&dumped).unwrap(), base);
    let first = &base["files"][0];
    let second = &base["files"][1];
    let head = format!("{{\"files\":[{first}");
    let text = format!(
        "{head},{second}],\"selected\":[\"a.c\",\"b.c\"],\"schema\":1,\"mode\":\"replace-files\"}}"
    );
    let opened = Cell::new(false);
    let decoded = read_intervention(
        Gated {
            bytes: text.as_bytes(),
            pos: 0,
            gate: head.len(),
            opened: &opened,
        },
        |name| {
            if name == "a.c" {
                opened.set(true);
                first.clone()
            } else {
                assert_eq!(name, "b.c");
                second.clone()
            }
        },
    );
    let o = &first["owners"][0];
    let owner = (
        o["owner"][0].as_u64().unwrap() as usize,
        o["owner"][1].as_u64().unwrap() as usize,
    );
    let mut spans = Vec::new();
    super::replace(&decoded, "a.c", owner, &mut spans);
    assert_eq!(spans, decode_spans(&o["spans"]));
    assert!(std::panic::catch_unwind(|| {
        let mut spans = Vec::new();
        super::replace(&decoded, "a.c", (0, 0), &mut spans);
    })
    .is_err());
    let before = spans.clone();
    super::replace(&decoded, "outside.c", owner, &mut spans);
    assert_eq!(spans, before);
}

#[test]
fn xread_arm_candidate_ranges_match_full_scan() {
    for (language, source) in [
        (
            Language::C,
            "int outside; void a(){int x; x=1;} void b(){int y; y=2;}",
        ),
        (
            Language::Cpp,
            "struct A { int x; void a(){x=1;} void b(){auto f=[&](){x=2;};} };",
        ),
        (
            Language::Java,
            "class A { int x; void a(){x=1;} void b(){x=2;} }",
        ),
        (Language::C, "int outside;"),
    ] {
        let p = crate::ast::ParsedFile::parse("ranges", source, language).unwrap();
        let indexed = file_inventory("ranges", &p, "census");
        let mut nodes = vec![p.tree.root_node()];
        let mut candidates = Vec::new();
        while let Some(n) = nodes.pop() {
            nodes.extend(n.named_children(&mut n.walk()));
            if matches!(
                n.kind(),
                "identifier"
                    | "field_identifier"
                    | "field_expression"
                    | "subscript_expression"
                    | "field_access"
                    | "array_access"
            ) {
                for path in p.recorded_write_paths(n) {
                    candidates.push(span_value(
                        &p,
                        &PathSpan {
                            path,
                            line: n.start_position().row + 1,
                            start_byte: n.start_byte(),
                            end_byte: n.end_byte(),
                        },
                    ));
                }
            }
        }
        for o in indexed["owners"].as_array().unwrap() {
            let mut expected: Vec<_> = candidates
                .iter()
                .filter(|s| {
                    s["start_byte"].as_u64().unwrap() >= o["owner"][0].as_u64().unwrap()
                        && s["end_byte"].as_u64().unwrap() <= o["owner"][1].as_u64().unwrap()
                })
                .cloned()
                .chain(o["spans"].as_array().unwrap().iter().cloned())
                .collect();
            expected.sort_by_key(Value::to_string);
            expected.dedup();
            assert_eq!(o["allowed"], json!(expected));
        }
    }
}

#[test]
fn xread_arm_streaming_population_and_io() {
    let mut files = fixture();
    let renamed = files.remove("a.c").unwrap();
    files.insert("é\".c".into(), renamed);
    files.insert(
        "foreign.py".into(),
        crate::ast::ParsedFile::parse("foreign.py", "x=1", Language::Python).unwrap(),
    );
    let refs = files.iter().map(|(k, v)| (k.clone(), v)).collect();
    let census = crate::call_graph::c::macro_census::CMacroCensus::from_files(&files);
    let base = inventory(&refs, &census);
    let mut dumped = Vec::new();
    write_inventory(&mut dumped, &refs, &input_digest(&refs, &census));
    assert_eq!(serde_json::from_slice::<Value>(&dumped).unwrap(), base);
    assert_eq!(validate(&base, &base).len(), 3);
    let mut bad = Vec::new();
    for key in [
        "file",
        "source_sha256",
        "language",
        "grammar",
        "census",
        "owners",
        "extra",
    ] {
        let mut doc = base.clone();
        doc["files"][0][key] = json!("forged");
        bad.push(doc);
    }
    let mut doc = base.clone();
    doc["files"][0]["owners"] = json!([]);
    bad.push(doc);
    let mut doc = base.clone();
    doc["files"][0]["owners"].as_array_mut().unwrap().reverse();
    bad.push(doc);
    let mut doc = base.clone();
    let o = doc["files"][0]["owners"][0].clone();
    doc["files"][0]["owners"].as_array_mut().unwrap().push(o);
    bad.push(doc);
    let mut doc = base.clone();
    doc["selected"].as_array_mut().unwrap().reverse();
    bad.push(doc);
    for doc in bad {
        assert!(std::panic::catch_unwind(|| validate(&doc, &base)).is_err());
    }
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("injected write failure"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(std::panic::catch_unwind(|| write_inventory(&mut Broken, &refs, "census")).is_err());
    let files = BTreeMap::new();
    let refs = BTreeMap::new();
    let census = crate::call_graph::c::macro_census::CMacroCensus::from_files(&files);
    let mut dumped = Vec::new();
    write_inventory(&mut dumped, &refs, &input_digest(&refs, &census));
    let empty = inventory(&refs, &census);
    assert_eq!(serde_json::from_slice::<Value>(&dumped).unwrap(), empty);
    assert!(read_intervention(dumped.as_slice(), |_| unreachable!()).is_empty());
}

// Separate child processes keep OnceLock/env state out of the existing arm tests.
#[test]
fn xread_arm_global_fallback_child() {
    let Some(root) = std::env::var_os("XREAD_FALLBACK_TEST_ROOT") else { return };
    crate::build_pool::install(|| {
        let repo = crate::repo_loader::load_repo(std::path::Path::new(&root)).unwrap();
        let index = crate::navigation::NavigationIndex::build(&repo);
        let result = json!({
            "edges":crate::navigation::queries::dfg_edge_dump(index.cpg()),
            "calls":crate::navigation::queries::call_stats(index.call_graph())
        });
        std::fs::write(std::env::var_os("XREAD_FALLBACK_TEST_OUT").unwrap(),
            serde_json::to_vec(&result).unwrap()).unwrap();
    });
}

#[test]
fn xread_arm_global_fallback_identity_and_deletion() {
    use std::path::PathBuf;
    use std::process::Command;
    let fixtures = PathBuf::from(std::env::var("XREAD_FIXTURE_ROOT").expect("XREAD_FIXTURE_ROOT"));
    let temp = std::env::temp_dir().join(format!("xread-fallback-{}", std::process::id()));
    std::fs::create_dir(&temp).unwrap();
    for (language, file) in [("Go", "s184.go"), ("Rust", "s187.rs")] {
        let dir = temp.join(language);
        std::fs::create_dir(&dir).unwrap();
        let root = dir.join("repo");
        std::fs::create_dir(&root).unwrap();
        std::fs::copy(fixtures.join("parity").join(file), root.join(file)).unwrap();
        for (name, text) in [
            ("zlegacy.c", "int legacy_c(int x){int y=x;return y;}"),
            ("zlegacy.cpp", "int legacy_cpp(int x){int y=x;return y;}"),
            ("zlegacy.java", "class Legacy { int f(int x){int y=x;return y;} }"),
        ] { std::fs::write(root.join(name), text).unwrap(); }
        let run = |label: &str, extras: &[(&str, &std::path::Path)]| {
            let output = dir.join(format!("{label}.json"));
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", "data_flow::build::xread_survey::tests::xread_arm_global_fallback_child",
                "--nocapture", "--test-threads=1"]);
            for (k, _) in std::env::vars_os() {
                if k.to_string_lossy().starts_with("PRISM_XREAD_SURVEY_") { cmd.env_remove(k); }
            }
            cmd.env("XREAD_FALLBACK_TEST_ROOT", &root)
                .env("XREAD_FALLBACK_TEST_OUT", &output).env("PRISM_EDGES_BYTES", "1");
            for (k, v) in extras { cmd.env(k, v); }
            let result = cmd.output().unwrap();
            if label == "refused" {
                assert!(!result.status.success());
                assert!(String::from_utf8_lossy(&result.stderr).contains("unknown file family"));
                return Vec::new();
            }
            assert!(result.status.success(), "{label}: {}", String::from_utf8_lossy(&result.stderr));
            std::fs::read(output).unwrap()
        };
        let baseline = run("base", &[]);
        let default_dump = dir.join("default-inventory.json");
        assert_eq!(baseline, run("default", &[("PRISM_XREAD_SURVEY_FILES_DUMP", &default_dump)]));
        let default: Value = serde_json::from_slice(&std::fs::read(default_dump).unwrap()).unwrap();
        assert_eq!(default["selected"], json!(["zlegacy.c", "zlegacy.cpp", "zlegacy.java"]));
        let dump = dir.join("inventory.json");
        let on = std::path::Path::new("1");
        assert_eq!(baseline, run("dump", &[("PRISM_XREAD_SURVEY_GLOBAL_FALLBACK", on),
            ("PRISM_XREAD_SURVEY_FILES_DUMP", &dump)]));
        let mut doc: Value = serde_json::from_slice(&std::fs::read(&dump).unwrap()).unwrap();
        assert_eq!(doc["selected"], json!([file, "zlegacy.c", "zlegacy.cpp", "zlegacy.java"]));
        for original in default["files"].as_array().unwrap() {
            let opted = doc["files"].as_array().unwrap().iter().find(|f| f["file"] == original["file"]).unwrap();
            assert_eq!(serde_json::to_vec(original).unwrap(), serde_json::to_vec(opted).unwrap());
        }
        assert_eq!(doc["files"][0]["language"], language);
        assert!(doc["files"][0]["owners"].as_array().unwrap().iter()
            .any(|o| !o["spans"].as_array().unwrap().is_empty()), "nonzero deletion premise");
        assert_eq!(baseline, run("identity", &[("PRISM_XREAD_SURVEY_GLOBAL_FALLBACK", on),
            ("PRISM_XREAD_SURVEY_FILES", &dump)]));
        assert!(run("refused", &[("PRISM_XREAD_SURVEY_FILES", &dump)]).is_empty());
        for owner in doc["files"][0]["owners"].as_array_mut().unwrap() { owner["spans"] = json!([]); }
        let deletion = dir.join("deletion-spans.json");
        std::fs::write(&deletion, serde_json::to_vec(&doc).unwrap()).unwrap();
        let changed = run("deletion", &[("PRISM_XREAD_SURVEY_GLOBAL_FALLBACK", on),
            ("PRISM_XREAD_SURVEY_FILES", &deletion)]);
        let before: Value = serde_json::from_slice(&baseline).unwrap();
        let after: Value = serde_json::from_slice(&changed).unwrap();
        assert_ne!(before["edges"], after["edges"], "{language}: deletion must reach consumer");
        assert_eq!(before["calls"], after["calls"], "span intervention cannot change call resolution");
    }
    std::fs::remove_dir_all(temp).unwrap();
}
