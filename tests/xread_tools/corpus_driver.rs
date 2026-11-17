//! Baseline observation adapter. S1p replaces baseline_spans with its public explicit-census entry.
use prism::{ast::ParsedFile, languages::Language, repo_loader, navigation::{NavigationIndex, queries}};
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Write, path::Path};
use tree_sitter::Node;

fn hash(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn manifest_hash(lane: &Value) -> String {
    let mut body = lane.clone();
    body.as_object_mut().unwrap().remove("sha256");
    // Match Python json.dumps(sort_keys=True, separators=(',', ':'), ensure_ascii=True).
    // serde_json's map order is sorted; its string escaping needs DEL/non-ASCII added.
    let mut ascii = String::new();
    for c in serde_json::to_string(&body).unwrap().chars() {
        if c >= '\u{7f}' {
            for unit in c.encode_utf16(&mut [0; 2]) { ascii.push_str(&format!("\\u{unit:04x}")); }
        } else { ascii.push(c); }
    }
    hash(ascii.as_bytes())
}
fn verify_manifest_hashes(manifest: &Value) {
    assert_eq!(manifest["schema"], 1);
    for lane in manifest["lanes"].as_array().unwrap() {
        assert_eq!(manifest_hash(lane), lane["sha256"].as_str().unwrap(), "manifest hash: {}", lane["lane"]);
    }
}
fn write(out: &Path, name: &str, value: &Value) {
    fs::write(out.join(name), format!("{}\n", serde_json::to_string_pretty(value).unwrap())).unwrap();
}
fn baseline_spans(p: &ParsedFile, n: Node, lines: &BTreeSet<usize>, _census: &CMacroCensus) -> Value {
    json!(p.assignment_lvalue_spans_on_lines(&n, lines).into_iter().enumerate().map(|(i,s)|
        json!({"ordinal":i,"start":s.start_byte,"end":s.end_byte,"line":s.line,
               "path":s.path.to_string(),"text":&p.source[s.start_byte..s.end_byte]})).collect::<Vec<_>>())
}
fn inventory(p: &ParsedFile, census: &CMacroCensus) -> Value {
    let lines = (1..=p.source.lines().count()+1).collect();
    let nodes = std::iter::once(p.tree.root_node()).chain(p.all_functions());
    json!(nodes.enumerate().map(|(i,n)| json!({"owner":[n.kind(),n.start_byte(),n.end_byte(),
        p.functions().iter().find(|f| f.start_byte==n.start_byte() && f.end_byte==n.end_byte()).and_then(|f| f.name.as_deref())],"root":i==0,
        "spans":baseline_spans(p,n,&lines,census)})).collect::<Vec<_>>())
}
fn forced(lane: &Value) -> BTreeMap<String, ParsedFile> {
    lane["files"].as_array().unwrap().iter().map(|f| {
        let rel = f["path"].as_str().unwrap();
        let language: Language = serde_json::from_value(f["language"].clone()).unwrap();
        assert_eq!(language, Language::Cpp, "forced census must use forced parser");
        let source = fs::read_to_string(Path::new(lane["root"].as_str().unwrap()).join(rel)).unwrap();
        (rel.to_owned(), ParsedFile::parse(rel, &source, language).unwrap())
    }).collect()
}
fn macro_population(p: &ParsedFile, c: &CMacroCensus) -> Vec<Value> {
    let mut stack = vec![p.tree.root_node()];
    let mut out = vec![];
    while let Some(n) = stack.pop() {
        stack.extend(n.named_children(&mut n.walk()));
        if n.kind() != "declaration" { continue; }
        // First declarator only; descend into all initializer calls, not uppercase text.
        let Some(first) = n.child_by_field_name("declarator") else { continue; };
        if first.kind() != "init_declarator" { continue; }
        let Some(value) = first.child_by_field_name("value") else { continue; };
        let mut calls = vec![value];
        while let Some(call) = calls.pop() {
            calls.extend(call.named_children(&mut call.walk()));
            if call.kind() != "call_expression" { continue; }
            let Some(callee) = call.child_by_field_name("function") else { continue; };
            if callee.kind() != "identifier" { continue; }
            let name = &p.source[callee.byte_range()];
            let status = match c.get(name) { Some(f) if f.poisoned => "poisoned", Some(_) => "recognized", None => "unknown" };
            let lines = (call.start_position().row+1..=call.end_position().row+1).collect();
            let spans = baseline_spans(p, n, &lines, c);
            out.push(json!({"path":p.path,"callee":name,"range":[call.start_byte(),call.end_byte()],
                "declaration":[n.start_byte(),n.end_byte()],"status":status,"baseline_contributions":spans}));
        }
    }
    out.sort_by_key(Value::to_string);
    out
}
fn observe() {
    let args: Vec<_> = std::env::args().collect();
    assert!(["observe", "native-nav", "production-census"].contains(&args[1].as_str()));
    let production = args[1] == "production-census";
    let arg = |key| args[args.iter().position(|a| a==key).expect("missing argument")+1].clone();
    let manifest: Value = serde_json::from_slice(&fs::read(arg("--manifest")).unwrap()).unwrap();
    verify_manifest_hashes(&manifest);
    let name = arg("--lane");
    let lane = manifest["lanes"].as_array().unwrap().iter().find(|l| l["lane"]==name).expect("unknown lane");
    let root = Path::new(lane["root"].as_str().unwrap());
    if let Some(external) = lane["external_inputs"].as_array() { for ext in external {
        for (path, expected) in ext["artifacts"].as_object().unwrap() {
            assert_eq!(hash(&fs::read(path).unwrap()), expected.as_str().unwrap(), "external configuration hash");
        }
    }}
    for f in lane["files"].as_array().unwrap() {
        assert_eq!(hash(&fs::read(root.join(f["path"].as_str().unwrap())).unwrap()), f["sha256"].as_str().unwrap(), "source hash");
        if let Some(artifacts) = f["config"]["artifacts"].as_object() { for (path,expected) in artifacts {
            assert_eq!(hash(&fs::read(path).unwrap()), expected.as_str().unwrap(), "configuration hash");
        }}
    }
    let out_arg = arg("--out");
    let out = Path::new(&out_arg);
    fs::create_dir(out).expect("refusing existing output");
    let forced_mode = lane["forced"]==true;
    assert!(!production || !forced_mode, "production census requires native parser mode");
    assert!(!forced_mode || args[1] != "native-nav", "forced lane has no native nav control");
    let selected: Vec<_> = lane["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect();
    let repo = if production { Some(repo_loader::load_repo(root).unwrap()) }
        else if forced_mode { None } else { Some(repo_loader::xread_load_selection(root, &selected).unwrap()) };
    let forced_files = if forced_mode { forced(lane) } else { BTreeMap::new() };
    let files = repo.as_ref().map(|r| &r.files).unwrap_or(&forced_files);
    let census = CMacroCensus::from_files(files);
    let inputs: Vec<_> = files.iter().map(|(path,p)| json!([path,hash(p.source.as_bytes()),p.language])).collect();
    let texts = repo_loader::c_census_input_texts(files);
    let text_inputs: Vec<_> = texts.iter().flat_map(|m| m.iter()).map(|(p,t)| json!([p,hash(t.as_bytes())])).collect();
    let census_identity = repo.as_ref().map(|r| r.manifest_hashes.clone()).unwrap_or_default();
    let scope_digest = hash(&serde_json::to_vec(&json!([inputs,text_inputs,census_identity,lane["census_rule"]])).unwrap());
    let mut owners = fs::File::create(out.join("owners.jsonl")).unwrap();
    let mut population = vec![];
    for f in lane["files"].as_array().unwrap().iter().filter(|_| args[1] == "observe") {
        let path = f["path"].as_str().unwrap();
        let parsed = files.get(path);
        if let Some(p) = parsed {
            assert_eq!((serde_json::to_value(p.language).unwrap(), hash(p.source.as_bytes())), (f["language"].clone(), f["sha256"].as_str().unwrap().to_owned()), "source/parser mismatch");
            population.extend(macro_population(p, &census));
        }
        let observed = parsed.map(|p| inventory(p,&census));
        let row = json!({"lane":name,"path":path,"sha256":f["sha256"],"language":f["language"],
            "grammar":lane["grammar"],"config":hash(&serde_json::to_vec(&f["config"]).unwrap()),
            "census_scope":lane["census_scope"],"census_digest":[scope_digest,census.digest()],
            "owner":observed.as_ref().map(|o| o.as_array().unwrap().iter().map(|o| o["owner"].clone()).collect::<Vec<_>>()),
            "owners":observed,
            "status":if parsed.is_some(){"parsed"}else{"unparsed: production loader skipped"},
            "route":"public-baseline; explicit census adapter; S1p manual route pending"});
        writeln!(owners,"{row}").unwrap();
    }
    let reasons = census.incomplete_reasons();
    let recognized = population.iter().filter(|p| p["status"]=="recognized").count();
    let poisoned = population.iter().filter(|p| p["status"]=="poisoned").count();
    write(out,"census.json",&json!({"scope":if production { json!("production-full-repository") } else { lane["census_scope"].clone() },"digest":census.digest(),"scope_digest":scope_digest,
        "files":files.len(),"inputs":inputs,"include_texts":text_inputs,"input_identity":census_identity,"incomplete":census.incomplete(),
        "reason_counts":reasons.counts,"first_reasons":reasons.first.iter().map(|r|
            json!({"kind":r.kind,"path":r.path,"line":r.line,"snippet":r.snippet})).collect::<Vec<_>>(),
        "prospective_first_initializer_calls":{"recognized":recognized,"poisoned":poisoned,"unknown":population.len()-recognized-poisoned},
        "loader_skips":repo.as_ref().map(|r| &r.skipped)}));
    write(out,"macro-population.json",&json!(population));
    if production { return; } // Full-load census control never builds navigation.
    if let Some(repo) = repo {
        let index = NavigationIndex::build(&repo);
        let mut edges = fs::File::create(out.join("edges.jsonl")).unwrap();
        for e in queries::dfg_edge_dump(index.cpg()) { writeln!(edges,"{}",serde_json::to_string(&e).unwrap()).unwrap(); }
        let mut stats = queries::call_stats(index.call_graph());
        stats["return_flow"] = serde_json::to_value(&index.cpg().return_flow_stats).unwrap();
        stats["dfg_labels"] = serde_json::to_value(&index.cpg().dfg_label_stats).unwrap();
        write(out,"call-stats.json",&stats);
    }
    write(out,"memory.json",&json!({"lane":name,"peak_rss_bytes":prism::process_usage::ru_maxrss_bytes(),"scope":"process lifetime; includes navigation"}));
}
fn loader_parity() {
    let args: Vec<_> = std::env::args().collect();
    let arg = |key| &args[args.iter().position(|a| a == key).unwrap()+1];
    let root = Path::new(arg("--root"));
    let paths: Vec<String> = serde_json::from_slice(&fs::read(arg("--paths")).unwrap()).unwrap();
    let snapshot = |repo: repo_loader::LoadedRepo| {
        let skipped: BTreeMap<_, _> = repo.skipped.iter().map(|s| (s.path.clone(), format!("{:?}", s.reason))).collect();
        let files: BTreeMap<_, _> = repo.files.iter().map(|(path, p)|
            (path.clone(), json!({"language":p.language,"sha256":hash(p.source.as_bytes())}))).collect();
        json!({"files":files, "file_hashes":repo.file_hashes,
               "skipped":skipped, "manifest_hashes":repo.manifest_hashes})
    };
    let production = snapshot(repo_loader::load_repo(root).unwrap());
    let selection = snapshot(repo_loader::xread_load_selection(root, &paths).unwrap());
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(arg("--out")).unwrap();
    writeln!(out, "{}", json!({"production":production,"selection":selection})).unwrap();
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("verify-hashes") {
        let path = &args[args.iter().position(|a| a == "--manifest").unwrap()+1];
        let manifest: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        verify_manifest_hashes(&manifest);
        let hashes: BTreeMap<_, _> = manifest["lanes"].as_array().unwrap().iter().map(|l| (l["lane"].as_str().unwrap(), &l["sha256"])).collect();
        println!("{}", json!(hashes));
    } else if args.get(1).map(String::as_str) == Some("loader-parity") {
        prism::build_pool::install(loader_parity);
    } else { prism::build_pool::install(observe); }
}
