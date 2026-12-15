//! Controller-only behavioral regressions; no Rust execution claimed by this fold.
use super::*;

fn assert_span_oracle(p: &ParsedFile) {
    let rows = inventory(p, &CMacroCensus::from_files(&BTreeMap::new()));
    assert_eq!(rows[0]["spans"], baseline_spans(p, p.tree.root_node(),
        &(1..=p.source.lines().count()+1).collect(),
        &CMacroCensus::from_files(&BTreeMap::new())));
    for (n, row) in producer_owners(p).into_iter().zip(rows.as_array().unwrap().iter().skip(1)) {
        // This is the file.rs DFG seam, not a byte-containment approximation.
        let (a, b) = p.node_line_range(&n);
        assert_eq!(row["spans"], baseline_spans(p, n, &(a..=b).collect(),
            &CMacroCensus::from_files(&BTreeMap::new())), "{} {:?}", p.path, n);
    }
}

#[test]
fn owner_span_ranges_nested_forms() {
    for (lang, source) in [
        (Language::Java, "class T { int f(){\n Object obj = new Object(){\n int m(int x){ int z=x; return z; }\n }; return 0; } }"),
        // Same-line ancestors remain admitted by DFG, even before the owner's bytes.
        (Language::Java, "class T { int f(){ Object obj=new Object(){ int m(){return 1;} }; return 0; } }"),
        (Language::Java, "class T { int f(){\n class Local { int m(){int z=1; return z;} }\n Runnable r=()->{int x=1;}; return 0; } }"),
        (Language::Cpp, "int f(){\n auto l=[](){int x=1;return x;};\n struct L {\n int m(){int z=1;return z;}\n } l2; return l(); }"),
        (Language::Cpp, "struct T { int x; T(int y) try : x(y) {int z=y;} catch(...) {x=0;} };"),
        (Language::C, "int f(){\n int g(){int x=1;return x;}\n return g();}"),
    ] {
        let p=ParsedFile::parse("nested", source, lang).unwrap();
        assert_span_oracle(&p);
    }
    let p=ParsedFile::parse("T.java", include_str!("../fixtures/dfg_xread/java/w50_anonymous_class_method_body.java"), Language::Java).unwrap();
    assert_span_oracle(&p);
    let rows=inventory(&p, &CMacroCensus::from_files(&BTreeMap::new()));
    let rows=rows.as_array().unwrap();
    let f=rows.iter().find(|r|r["owner"][3]=="f").unwrap();
    let m=rows.iter().find(|r|r["owner"][3]=="m").unwrap();
    assert!(f["spans"].as_array().unwrap().iter().any(|s|s["text"]=="return"));
    assert!(m["spans"].as_array().unwrap().iter().all(|s|s["start"].as_u64().unwrap()>=135));
}

fn observe_owner(source: &str, language: Language, name: &str, byte: usize) -> Value {
    prism::build_pool::install(|| {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "xread-owner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let p = ParsedFile::parse("owner", source, language).unwrap();
        let records = vec![
            json!({"path":"owner","owners":inventory(&p,&CMacroCensus::from_files(&BTreeMap::new()))}),
        ];
        let repo = repo_loader::xread_forced_repo(&root, BTreeMap::from([("owner".to_owned(), p)]));
        let index = NavigationIndex::build(&repo).with_modified_cpg_for_testing(|cpg| {
            use prism::{
                access_path::AccessPath,
                cpg::{FlowConfidence, VarAccess},
            };
            cpg.graph
                .retain_edges(|g, e| !matches!(g[e], CpgEdge::DataFlow(_)));
            let x = cpg.graph.add_node(CpgNode::Variable {
                path: AccessPath::simple("x"),
                file: "owner".into(),
                function: name.into(),
                function_start_line: 1,
                line: 1,
                access: VarAccess::Use,
                start_byte: byte,
                end_byte: byte + 1,
            });
            cpg.graph
                .add_edge(x, x, CpgEdge::DataFlow(FlowConfidence::Exact));
        });
        // Clean up even on a deliberately ambiguous endpoint.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            flows(&index, &repo.files, &records, &root, None);
            let rows: Vec<Value> = fs::read_to_string(root.join("owner-table.jsonl"))
                .unwrap()
                .lines()
                .map(|s| serde_json::from_str(s).unwrap())
                .collect();
            let edge: Value =
                serde_json::from_str(fs::read_to_string(root.join("flow.jsonl")).unwrap().trim())
                    .unwrap();
            rows[edge["owners"][0].as_u64().unwrap() as usize]["key"]["owner"].clone()
        }));
        fs::remove_dir_all(root).unwrap();
        result.unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

