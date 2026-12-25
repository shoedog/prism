use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::{CodePropertyGraph, FlowConfidence, ReturnFlowMode};
use crate::ast::ParsedFile;
use crate::data_flow::VarAccessKind;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use std::collections::BTreeMap;

type Row = (
    String,
    String,
    String,
    String,
    String,
    [bool; 2],
    [String; 2],
);

#[test]
fn python_keyword_paired_runtime_forms() {
    let rows: Vec<Row> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/rows.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    for (name, declaration, positional, keyword, formal, expected, _) in rows {
        for (index, (call, should_bind)) in
            [positional, keyword].into_iter().zip(expected).enumerate()
        {
            let def = if call.starts_with("await ") {
                "async def run():\n"
            } else {
                "def run():\n"
            };
            let header = if declaration.starts_with("    ") {
                format!("{def}{declaration}")
            } else {
                format!("{declaration}{def}")
            };
            let setup = if name == "instance method" {
                "    c = C()\n"
            } else {
                ""
            };
            let source = format!("{header}{setup}    x = 7\n    return {call}\n");
            let parsed = ParsedFile::parse("app.py", &source, Language::Python).unwrap();
            let files = BTreeMap::from([("app.py".to_owned(), parsed)]);
            let cpg = CodePropertyGraph::build(&files);
            let root = cpg
                .all_defs_of("app.py", "x")
                .into_iter()
                .find(|location| location.function == "run")
                .unwrap();
            let root = cpg.var_node_for_location(&root).unwrap();
            let view = AstOrderView::new(&cpg, &files);
            let proofs = WalkProofs::from_parts_real(None, None, Some("iv"), false).unwrap();
            let trace = with_walk_proofs(proofs, || {
                cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
            });
            let target = |node| {
                cpg.to_var_location(node).is_some_and(|location| {
                    matches!(location.function.as_str(), "g" | "__init__")
                        && location.path.base == formal
                        && location.kind == VarAccessKind::Def
                })
            };
            let reached = trace.frontier_by_root[&root].iter().copied().any(target);
            let exact_argument = cpg.graph.edge_indices().any(|edge| {
                let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
                matches!(
                    cpg.graph[edge],
                    super::CpgEdge::DataFlow(FlowConfidence::Exact)
                ) && target(to)
                    && cpg.to_var_location(from).is_some_and(|location| {
                        location.function == "run"
                            && location.path.base == "x"
                            && location.kind == VarAccessKind::Use
                    })
            });
            let keyword_read = name == "keyword name is not a read"
                && cpg.graph.node_indices().any(|node| {
                    cpg.to_var_location(node).is_some_and(|location| {
                        location.function == "run"
                            && location.path.base == "x"
                            && location.kind == VarAccessKind::Use
                    })
                });
            let framed_missing = should_bind
                && !with_walk_proofs(
                    WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap(),
                    || {
                        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
                            .frontier_by_root[&root]
                            .iter()
                            .copied()
                            .any(target)
                    },
                );
            if reached != should_bind
                || ((should_bind || index == 1) && exact_argument != should_bind)
                || keyword_read
                || framed_missing
            {
                failures.push(format!("{name} {call:?}: expected {should_bind}, reached {reached}, exact {exact_argument}, keyword-name read {keyword_read}, framed missing {framed_missing}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_keyword_cache_revalidates_after_signature_edit() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::load_repo;
    use std::fs;

    let worktree = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let model = worktree.path().join("model.py");
    fs::write(&model, "def g(p):\n    return p\n").unwrap();
    fs::write(
        worktree.path().join("app.py"),
        "from model import g\ndef run(x):\n    return g(p=x)\n",
    )
    .unwrap();
    let reached = |index: &NavigationIndex, repo: &crate::repo_loader::LoadedRepo| {
        let cpg = index.cpg();
        let root = cpg.all_defs_of("app.py", "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&root).unwrap();
        let view = AstOrderView::new(cpg, &repo.files);
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
            .frontier_by_root[&root]
            .iter()
            .any(|&n| cpg.node(n).file() == "model.py")
    };
    let before = load_repo(worktree.path()).unwrap();
    let cold = NavigationIndex::build(&before);
    let cached = NavigationIndex::build_cached_under(&before, cache.path());
    let warm = NavigationIndex::build_cached_under(&before, cache.path());
    assert_eq!(warm.cpg_loaded_from_cache(), Some(true));
    for arm in [&cold, &cached, &warm] {
        assert!(reached(arm, &before));
    }
    fs::write(&model, "def g(p, /):\n    return p\n").unwrap();
    let after = load_repo(worktree.path()).unwrap();
    let partial = NavigationIndex::build_cached_under(&after, cache.path());
    let cold = NavigationIndex::build(&after);
    for arm in [&partial, &cold] {
        assert!(!reached(arm, &after));
    }
}
