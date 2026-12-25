use super::{CodePropertyGraph, CpgEdge, CpgNode, ReturnFlowMode, VarAccess};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use petgraph::visit::EdgeRef;
use std::collections::BTreeMap;

#[test]
fn later_argument_call_identity_and_line_projection_survive_cache() {
    let path = "app.py";
    let source = "def g(q, p):\n    print(p)\ndef run():\n    x = 7\n    g(x, 0); g(0, x)\n";
    let mut sources = BTreeMap::from([
        (path.into(), source.into()),
        ("extra.py".into(), "n = 1\n".into()),
    ]);
    let parse = |sources: &BTreeMap<String, String>| {
        sources
            .iter()
            .map(|(name, text)| {
                (
                    name.clone(),
                    ParsedFile::parse(name, text, Language::Python).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let inspect = |cpg: &CodePropertyGraph, files: &BTreeMap<_, _>| {
        let later: Vec<_> = cpg
            .node_indices()
            .filter(|&node| cpg.is_later_argument_read(node))
            .collect();
        let &[actual] = later.as_slice() else {
            panic!("expected a single later argument")
        };
        assert!(!cpg.nodes_at(path, 5).contains(&actual));
        let location = cpg.to_var_location(actual).unwrap();
        assert_ne!(cpg.var_node_for_location(&location), Some(actual));
        let edge = cpg
            .graph
            .edges(actual)
            .find(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .unwrap();
        let formal = edge.target();
        assert!(
            matches!(cpg.node(formal), CpgNode::Variable { access: VarAccess::Def, path, .. } if path.base == "p")
        );
        let view = AstOrderView::new(cpg, files);
        let site = cpg
            .ledger_site(actual, formal, super::Relation::CallDescent, Some(&view))
            .unwrap();
        assert_eq!(site.location.start_byte, source.find("g(0, x)").unwrap());
        assert_eq!(site.location.slot, Some(1));
        let seed = cpg.all_defs_of(path, "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&seed).unwrap();
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        assert!(trace.frontier().contains(&formal));
        let formal_loc = cpg.to_var_location(formal).unwrap();
        let (upstream, seeds) = cpg.dfg_backward_reachable_bounded(&formal_loc);
        assert!(upstream.contains(&location));
        assert!(seeds.contains(&seed));
        assert!(!seeds.contains(&location));
        cpg.edge_dump()
    };
    let dir = tempfile::tempdir().unwrap();
    let files = parse(&sources);
    let cold = CodePropertyGraph::build(&files);
    let expected = inspect(&cold, &files);
    let hashes = compute_file_hashes(&sources);
    save_cache(&cold, &hashes, false, dir.path()).unwrap();
    let CacheResult::Hit(warm) = load_cache(&hashes, false, dir.path()) else {
        panic!("expected full hit")
    };
    assert_eq!(inspect(&warm, &files), expected);

    sources.insert("extra.py".into(), "n = 22\n".into());
    let files = parse(&sources);
    let hashes = compute_file_hashes(&sources);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, dir.path())
    else {
        panic!("expected partial hit")
    };
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    assert_eq!(
        inspect(&partial, &files),
        inspect(&CodePropertyGraph::build(&files), &files)
    );
}

#[test]
fn go_formal_on_an_earlier_row_feeds_both_arguments() {
    let path = "app.go";
    for call in ["g(x, x)", "g(x,\n        x)"] {
        let source = format!(
            "package p\nfunc g(q, p int) {{\n    println(q, p)\n}}\nfunc run(x int) {{\n    {call}\n}}\n"
        );
        let parsed = ParsedFile::parse(path, &source, Language::Go).unwrap();
        let files = BTreeMap::from([(path.into(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let source = cpg.all_defs_of(path, "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&source).unwrap();
        let view = AstOrderView::new(&cpg, &files);
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        for name in ["q", "p"] {
            let formal = cpg.all_defs_of(path, name).into_iter().next().unwrap();
            assert!(
                trace
                    .frontier()
                    .contains(&cpg.var_node_for_location(&formal).unwrap()),
                "{call}: {name}"
            );
        }
    }
}

#[test]
fn constructor_binding_keeps_the_physical_keyword_slot_and_file() {
    let path = "app.py";
    let source = "class Box:\n    def __init__(self, q, p):\n        self.value = q\ndef run(x):\n    Box(p=x, q=x)\n";
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let files = BTreeMap::from([(path.into(), parsed)]);
    let cpg = CodePropertyGraph::build(&files);
    let later = cpg
        .node_indices()
        .find(|&node| cpg.is_later_argument_read(node))
        .unwrap();
    let (_, site) = cpg
        .call_graph
        .python_constructors
        .incoming()
        .next()
        .unwrap();
    let formal = cpg
        .graph
        .edges(later)
        .find(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .unwrap()
        .target();
    let view = AstOrderView::new(&cpg, &files);
    let crossing = cpg
        .ledger_site(later, formal, super::Relation::CallDescent, Some(&view))
        .unwrap();
    assert_eq!(crossing.location.slot, Some(1));
    let mut actual = cpg.to_var_location(later).unwrap();
    assert!(cpg.python_constructor_argument_bound(site, &actual));
    actual.file = "other.py".into();
    assert!(!cpg.python_constructor_argument_bound(site, &actual));
}
