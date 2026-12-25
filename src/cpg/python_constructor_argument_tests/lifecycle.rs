use super::*;
use crate::cpg::{trace_proofs::Rule, walk_proofs};
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;
use std::fs;

#[test]
fn constructor_frame_cannot_return_to_explicit_invocation() {
    let files = files(include_str!("frame.py"));
    let cpg = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&cpg, &files);
    let definition = |name, function| {
        let location = cpg
            .all_defs_of("app.py", name)
            .into_iter()
            .find(|loc| loc.function == function)
            .unwrap();
        cpg.var_node_for_location(&location).unwrap()
    };
    let first = definition("t", "first");
    let formal = definition("p", "__init__");
    let explicit_result = definition("y", "explicit");
    let actual = cpg
        .graph
        .edges_directed(formal, petgraph::Direction::Incoming)
        .find(|edge| {
            matches!(edge.weight(), CpgEdge::DataFlow(_))
                && cpg
                    .to_var_location(edge.source())
                    .is_some_and(|loc| loc.function == "first")
        })
        .unwrap()
        .source();
    for rule in [Rule::I, Rule::Ii, Rule::Iii, Rule::Iv] {
        assert!(
            matches!(walk_proofs::prove_rule(rule, &cpg, &view, actual, formal),
            walk_proofs::Verdict::Proved(cert) if cert.slot == 0)
        );
    }
    let ledger = cpg
        .ledger_site(
            actual,
            formal,
            super::super::Relation::CallDescent,
            Some(&view),
        )
        .unwrap();
    assert_eq!(ledger.location.slot, Some(0));

    let proofs = WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
    let trace = with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[first, formal], Some(&view), ReturnFlowMode::On)
    });
    assert!(trace.frontier_by_root[&first].contains(&formal));
    assert!(
        trace.frontier_by_root[&formal].contains(&explicit_result),
        "ordinary explicit invocation control"
    );
    assert!(!trace.frontier_by_root[&first].contains(&explicit_result));
    assert!(trace.cuts.iter().any(|cut| cut.root == first
        && cut.to == explicit_result
        && cut.reason == super::super::LossReason::ReturnNotEnteredSite));
}

#[test]
fn constructor_descent_spends_the_ordinary_depth_budget_and_respects_recursion() {
    let files = files(include_str!("depth.py"));
    let cpg = CodePropertyGraph::build(&files);
    let loc = cpg.all_defs_of("app.py", "t").into_iter().next().unwrap();
    let root = cpg.var_node_for_location(&loc).unwrap();
    let view = AstOrderView::new(&cpg, &files);
    let proofs = WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
    let trace = with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
    });
    let owners = trace.frontier_by_root[&root]
        .iter()
        .filter_map(|&node| cpg.to_var_location(node).map(|loc| loc.function))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        owners,
        BTreeSet::from(["run".into(), "__init__".into(), "relay".into()])
    );
    assert!(trace
        .boundary
        .iter()
        .chain(&trace.added.boundary)
        .any(|edge| edge.reason == super::super::LossReason::DepthCap));
    assert!(trace.frontier_by_root[&root].iter().all(|&node| {
        trace
            .witness_hops(root, node)
            .iter()
            .all(|&(from, to, relation)| {
                relation != super::super::Relation::CallDescent
                    || cpg.node_owner(from) != cpg.node_owner(to)
            })
    }));
}