#[test]
fn template_and_disjoint_same_line_endpoint_owners() {
    let s = "template <int N> int get() { return N; }";
    assert_eq!(
        observe_owner(s, Language::Cpp, "get", s.rfind('N').unwrap())[0],
        "template_declaration"
    );
    for (language, s, name) in [
        (
            Language::C,
            "int f(){int x=1;return x;} int f(int x){return x;}",
            "f",
        ),
        (
            Language::Cpp,
            "int f(){int x=1;return x;} int f(int x){return x;}",
            "f",
        ),
        (
            Language::Java,
            "class T { int f(){int x=1;return x;} int f(int x){return x;} }",
            "f",
        ),
    ] {
        let byte = s.rfind('x').unwrap();
        let owner = observe_owner(s, language, name, byte);
        assert!(owner[1].as_u64().unwrap() as usize <= byte);
        assert!(owner[1].as_u64().unwrap() as usize > s.find("return x").unwrap());
    }
    let s = "class T { int f(){ class Local { int g(){int x=1;return x;} } return 0;} }";
    assert_eq!(
        observe_owner(s, Language::Java, "g", s.rfind('x').unwrap())[3],
        "g"
    );
}

#[test]
fn overlapping_same_name_owner_refuses() {
    let s = "class T { int f(){ class Local { int f(){int x=1;return x;} } return 0;} }";
    assert!(std::panic::catch_unwind(|| observe_owner(
        s,
        Language::Java,
        "f",
        s.rfind('x').unwrap()
    ))
    .is_err());
}

#[test]
fn java_owner_forms_and_empty_spans_match_producer() {
    let s="class T { static { int x=1; } { int y=2; } T(){} void f(){ Runnable r=()->{}; Object o=new Object(){ void g(){} }; } }";
    let p = ParsedFile::parse("T.java", s, Language::Java).unwrap();
    let rows = inventory(&p, &CMacroCensus::from_files(&BTreeMap::new()));
    let names: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .map(|o| o["owner"][3].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["T", "f", "g"]);
    assert!(rows
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .any(|o| o["spans"] == json!([])));
    let p = ParsedFile::parse("t.cpp", "template<class T> struct Box {};", Language::Cpp).unwrap();
    assert_eq!(
        inventory(&p, &CMacroCensus::from_files(&BTreeMap::new()))
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn byte_binding_requires_unique_positive_range() {
    let candidates = [(1, 0, 5), (2, 5, 10)];
    assert_eq!(endpoint_owner(&candidates, (5, 6)), 2);
    for bytes in [(5, 5), (4, 6), (10, 11)] {
        assert!(std::panic::catch_unwind(|| endpoint_owner(&candidates, bytes)).is_err());
    }
    assert!(
        std::panic::catch_unwind(|| endpoint_owner(&[(1, 0, 10), (2, 0, 10)], (1, 2))).is_err()
    );
}

#[test]
fn all_l2_fixture_owner_and_flow_preflight() {
    prism::build_pool::install(|| {
        let fixture = Path::new(file!())
            .parent()
            .unwrap()
            .join("../fixtures/dfg_xread");
        let root = std::env::temp_dir().join(format!("xread-l2-preflight-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut failures = vec![];
        let mut count = 0;
        for (dir, language) in [
            ("c", Language::C),
            ("cpp", Language::Cpp),
            ("java", Language::Java),
        ] {
            let mut paths: Vec<_> = fs::read_dir(fixture.join(dir))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_file())
                .collect();
            paths.sort();
            for path in paths {
                count += 1;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let file = path.file_name().unwrap().to_str().unwrap();
                    assert_eq!(Language::from_path(file), Some(language));
                    let p = ParsedFile::parse(file, &fs::read_to_string(&path).unwrap(), language)
                        .unwrap();
                    let passes = p
                        .all_functions()
                        .into_iter()
                        .filter(|n| p.dfg_owner_name(n).is_some())
                        .count();
                    let owners = inventory(&p, &CMacroCensus::from_files(&BTreeMap::new()));
                    assert_eq!(owners.as_array().unwrap().len(), passes + 1);
                    assert_span_oracle(&p);
                    let records = vec![json!({"path":file,"owners":owners})];
                    let repo = repo_loader::xread_forced_repo(
                        &root,
                        BTreeMap::from([(file.to_owned(), p)]),
                    );
                    flows(
                        &NavigationIndex::build(&repo),
                        &repo.files,
                        &records,
                        &root,
                        None,
                    );
                }));
                if result.is_err() {
                    failures.push(path);
                }
            }
        }
        fs::remove_dir_all(root).unwrap();
        assert_eq!(count, 134);
        assert!(failures.is_empty(), "all refused fixtures: {failures:?}");
    });
}
