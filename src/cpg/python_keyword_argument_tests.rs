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

type Rebinding = (String, BTreeMap<String, String>, bool, String);

#[test]
fn python_keyword_refuses_rebound_targets() {
    let rows: Vec<Rebinding> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/rebindings.json"
    ))
    .unwrap();
    assert_rebinding_edges(rows.into_iter().filter(|(name, _, refuse, runtime)| {
        // Positional and explicitly out-of-model rows belong to the runtime matrix.
        *refuse || runtime == "9" || name.starts_with("staticmethod_from_class_decorator/kw/")
    }));
}

#[test]
fn python_keyword_rebinding_limits_1230() {
    let rows: Vec<Rebinding> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/rebinding_limits_1230.json"
    ))
    .unwrap();
    assert_rebinding_edges(rows);
}

fn assert_rebinding_edges(rows: impl IntoIterator<Item = Rebinding>) {
    use petgraph::visit::EdgeRef;

    // Each row records expected refusal of the Exact x -> p edge and Python's stdout.
    let mut failures = Vec::new();
    for (name, sources, refuse, runtime) in rows {
        let files = sources
            .into_iter()
            .map(|(path, source)| {
                let parsed = ParsedFile::parse(&path, &source, Language::Python).unwrap();
                (path, parsed)
            })
            .collect();
        let cpg = CodePropertyGraph::build(&files);
        let bound = cpg.graph.edge_references().any(|edge| {
            matches!(
                edge.weight(),
                super::CpgEdge::DataFlow(FlowConfidence::Exact)
            ) && cpg.to_var_location(edge.source()).is_some_and(|loc| {
                loc.file == "app.py"
                    && matches!(loc.function.as_str(), "run" | "outer")
                    && loc.path.base == "x"
                    && loc.kind == VarAccessKind::Use
            }) && cpg.to_var_location(edge.target()).is_some_and(|loc| {
                matches!(loc.function.as_str(), "g" | "__init__")
                    && loc.path.base == "p"
                    && loc.kind == VarAccessKind::Def
            })
        });
        if bound == refuse {
            failures.push(format!(
                "{name}: expected Python stdout {runtime:?} and Exact x -> p edge = {}, got edge = {bound}",
                !refuse
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_keyword_incremental_callee_caller_and_relay_match_cold() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::load_repo;
    use std::{collections::BTreeSet, fs};

    let root = tempfile::tempdir().unwrap();
    let write = |path, source| fs::write(root.path().join(path), source).unwrap();
    write("model.py", "def g(p=0, q=0):\n    return p, q\n");
    write("relay.py", "from model import g\n");
    write(
        "app.py",
        "from relay import g\ndef run(x):\n    return g(p=x)\n",
    );
    let mut previous = NavigationIndex::build(&load_repo(root.path()).unwrap());
    let dump = |index: &NavigationIndex| {
        let mut edges = index.cpg().edge_dump();
        edges.sort_unstable();
        edges
    };
    let formals = |index: &NavigationIndex| {
        let cpg = index.cpg();
        cpg.graph
            .edge_references()
            .filter_map(|edge| {
                use petgraph::visit::EdgeRef;
                if !matches!(
                    edge.weight(),
                    super::CpgEdge::DataFlow(FlowConfidence::Exact)
                ) {
                    return None;
                }
                let from = cpg.to_var_location(edge.source())?;
                let to = cpg.to_var_location(edge.target())?;
                (from.file == "app.py"
                    && from.path.base == "x"
                    && to.file == "model.py"
                    && to.function == "g")
                    .then_some(to.path.base)
            })
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(formals(&previous), BTreeSet::from(["p".to_owned()]));
    for (file, source, expected) in [
        ("model.py", "def g(p=0, /, q=0):\n    return p, q\n", None),
        (
            "app.py",
            "from relay import g\ndef run(x):\n    return g(q=x)\n",
            Some("q"),
        ),
        ("relay.py", "from model import g\ng = lambda q: 0\n", None),
        ("relay.py", "from model import g\n", Some("q")),
    ] {
        write(file, source);
        let repo = load_repo(root.path()).unwrap();
        let cold = NavigationIndex::build(&repo);
        let incremental =
            super::fallback_lifetime_tests::assert_incremental_without_fallback(|| {
                NavigationIndex::build_incremental_from_previous(
                    &previous,
                    &repo,
                    &BTreeSet::from([file.to_owned()]),
                )
            });
        assert_eq!(
            formals(&cold),
            expected.map(str::to_owned).into_iter().collect()
        );
        assert_eq!(formals(&incremental), formals(&cold), "{file}");
        assert_eq!(dump(&incremental), dump(&cold), "{file}");
        previous = incremental;
    }
}

#[test]
fn python_keyword_constant_return_keeps_assignment_shortcut() {
    for (argument, reaches_result) in [("p=x", true), ("x", false)] {
        let source = format!("def g(p):\n    print(p)\n    return 'constant'\ndef run(x):\n    y = g({argument})\n    print(y)\n");
        let parsed = ParsedFile::parse("app.py", &source, Language::Python).unwrap();
        let files = BTreeMap::from([("app.py".to_owned(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let root = cpg.all_defs_of("app.py", "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&root).unwrap();
        let result = cpg.all_defs_of("app.py", "y").into_iter().next().unwrap();
        let result = cpg.var_node_for_location(&result).unwrap();
        let view = AstOrderView::new(&cpg, &files);
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        assert_eq!(
            trace.frontier_by_root[&root].contains(&result),
            reaches_result
        );
        if reaches_result {
            assert!(trace
                .witness_hops(root, result)
                .iter()
                .any(|(_, _, relation)| { *relation == super::Relation::AssignmentPropagation }));
        }
    }
}

#[test]
fn python_keyword_deferred_bodies_are_a_known_walk_limit() {
    let rows: Vec<(String, String, String)> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/deferred.json"
    ))
    .unwrap();
    for (case, source, _) in rows {
        let parsed = ParsedFile::parse("app.py", &source, Language::Python).unwrap();
        let line = source
            .lines()
            .position(|line| line.trim() == "print(p)")
            .unwrap()
            + 1;
        let files = BTreeMap::from([("app.py".to_owned(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let root = cpg.all_defs_of("app.py", "x").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&root).unwrap();
        let view = AstOrderView::new(&cpg, &files);
        let proof = WalkProofs::from_parts_real(None, None, Some("iv"), false).unwrap();
        let trace = with_walk_proofs(proof, || {
            cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
        });
        assert!(
            trace.frontier_by_root[&root].iter().any(|&node| {
                cpg.to_var_location(node).is_some_and(|loc| {
                    loc.function == "g"
                        && loc.line == line
                        && loc.path.base == "p"
                        && loc.kind == VarAccessKind::Use
                })
            }),
            "{case}"
        );
    }
}

#[test]
fn python_keyword_coverage_rebindings() {
    let rows: Vec<Rebinding> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/coverage.json"
    ))
    .unwrap();
    assert_rebinding_edges(rows);
}

#[test]
fn python_keyword_repeated_actual_limits_1232_and_crossing_slots() {
    use petgraph::visit::EdgeRef;

    type Fixture = (
        String,
        BTreeMap<String, String>,
        [String; 2],
        [bool; 2],
        String,
    );
    let rows: Vec<Fixture> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/trace.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    for (case, sources, formals, reached, _) in rows {
        let source = &sources["app.py"];
        let parsed = ParsedFile::parse("app.py", source, Language::Python).unwrap();
        let files = BTreeMap::from([("app.py".into(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let x = cpg
            .all_defs_of("app.py", "x")
            .into_iter()
            .find(|loc| loc.function == "run")
            .and_then(|loc| cpg.var_node_for_location(&loc))
            .expect("run's formal x");
        let view = AstOrderView::new(&cpg, &files);
        let trace = cpg.taint_trace_nodes_with_mode(&[x], Some(&view), ReturnFlowMode::On);
        let site = &cpg.call_graph.callers["g"][0];
        let resolved = cpg.call_graph.resolve_call_site_binding(site);
        assert!(
            resolved.resolved.iter().any(|entry| {
                entry.target.file == "app.py"
                    && entry.confidence == crate::resolution::ResolutionConfidence::Exact
            }),
            "{case}: g resolves exactly"
        );
        let actuals = source[site.start_byte..site.end_byte].match_indices('x');
        assert_eq!(actuals.clone().count(), formals.len(), "{case}");
        for (slot, ((offset, _), (formal, expected))) in
            actuals.zip(formals.iter().zip(reached)).enumerate()
        {
            let target = cpg
                .all_defs_of("app.py", formal)
                .into_iter()
                .find(|loc| loc.function == "g")
                .and_then(|loc| cpg.var_node_for_location(&loc))
                .expect("callee formal");
            let arrived = trace.frontier_by_root[&x].contains(&target);
            if arrived != expected {
                failures.push(format!(
                    "{case}: {formal} reached = {arrived}, expected {expected}"
                ));
            }
            if expected {
                let actual = cpg
                    .graph
                    .edges_directed(target, petgraph::Incoming)
                    .find(|edge| {
                        matches!(
                            edge.weight(),
                            super::CpgEdge::DataFlow(FlowConfidence::Exact)
                        ) && cpg.to_var_location(edge.source()).is_some_and(|loc| {
                            loc.function == "run"
                                && loc.path.base == "x"
                                && loc.start_byte == site.start_byte + offset
                        })
                    })
                    .unwrap_or_else(|| {
                        panic!("{case}: no Exact edge for actual {slot} to {formal}")
                    });
                let evidence = cpg
                    .ledger_site(
                        actual.source(),
                        target,
                        super::Relation::CallDescent,
                        Some(&view),
                    )
                    .unwrap_or_else(|| panic!("{case}: no crossing ledger site for {formal}"));
                assert_eq!(
                    evidence.location,
                    super::trace_cuts::CrossingSite {
                        start_byte: site.start_byte,
                        end_byte: site.end_byte,
                        slot: Some(slot),
                    },
                    "{case}: crossing for {formal}"
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_keyword_crossing_ledger_refuses_uncertain_target() {
    use super::{trace_cuts::CrossingSite, Relation};
    use crate::resolution::ResolutionConfidence;

    let [(_, source, _)]: [(String, String, String); 1] = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_keyword_arguments/ledger.json"
    ))
    .unwrap();
    let parsed = ParsedFile::parse("app.py", &source, Language::Python).unwrap();
    let files = BTreeMap::from([("app.py".into(), parsed)]);
    let cpg = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&cpg, &files);
    let formal = cpg
        .all_defs_of("app.py", "q")
        .into_iter()
        .find(|loc| loc.function == "g")
        .and_then(|loc| cpg.var_node_for_location(&loc))
        .expect("g's formal q");

    for (call_prefix, exact) in [("c.g(", true), ("other.g(", false)] {
        let site = cpg.call_graph.callers["g"]
            .iter()
            .find(|site| source[site.start_byte..site.end_byte].starts_with(call_prefix))
            .expect("source call site");
        let resolved = cpg.call_graph.resolve_call_site_binding(site);
        assert!(
            resolved.resolved.iter().any(|entry| {
                entry.target.file == "app.py"
                    && entry.target.name == "g"
                    && (entry.confidence == ResolutionConfidence::Exact) == exact
            }),
            "{call_prefix}: expected a candidate with Exact = {exact}"
        );
        let byte = site.start_byte
            + source[site.start_byte..site.end_byte].find("q=x").unwrap()
            + "q=".len();
        let actual = cpg
            .graph
            .node_indices()
            .find(|&node| {
                cpg.to_var_location(node).is_some_and(|loc| {
                    loc.function == "run"
                        && loc.kind == VarAccessKind::Use
                        && loc.path.base == "x"
                        && loc.start_byte == byte
                })
            })
            .expect("the second read is on its own line");
        let evidence = cpg
            .ledger_site(actual, formal, Relation::CallDescent, Some(&view))
            .map(|evidence| evidence.location);
        assert_eq!(
            evidence,
            exact.then_some(CrossingSite {
                start_byte: site.start_byte,
                end_byte: site.end_byte,
                slot: Some(1),
            }),
            "{call_prefix}"
        );
    }
}
