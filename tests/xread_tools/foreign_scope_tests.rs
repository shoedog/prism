//! Controller-run tests: foreign ambiguity must never enter the target binder.
use super::*;

#[test]
fn foreign_same_key_owners_excluded_cross_family_edges_refused() {
    prism::build_pool::install(|| {
        for target in [Language::C, Language::Java] {
            for cross in [false, true] {
                let root = std::env::temp_dir().join(format!("xread-foreign-{}-{target:?}-{cross}", std::process::id()));
                fs::create_dir(&root).unwrap();
                let source = if target == Language::C { "int run(int x){return x;}" }
                    else { "class T { int run(int x){return x;} }" };
                let p = ParsedFile::parse("target", source, target).unwrap();
                // Two valid JS declarations share (path, name, start line), the
                // unsupported foreign binding that formerly reached endpoint_owner.
                let foreign = ParsedFile::parse("foreign.js",
                    "function f(x){return x;} function f(y){return y;}", Language::JavaScript).unwrap();
                assert_eq!(producer_owners(&foreign).iter().filter(|n|
                    foreign.dfg_owner_name(n).as_deref() == Some("f") && n.start_position().row == 0).count(), 2);
                let records = vec![json!({"path":"target", "owners":inventory(&p,
                    &CMacroCensus::from_files(&BTreeMap::new()))})];
                // Deliberately no foreign inventory: exclusion precedes binding.
                let repo = repo_loader::xread_forced_repo(&root,
                    BTreeMap::from([("target".into(), p), ("foreign.js".into(), foreign)]));
                let index = NavigationIndex::build(&repo).with_modified_cpg_for_testing(|cpg| {
                    use prism::{access_path::AccessPath, cpg::{FlowConfidence, VarAccess}};
                    cpg.graph.retain_edges(|g,e| !matches!(g[e], CpgEdge::DataFlow(_)));
                    let variable = |file: &str, name: &str, byte| CpgNode::Variable {
                        path:AccessPath::simple("x"), file:file.into(), function:name.into(),
                        function_start_line:1, line:1, access:VarAccess::Use,
                        start_byte:byte, end_byte:byte, // Foreign zero-width ambiguity.
                    };
                    let f = cpg.graph.add_node(variable("foreign.js", "f", 10));
                    let t = cpg.graph.add_node(variable("target", "run", source.find('x').unwrap()));
                    cpg.graph.add_edge(f,f,CpgEdge::DataFlow(FlowConfidence::Exact));
                    cpg.graph.add_edge(f,f,CpgEdge::DataFlow(FlowConfidence::Exact));
                    cpg.graph.add_edge(t,t,CpgEdge::DataFlow(FlowConfidence::Exact));
                    if cross {
                        cpg.graph.add_edge(t,f,CpgEdge::DataFlow(FlowConfidence::Exact));
                        cpg.graph.add_edge(f,t,CpgEdge::DataFlow(FlowConfidence::Exact));
                    }
                });
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
                    scoped_flows(&index, &repo.files, &records, &root, None, &[target])));
                assert_eq!(result.is_err(), cross);
                let summary: Value = serde_json::from_slice(&fs::read(root.join("observer-scope.json")).unwrap()).unwrap();
                assert_eq!(summary["dataflow"]["foreign_only"], 2);
                assert_eq!(summary["dataflow"]["cross_family"], if cross {2} else {0});
                assert_eq!(fs::read_to_string(root.join("scope-edges.jsonl")).unwrap().lines().count(), if cross {2} else {0});
                if !cross {
                    let table = fs::read_to_string(root.join("owner-table.jsonl")).unwrap();
                    assert!(!table.contains("foreign.js"));
                    assert_eq!(fs::read_to_string(root.join("flow.jsonl")).unwrap().lines().count(), 1);
                }
                fs::remove_dir_all(root).unwrap();
            }
        }
    });
}

#[test]
fn raw_cpg_call_without_dataflow_is_refused() {
    prism::build_pool::install(|| {
        let root = std::env::temp_dir().join(format!("xread-cpg-call-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let p = ParsedFile::parse("target.c", "int run(){return 1;}", Language::C).unwrap();
        let repo = repo_loader::xread_forced_repo(&root, BTreeMap::from([
            ("target.c".into(), p),
            ("foreign.py".into(), ParsedFile::parse("foreign.py", "def f():\n return 1\n", Language::Python).unwrap()),
        ]));
        let index = NavigationIndex::build(&repo).with_modified_cpg_for_testing(|cpg| {
            cpg.graph.retain_edges(|g,e| !matches!(g[e], CpgEdge::DataFlow(_) | CpgEdge::Call(_)));
            let node = |file: &str| CpgNode::Function {file:file.into(), name:"f".into(), start_line:1, end_line:2,
                start_byte:0, end_byte:20};
            let t = cpg.graph.add_node(node("target.c"));
            let f = cpg.graph.add_node(node("foreign.py"));
            cpg.graph.add_edge(t,f,CpgEdge::Call(prism::resolution::ResolutionConfidence::Exact));
            cpg.graph.add_edge(f,t,CpgEdge::Call(prism::resolution::ResolutionConfidence::Exact));
            cpg.graph.add_edge(f,f,CpgEdge::Call(prism::resolution::ResolutionConfidence::Exact));
        });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
            scoped_flows(&index, &repo.files, &[], &root, None, &[Language::C])));
        assert!(result.is_err());
        let summary: Value = serde_json::from_slice(&fs::read(root.join("observer-scope.json")).unwrap()).unwrap();
        assert_eq!(summary["cpg_calls"]["cross_family"], 2);
        assert_eq!(summary["cpg_calls"]["foreign_only"], 1);
        assert_eq!(summary["dataflow"]["cross_family"], 0);
        fs::remove_dir_all(root).unwrap();
    });
}

#[test]
// Controller correction: prism's language-family admission (CLAUDE.md, `retain_family`) drops
// cross-family call targets, so a real C<->Python call never resolves; the refusal path is covered by
// the injected-edge tests above. This pins that production resolution yields no cross-family call.
fn production_family_admission_yields_no_cross_family_call() {
    prism::build_pool::install(|| {
        for reverse in [false, true] {
            let root = std::env::temp_dir().join(format!("xread-foreign-call-{}-{reverse}", std::process::id()));
            fs::create_dir(&root).unwrap();
            let (c, py) = if reverse {
                ("int c_target(){return 1;}", "def run():\n return c_target()\n")
            } else { ("int run(){return py_target();}", "def py_target():\n return 1\n") };
            let p = ParsedFile::parse("target.c", c, Language::C).unwrap();
            let records = vec![json!({"path":"target.c", "owners":inventory(&p,
                &CMacroCensus::from_files(&BTreeMap::new()))})];
            let repo = repo_loader::xread_forced_repo(&root, BTreeMap::from([
                ("target.c".into(), p),
                ("foreign.py".into(), ParsedFile::parse("foreign.py", py, Language::Python).unwrap()),
            ]));
            let index = NavigationIndex::build(&repo).with_modified_cpg_for_testing(|cpg|
                cpg.graph.retain_edges(|g,e| !matches!(g[e], CpgEdge::DataFlow(_))));
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
                scoped_flows(&index, &repo.files, &records, &root, None, &[Language::C])));
            assert!(result.is_ok());
            let summary: Value = serde_json::from_slice(&fs::read(root.join("observer-scope.json")).unwrap()).unwrap();
            assert_eq!(summary["calls"]["cross_family"], 0);
            fs::remove_dir_all(root).unwrap();
        }
    });
}