#[test]
fn constructor_arguments_recompute_after_signature_and_caller_edits() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let model = root.path().join("model.py");
    let caller = root.path().join("app.py");
    fs::write(
        &model,
        "class C:\n    def __init__(receiver, p, q='q'):\n        print(p, q)\n",
    )
    .unwrap();
    fs::write(
        &caller,
        "from model import C as D\ndef run(t):\n    return D(t)\n",
    )
    .unwrap();
    let repo = load_repo(root.path()).unwrap();
    let mut previous = NavigationIndex::build_cached_under(&repo, cache.path());

    let snapshot = |index: &NavigationIndex| {
        let cpg = index.cpg();
        cpg.graph
            .edge_references()
            .filter_map(|edge| {
                let from = cpg.to_var_location(edge.source())?;
                let to = cpg.to_var_location(edge.target())?;
                cpg.python_constructor_argument_bound(
                    cpg.binding_site(edge.source(), edge.target()).ok()?,
                    &from,
                )
                .then_some((from.start_byte, to.path.base, to.start_byte))
            })
            .collect::<BTreeSet<_>>()
    };
    let reached = |repo: &crate::repo_loader::LoadedRepo, index: &NavigationIndex| {
        let cpg = index.cpg();
        let source = cpg.all_defs_of("app.py", "t").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&source).unwrap();
        let view = AstOrderView::new(cpg, &repo.files);
        let proofs = WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
        with_walk_proofs(proofs, || {
            cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
                .frontier_by_root[&root]
                .iter()
                .filter_map(|&node| cpg.to_var_location(node))
                .map(|loc| (loc.file, loc.line, loc.start_byte, loc.path, loc.kind))
                .collect::<BTreeSet<_>>()
        })
    };
    for (path, source, expected_formal) in [
        (None, "", Some("p")),
        (
            Some("model.py"),
            "class C:\n    def __init__(receiver, renamed, q='q'):\n        print(renamed, q)\n",
            Some("renamed"),
        ),
        (
            Some("app.py"),
            "from model import C as D\ndef run(t):\n    return D('literal', t)\n",
            Some("q"),
        ),
        (
            Some("app.py"),
            "from model import C as D\ndef run(t):\n    return D('literal', q=t)\n",
            Some("q"),
        ),
        (
            Some("model.py"),
            "class C:\n    def __init__(receiver, renamed, q='q'):\n        pass\n",
            None,
        ),
    ] {
        if let Some(path) = path {
            fs::write(root.path().join(path), source).unwrap();
        }
        let repo = load_repo(root.path()).unwrap();
        let cold = NavigationIndex::build(&repo);
        let expected = snapshot(&cold);
        let expected_reach = reached(&repo, &cold);
        assert_eq!(
            expected_reach
                .iter()
                .any(|(file, _, _, path, kind)| file == "model.py"
                    && Some(path.base.as_str()) == expected_formal
                    && *kind == VarAccessKind::Use),
            expected_formal.is_some()
        );
        assert_eq!(
            expected
                .iter()
                .map(|(_, formal, _)| formal.as_str())
                .collect::<Vec<_>>(),
            expected_formal.into_iter().collect::<Vec<_>>()
        );
        let cached = NavigationIndex::build_cached_under(&repo, cache.path());
        assert_eq!(snapshot(&cached), expected);
        assert_eq!(reached(&repo, &cached), expected_reach);
        let warm = NavigationIndex::build_cached_under(&repo, cache.path());
        assert_eq!(warm.cpg_loaded_from_cache(), Some(true));
        assert_eq!(snapshot(&warm), expected);
        assert_eq!(reached(&repo, &warm), expected_reach);
        let check_binding = |index: &NavigationIndex| {
            let cpg = index.cpg();
            let call = cpg
                .call_graph
                .calls
                .values()
                .flatten()
                .find(|site| cpg.call_graph.python_constructors.target(site).is_some())
                .unwrap();
            let value = cpg
                .nodes_at("app.py", 3)
                .into_iter()
                .filter_map(|node| cpg.to_var_location(node))
                .find(|loc| loc.path.base == "t" && loc.kind == VarAccessKind::Use)
                .unwrap();
            assert!(cpg.python_constructor_argument_bound(call, &value));
        };
        check_binding(&cold);
        check_binding(&warm);
        if let Some(path) = path {
            let incremental = NavigationIndex::build_incremental_from_previous(
                &previous,
                &repo,
                &BTreeSet::from([path.into()]),
            );
            assert_eq!(snapshot(&incremental), expected);
            assert_eq!(reached(&repo, &incremental), expected_reach);
            check_binding(&incremental);
            let canonical_edges = |index: &NavigationIndex| {
                let mut edges = index.cpg().edge_dump();
                edges.sort_unstable();
                edges
            };
            assert_eq!(canonical_edges(&incremental), canonical_edges(&cold));
        }
        previous = warm;
    }
}
