//! Repository-census observation adapter, shared byte-for-byte by all three builds.
use prism::{ast::ParsedFile, languages::Language, repo_loader, navigation::{NavigationIndex, queries}};
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Write, path::Path};
use tree_sitter::Node;
mod layer_observer;
#[cfg(test)]
mod family_scope_tests;

fn hash(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn manifest_hash(lane: &Value) -> String {
    let mut body = lane.clone();
    body.as_object_mut().unwrap().remove("sha256");
    json_hash(&body)
}
fn json_hash(body: &Value) -> String {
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
fn baseline_spans(p: &ParsedFile, n: Node, lines: &BTreeSet<usize>, census: &CMacroCensus) -> Value {
    json!(p.observe_assignment_lvalue_spans(&n, lines, prism::ast::AssignmentSpanRoute::Query, census)
        .into_iter().map(|c| c.span).enumerate().map(|(i,s)|
        json!({"ordinal":i,"start":s.start_byte,"end":s.end_byte,"line":s.line,
               "path":s.path.to_string(),"text":&p.source[s.start_byte..s.end_byte]})).collect::<Vec<_>>())
}
fn inventory(p: &ParsedFile, census: &CMacroCensus) -> Value {
    let nodes = std::iter::once(p.tree.root_node()).chain(layer_observer::producer_owners(p));
    json!(nodes.enumerate().map(|(i,n)| {
        // Same source of truth as file.rs and the arm: the DFG pass's node lines
        // and unfiltered explicit-census Query contribution multiset.
        let (a,b) = if i==0 {(1,p.source.lines().count()+1)} else {p.node_line_range(&n)};
        let lines = (a..=b).collect();
        json!({"owner":[n.kind(),n.start_byte(),n.end_byte(),
        if i==0 {None} else {p.dfg_owner_name(&n)}],"root":i==0,
        "spans":baseline_spans(p,n,&lines,census)})}).collect::<Vec<_>>())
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
    out.sort_by_cached_key(Value::to_string);
    out
}
fn family_manifest_hashes(hashes: &BTreeMap<String,String>, family: &[Language]) -> BTreeMap<String,String> {
    // Manifest consumers are Rust/Go/JS and C census; Java has no manifest inputs.
    hashes.iter().filter(|(k,_)| family.contains(&Language::C) && k.starts_with("c-census:"))
        .map(|(k,v)|(k.clone(),v.clone())).collect()
}
fn scope_inputs(repo: &repo_loader::LoadedRepo, family: &[Language], lane: &Value, census: &CMacroCensus) -> Value {
    let inputs: Vec<_>=repo.files.iter().filter(|(_,p)|family.contains(&p.language))
        .map(|(path,p)|json!([path,hash(p.source.as_bytes()),p.language])).collect();
    let c_family=family.contains(&Language::C);
    let texts=if c_family {repo_loader::c_census_input_texts(&repo.files)} else {None};
    let texts: Vec<_>=texts.iter().flat_map(|m|m.iter()).map(|(p,t)|json!([p,hash(t.as_bytes())])).collect();
    let manifests=family_manifest_hashes(&repo.manifest_hashes,family);
    let excluded: Vec<_>=repo.manifest_hashes.keys().filter(|k|!manifests.contains_key(*k)).collect();
    let scope=hash(&serde_json::to_vec(&json!([inputs,texts,manifests,lane["census_rule"]])).unwrap());
    let macros=if c_family {census.digest()} else {CMacroCensus::from_files(&BTreeMap::new()).digest()};
    json!({"census_digest":[scope,macros],"include_texts":texts,
        "manifest_hashes":repo.manifest_hashes,"excluded_manifest_entries":excluded})
}
/// Owner decision 2026-11-22 (#818 S2, option 1): purged configuration outputs that cannot be
/// regenerated byte-identically and that no oracle reads. Each is skipped only at its exact frame hash.
/// Pinned to tests/xread_tools/s2/config_purge_allowance.json by test_s2.py.
const CONFIG_PURGE_ALLOWANCE: &[(&str, &str)] = &[
    ("/private/tmp/xread-s0c/config/cpython/Makefile", "d0d4250a1e56eb13f1c922aa484b8fc8b97e014300840f4ed6c24c307285498f"),
    ("/private/tmp/xread-s0c/config/cpython/Makefile.pre", "6e745e0c23546f7c78a0e76d9613bef68939e1f40c46b09d5c98af1e86b618b6"),
    ("/private/tmp/xread-s0c/config/cpython/config.log", "2fba49df0eb2d872ed91d9af9e6995e146200929d2fbc643550145c230a6ed32"),
    ("/private/tmp/xread-s0c/config/cpython/config.status", "c201a65504a2fd14b00047cbd29fb5cbfc775bee001d1a7e610c1e75d6a4d980"),
    ("/private/tmp/xread-s0c/config/cpython/receipt.json", "d2497359e9504cf3bbbd168bc8ac30240fb71469efb263a360580fa5809aefc6"),
    ("/private/tmp/xread-s0c/config/googletest/receipt.json", "5e3f7e967f7a28d0302555f193485f5162ccd12586d013adad40d3880167b806"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeCache.txt", "2e60d2a38084f4bd9ee455bd4f7803d71c77cbd266f876b482d8927869604695"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/4.4.5/CMakeCCompiler.cmake", "d41991a8bc686b2c2fb2459829ca7a89a0c0bd83fc3f40d7318d7a8ce65dd168"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/4.4.5/CMakeCXXCompiler.cmake", "6b36a11d98d1124c37308666d0ceeae21a4db214e366db0e766905192d3dfa3e"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/4.4.5/CMakeDetermineCompilerABI_C.bin", "6ed0fc0e2af8335a6b6f0b1f4b8e3c09fa3203e5b1168a08576cb7db8016a75f"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/4.4.5/CMakeDetermineCompilerABI_CXX.bin", "4100f2736df025a75f5409ecdece242bd121ed04c07edc3192b7a6a985e41458"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/CMakeConfigureLog.yaml", "9f3cd447d270086986159e24dffb9d0495fca82a09c19cfd2567e606059d5623"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/Makefile.cmake", "5b7e35c1a413dcb1d55db8531774e361325e2138d98dcaff72f9288acfd39cfc"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/Makefile2", "f4ee224103c86aa99b1c6e58ab31802727579741a4dcf6eaa92be47657c7b52a"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/leveldb.dir/build.make", "6794b30f2dc4f44477f611c217963a235e69b4b0293ee1e10d50a41cf59f69d1"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/leveldb.dir/flags.make", "a4c79e63de44d0f926777cc49c016817f30cd1c82ab5292b7d4499c89e1e95a3"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/leveldbutil.dir/build.make", "cb18bd6923b49f75b302c71d6aa9b35a5e18421a0d42225c78b5f9e227c9bd10"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/leveldbutil.dir/flags.make", "6afa17ffdc1cc93b15fe4637232141f2193f8f17a721da08baf2b9091f99e137"),
    ("/private/tmp/xread-s0c/config/leveldb/CMakeFiles/leveldbutil.dir/link.txt", "885e483fa2c0b0042b2cbec38167ec7a928b10ad6f3f00da73d81e082c122c22"),
    ("/private/tmp/xread-s0c/config/leveldb/Makefile", "06b7383f8fcc4d3aaefff577a0e54d8e191c2fbece5e969d76b00432b871976d"),
    ("/private/tmp/xread-s0c/config/leveldb/receipt.json", "19c19c8ee3fe51fb84057248378bbac3943176065d746d27ffff5abf7e4b316a"),
    ("/private/tmp/xread-s0c/config/redis/receipt.json", "adf82001cad3de099298599ca5004685074e6fa9d46c58bae51f94c4ab786603"),
];
fn purge_allowed(path: &str, expected: &str) -> bool { CONFIG_PURGE_ALLOWANCE.iter().any(|(p, h)| *p == path && *h == expected) }
fn driver_hash() -> String {
    hash(concat!(include_str!("corpus_driver.rs"),include_str!("layer_observer.rs"),include_str!("selective_loader.rs"),include_str!("observation_contract.json")).as_bytes())
}
fn observe() {
    let probe=std::env::args().nth(1).as_deref()==Some("timing-probe");
    let mut phase=std::time::Instant::now();
    let mut timing=|name: &str| {
        if probe || std::env::var_os("XREAD_TIMING").is_some() { eprintln!("xread-phase {name} {:.3}s",phase.elapsed().as_secs_f64()); }
        phase=std::time::Instant::now();
    };
    let args: Vec<_> = std::env::args().collect();
    assert!(["observe", "whole-observe", "mixed-observe", "family-census", "family-observe", "fixture-observe", "timing-probe", "native-nav", "production-census"].contains(&args[1].as_str()));
    let family_only = args[1] == "family-observe";
    let whole = ["whole-observe", "mixed-observe", "family-census", "family-observe", "fixture-observe", "timing-probe"].contains(&args[1].as_str());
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
            if purge_allowed(path, expected.as_str().unwrap()) { continue; }
            assert_eq!(hash(&fs::read(path).unwrap()), expected.as_str().unwrap(), "configuration hash");
        }}
    }
    let out_arg = arg("--out");
    let out = Path::new(&out_arg);
    fs::create_dir(out).expect("refusing existing output");
    write(out,"observer-build.json",&json!({"schema":1,"build":env!("XREAD_OBSERVER_BUILD_ID"),
        "driver":driver_hash(),"contract":hash(include_bytes!("observation_contract.json"))}));
    let forced_mode = lane["forced"]==true;
    assert!(!family_only || !forced_mode, "forced lane keeps forced-selection scope");
    assert!(!production || !forced_mode, "production census requires native parser mode");
    assert!(!forced_mode || args[1] != "native-nav", "forced lane has no native nav control");
    let selected: Vec<_> = lane["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect();
    let languages: BTreeSet<String> = lane["files"].as_array().unwrap().iter().map(|f| f["language"].as_str().unwrap().to_owned()).collect();
    let family = if languages.iter().all(|l| l=="C" || l=="Cpp") {vec![Language::C,Language::Cpp]}
        else if languages.iter().all(|l| l=="Java") {vec![Language::Java]} else {vec![]};
    assert!(!family_only || !family.is_empty(), "unsupported/empty native family");
    let scoped = whole && !forced_mode && !family.is_empty();
    assert!(!["family-census","mixed-observe"].contains(&args[1].as_str()) || scoped,"native family required");
    let (scope_repo, family_inventory) = if scoped {
        let (r,i)=if args[1]=="mixed-observe" {
            let foreign: Vec<String>=serde_json::from_slice(&fs::read(arg("--foreign-files")).unwrap()).unwrap();
            repo_loader::xread_load_mixed_scope(root,&family,Some(&foreign)).unwrap()
        } else {repo_loader::xread_load_family_scope(root,&family,family_only).unwrap()};
        (Some(r),i.into_iter().map(|(p,h,l)|json!({"path":p,"sha256":h,"language":l})).collect::<Vec<_>>())
    } else {(None,vec![])};
    let repo = if forced_mode && whole { Some(repo_loader::xread_forced_repo(root, forced(lane))) }
        else if scoped {scope_repo}
        else if production || whole { Some(repo_loader::load_repo(root).unwrap()) }
        else if forced_mode { None } else { Some(repo_loader::xread_load_selection(root, &selected).unwrap()) };
    let forced_files = if forced_mode && repo.is_none() { forced(lane) } else { BTreeMap::new() };
    let files = repo.as_ref().map(|r| &r.files).unwrap_or(&forced_files);
    timing("load");
    if args[1]=="family-census" {
        let mut result=repo_loader::xread_name_collisions(files,&family);
        result["parsed_files"]=json!(files.iter().map(|(path,p)|json!({"path":path,"language":p.language,"sha256":hash(p.source.as_bytes())})).collect::<Vec<_>>());
        let loaded=repo.as_ref().unwrap();
        let full_inputs=scope_inputs(loaded,&family,lane,&CMacroCensus::from_files(&loaded.files));
        drop(repo); // Release all foreign ASTs before the second parse-only load.
        let (family_repo,_)=repo_loader::xread_load_family_scope(root,&family,true).unwrap();
        result["schema"]=json!(1);result["lane"]=json!(name);result["frame"]=lane["sha256"].clone();
        result["driver"]=json!(driver_hash());result["family"]=json!(family);
        result["family_inventory"]=json!(json_hash(&json!(family_inventory)));
        result["full_inputs"]=full_inputs;result["family_inputs"]=scope_inputs(&family_repo,&family,lane,&CMacroCensus::from_files(&family_repo.files));
        result["foreign_scope_inputs"]=json!("C/Cpp/Java: name pools; family-reachable manifest snapshot");
        write(out,"scope-census.json",&result);
        write(out,"memory.json",&json!({"peak_rss_bytes":prism::process_usage::ru_maxrss_bytes(),"scope":"parse-only; no navigation/CPG"}));
        return;
    }
    let census = CMacroCensus::from_files(files);
    // Scoped owner keys and the parse-only census must use the same reachable
    // projection; raw metadata remains in census.json for diagnostics.
    let family_inputs=if scoped {Some(scope_inputs(repo.as_ref().unwrap(),&family,lane,&census))} else {None};
    let census_digest = family_inputs.as_ref().map(|i|i["census_digest"][1].as_str().unwrap().to_owned()).unwrap_or_else(||census.digest());
    let inputs: Vec<_> = files.iter().map(|(path,p)| json!([path,hash(p.source.as_bytes()),p.language])).collect();
    let texts = repo_loader::c_census_input_texts(files);
    let text_inputs: Vec<_> = texts.iter().flat_map(|m| m.iter()).map(|(p,t)| json!([p,hash(t.as_bytes())])).collect();
    let census_identity = repo.as_ref().map(|r| r.manifest_hashes.clone()).unwrap_or_default();
    // Exclude unrelated parsed-language metadata from target owner keys; census facts
    // still come from the production gather, not this observation identity inventory.
    let identity_inputs: Vec<_> = inputs.iter().filter(|i| !scoped || family.iter().any(|l| serde_json::to_value(l).unwrap()==i[2])).cloned().collect();
    let scope_digest = family_inputs.as_ref().map(|i|i["census_digest"][0].as_str().unwrap().to_owned())
        .unwrap_or_else(||hash(&serde_json::to_vec(&json!([identity_inputs,text_inputs,census_identity,lane["census_rule"]])).unwrap()));
    timing("census");
    let mut exact_time=std::time::Duration::ZERO;let mut inventory_time=std::time::Duration::ZERO;let mut macro_time=std::time::Duration::ZERO;
    let mut owners = fs::File::create(out.join("owners.jsonl")).unwrap();
    let mut records = vec![];
    let mut exact = vec![];
    let mut family_exact = vec![];
    let mut population = vec![];
    let mut selection = lane["files"].as_array().unwrap().clone();
    let selected_set: BTreeSet<_>=selected.iter().collect();
    if scoped {for f in &family_inventory {if !selected_set.contains(&f["path"].as_str().unwrap().to_owned()) && !files.contains_key(f["path"].as_str().unwrap()) {
        let mut row=f.clone();row["config"]=json!({"scope":"production-loaded outside frozen selection"});selection.push(row);
    }}}
    if whole { for (path,p) in files { if !selected_set.contains(path) {
        selection.push(json!({"path":path,"sha256":hash(p.source.as_bytes()),"language":p.language,"config":{"scope":"production-loaded outside frozen selection"}}));
    }}}
    for f in selection.iter().filter(|_| args[1] == "observe" || whole) {
        let path = f["path"].as_str().unwrap();
        // Foreign files remain graph inputs for the reduced identity control,
        // but their unsupported owner inventories and calls are never exported.
        if scoped && !family.iter().any(|l|serde_json::to_value(l).unwrap()==f["language"]) {continue;}
        let parsed = files.get(path);
        if let Some(p) = parsed {
            assert_eq!((serde_json::to_value(p.language).unwrap(), hash(p.source.as_bytes())), (f["language"].clone(), f["sha256"].as_str().unwrap().to_owned()), "source/parser mismatch");
            let start=std::time::Instant::now();population.extend(macro_population(p, &census));macro_time+=start.elapsed();
            let start=std::time::Instant::now();let calls=layer_observer::exact(p);
            if family.contains(&p.language) {family_exact.extend(calls.iter().cloned());}
            exact.extend(calls);exact_time+=start.elapsed();
        }
        let start=std::time::Instant::now();let observed = parsed.map(|p| inventory(p,&census));inventory_time+=start.elapsed();
        let row = json!({"lane":name,"path":path,"sha256":f["sha256"],"language":f["language"],
            "grammar":lane["grammar"],"config":hash(&serde_json::to_vec(&f["config"]).unwrap()),
            "census_scope":if whole && !forced_mode {json!("production-full-repository")} else {lane["census_scope"].clone()},"census_digest":[scope_digest,census_digest.clone()],
            "owner":observed.as_ref().map(|o| o.as_array().unwrap().iter().map(|o| o["owner"].clone()).collect::<Vec<_>>()),
            "owners":observed,
            "status":if parsed.is_some(){"parsed"}else{"unparsed: production loader skipped"},
            "route":"public-baseline; explicit census adapter; S1p manual route pending"});
        writeln!(owners,"{row}").unwrap();
        records.push(row);
    }
    write(out,"exact-calls.json",&json!(exact));
    if scoped {
        write(out,"family-exact-calls.json",&json!(family_exact));
        let mut dest=fs::File::create(out.join("family-files.jsonl")).unwrap();
        for row in &family_inventory {writeln!(dest,"{row}").unwrap();}
    }
    write(out,"run.json",&json!({"driver":driver_hash(),
        "family":family,"family_inventory":json_hash(&json!(family_inventory)),
        "scope":if probe {"diagnostic-timing-probe"} else if args[1]=="fixture-observe" {"l2-fixture"} else if !whole {"per-file/selection"} else if forced_mode {"forced-selection"} else if family_only {"whole-family"} else if args[1]=="mixed-observe" {"reduced-mixed-repository"} else {"whole-repository"},"lane":name,"forced":forced_mode,"frame":lane["sha256"]}));
    let reasons = census.incomplete_reasons();
    let recognized = population.iter().filter(|p| p["status"]=="recognized").count();
    let poisoned = population.iter().filter(|p| p["status"]=="poisoned").count();
    write(out,"census.json",&json!({"scope":if production || (whole && !forced_mode) { json!("production-full-repository") } else { lane["census_scope"].clone() },"digest":census_digest.clone(),"scope_digest":scope_digest,
        "files":files.len(),"inputs":inputs,"include_texts":text_inputs,"input_identity":census_identity,"incomplete":census.incomplete(),
        "reason_counts":reasons.counts,"first_reasons":reasons.first.iter().map(|r|
            json!({"kind":r.kind,"path":r.path,"line":r.line,"snippet":r.snippet})).collect::<Vec<_>>(),
        "prospective_first_initializer_calls":{"recognized":recognized,"poisoned":poisoned,"unknown":population.len()-recognized-poisoned},
        "loader_skips":repo.as_ref().map(|r| &r.skipped)}));
    write(out,"macro-population.json",&json!(population));
    timing("observations");
    if probe || std::env::var_os("XREAD_TIMING").is_some() { eprintln!("xread-observers exact={:.3}s inventory={:.3}s macro={:.3}s",exact_time.as_secs_f64(),inventory_time.as_secs_f64(),macro_time.as_secs_f64()); }
    if production { return; } // Full-load census control never builds navigation.
    if let Some(repo) = repo {
        let index = NavigationIndex::build(&repo);
        timing("navigation");
        if whole { layer_observer::scoped_flows(&index,&repo.files,&records,out,if probe {Some(10000)} else {None},if scoped {&family} else {&[]}); }
        timing(if probe {"flows-first-10000"} else {"flows"});
        if probe { write(out,"memory.json",&json!({"peak_rss_bytes":prism::process_usage::ru_maxrss_bytes(),"scope":"diagnostic-timing-probe"}));return; }
        let mut edges = fs::File::create(out.join("edges.jsonl")).unwrap();
        for e in queries::dfg_edge_dump(index.cpg()) {
            // scoped_flows already recorded and refused cross-family edges.
            if scoped && (!family.contains(&repo.files[&e.from.file].language) ||
                !family.contains(&repo.files[&e.to.file].language)) {continue;}
            writeln!(edges,"{}",serde_json::to_string(&e).unwrap()).unwrap();
        }
        let mut stats = queries::call_stats(index.call_graph());
        stats["return_flow"] = serde_json::to_value(&index.cpg().return_flow_stats).unwrap();
        stats["dfg_labels"] = serde_json::to_value(&index.cpg().dfg_label_stats).unwrap();
        write(out,"call-stats.json",&stats);
    }
    timing("edge-dump/stats");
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
