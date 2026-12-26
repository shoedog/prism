use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, VarAccess};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use petgraph::visit::EdgeRef;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Case {
    files: BTreeMap<String, String>,
    target: Option<(String, usize)>,
}

#[test]
fn python_class_qualified_method_table() {
    let cases: BTreeMap<String, Case> =
        serde_json::from_str(include_str!("class_method_cases.json")).unwrap();
    let mut failures = Vec::new();
    for (name, case) in cases {
        let files = case
            .files
            .iter()
            .map(|(path, source)| {
                (
                    path.clone(),
                    ParsedFile::parse(path, source, Language::Python).unwrap(),
                )
            })
            .collect();
        let graph = CallGraph::build(&files);
        let sites: Vec<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.name == "run" && site.callee_name == "m")
            .collect();
        assert_eq!(sites.len(), 2, "{name}");
        for site in sites {
            let outcome = graph.resolve_call_site_binding(site);
            if let Some((file, line)) = &case.target {
                if !matches!(outcome.resolved.as_slice(), [r]
                    if &r.target.file == file && r.target.start_line == *line
                    && r.confidence == ResolutionConfidence::Exact)
                {
                    failures.push(format!("{name}: {outcome:?}"));
                }
            } else {
                assert!(
                    outcome.resolved.iter().all(|callee| {
                        callee.kind != ResolutionKind::PythonClassMethod
                            && graph
                                .python_class_method_offset(site, callee.target)
                                .is_none()
                    }),
                    "{name}: {outcome:?}"
                );
            }
        }
        if let Some((target, line)) = case.target {
            let graph = CodePropertyGraph::build(&files);
            let mut edges = Vec::new();
            for edge in graph.graph.edge_references() {
                let CpgEdge::DataFlow(label) = edge.weight() else {
                    continue;
                };
                if let (
                    CpgNode::Variable {
                        function: caller,
                        path: actual,
                        access: VarAccess::Use,
                        ..
                    },
                    CpgNode::Variable {
                        file,
                        function,
                        function_start_line,
                        path: formal,
                        access: VarAccess::Def,
                        ..
                    },
                ) = (&graph.graph[edge.source()], &graph.graph[edge.target()])
                {
                    if caller == "run"
                        && actual.base == "payload"
                        && file == &target
                        && function == "m"
                        && *function_start_line == line
                    {
                        edges.push((formal.base.as_str(), *label));
                    }
                }
            }
            let formal = match name.as_str() {
                "static-self" => "self",
                "static-cls" => "cls",
                _ => "value",
            };
            if edges != [(formal, FlowConfidence::Exact); 2] {
                failures.push(format!("{name}: argument edges {edges:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_class_qualified_methods_agree_after_class_base_and_export_edits() {
    use crate::cpg::CpgContext;
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};
    use crate::diff::DiffInput;
    use std::collections::BTreeSet;

    let cache = tempfile::tempdir().unwrap();
    let mut source = BTreeMap::from([
        (
            "app.py".to_owned(),
            "import pkg\ndef run(payload):\n    return pkg.C.m(payload), pkg.C.m(value=payload)\n"
                .to_owned(),
        ),
        (
            "pkg/__init__.py".to_owned(),
            "from .model import C\n".to_owned(),
        ),
        (
            "pkg/model.py".to_owned(),
            "from .base import Base\nclass C(Base): pass\n".to_owned(),
        ),
        (
            "pkg/base.py".to_owned(),
            "class Base:\n    @classmethod\n    def m(owner, value): return value\n".to_owned(),
        ),
        (
            "pkg/other.py".to_owned(),
            "class C:\n    @staticmethod\n    def m(value): return value\n".to_owned(),
        ),
        ("extra1.py".to_owned(), String::new()),
        ("extra2.py".to_owned(), String::new()),
        ("extra3.py".to_owned(), String::new()),
    ]);
    let observe = |cpg: &CodePropertyGraph, target: &str, formal: &str, args: usize| {
        let graph = &cpg.call_graph;
        let sites = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.name == "run" && site.callee_name == "m");
        let resolved: Vec<_> = sites
            .flat_map(|site| graph.resolve_call_site(site))
            .collect();
        assert_eq!(resolved.len(), 2);
        assert!(resolved
            .iter()
            .all(|hit| hit.target.file == target && hit.confidence == ResolutionConfidence::Exact));
        assert_eq!(graph.resolved_caller_edges(resolved[0].target).len(), 2);
        let edges: Vec<_> = cpg
            .graph
            .edge_references()
            .filter_map(|edge| {
                let CpgEdge::DataFlow(label) = edge.weight() else {
                    return None;
                };
                let from = cpg.to_var_location(edge.source())?;
                let to = cpg.to_var_location(edge.target())?;
                (from.function == "run"
                    && from.path.base == "payload"
                    && to.function == "m"
                    && to.kind == crate::data_flow::VarAccessKind::Def)
                    .then_some((to.file, to.path.base, *label))
            })
            .collect();
        assert_eq!(
            edges,
            vec![(target.to_owned(), formal.to_owned(), FlowConfidence::Exact); args]
        );
    };
    for (changed, replacement, target, formal, args) in [
        ("", "", "pkg/base.py", "value", 2),
        ("pkg/base.py", "class Base:\n    @classmethod\n    def m(owner, renamed): return renamed\n", "pkg/base.py", "renamed", 1),
        ("pkg/model.py", "from .base import Base\nclass C(Base):\n    @staticmethod\n    def m(value): return value\n", "pkg/model.py", "value", 2),
        ("pkg/__init__.py", "from .other import C\n", "pkg/other.py", "value", 2),
    ] {
        if !changed.is_empty() {
            source.insert(changed.to_owned(), replacement.to_owned());
        }
        let hashes = compute_file_hashes(&source);
        let files = source.iter().map(|(path, text)| {
            (path.clone(), ParsedFile::parse(path, text, Language::Python).unwrap())
        }).collect();
        let cold = CodePropertyGraph::build(&files);
        observe(&cold, target, formal, args);
        if !changed.is_empty() {
            let CacheResult::PartialHit { cached_call_graph, cached_dfg, changed_files } =
                load_cache(&hashes, false, cache.path()) else {
                panic!("expected a partial hit after editing {changed}");
            };
            assert_eq!(changed_files, BTreeSet::from([changed.to_owned()]));
            let partial = CodePropertyGraph::build_incremental(cached_call_graph, cached_dfg, &changed_files, &files, None);
            observe(&partial, target, formal, args);
            let diff = DiffInput::parse_unified_diff(&format!("--- a/{changed}\n+++ b/{changed}\n@@ -1 +1 @@\n+edited\n"));
            let scoped = CpgContext::build_scoped(&files, &diff, None);
            let scoped_files = &scoped.scope.as_ref().unwrap().scoped_files;
            assert!(scoped_files.contains(changed) && scoped_files.contains(target) && scoped_files.contains("app.py"), "{scoped_files:?}");
            observe(&scoped.cpg, target, formal, args);
        }
        assert_eq!(save_cache(&cold, &hashes, false, cache.path()).unwrap(), SaveOutcome::Saved);
        let CacheResult::Hit(warm) = load_cache(&hashes, false, cache.path()) else {
            panic!("expected warm hit after editing {changed}");
        };
        observe(&warm, target, formal, args);
    }
}
