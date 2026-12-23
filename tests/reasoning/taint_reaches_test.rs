use prism::navigation::types::{
    QueryError, Reachability, ReasoningWarning, SymbolRef, WarningKind,
};
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::{resolve, SeedRole, SeedSpec};
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use std::sync::Arc;
use tempfile::TempDir;

pub(super) struct Fixture {
    _dir: TempDir,
    pub(super) session: NavigationSession,
}

pub(super) fn fixture(files: &[(&str, &str)]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    for (file, src) in files {
        let path = dir.path().join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, src).unwrap();
    }
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    Fixture {
        _dir: dir,
        session: NavigationSession { repo, index },
    }
}

#[test]
fn witness_mode_reports_reached_sink_and_witness_graph() {
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    value = user\n    sink(value)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::Reached));
    assert!(reasoning
        .per_sink
        .iter()
        .any(|sink| sink.reachability == Reachability::Reached));
    assert!(evidence
        .graph
        .as_ref()
        .is_some_and(|graph| !graph.nodes.is_empty() && !graph.edges.is_empty()));
    let graph = evidence.graph.as_ref().expect("witness graph");
    let graph_node = reasoning
        .per_sink
        .iter()
        .flat_map(|sink| &sink.sources)
        .find_map(|source| source.graph_node)
        .expect("source should point at sink endpoint in witness graph");
    assert!(
        matches!(
            &graph.nodes[graph_node].symbol,
            Some(SymbolRef::Variable { path, access, line, .. })
                if path == "value" && access == "use" && *line == 4
        ),
        "graph_node must identify the reached sink endpoint, not just the last merged witness node"
    );
}

#[test]
fn same_line_body_def_on_function_start_line_reaches_instead_of_boundary() {
    let fixture = fixture(&[("app.py", "def f(u): y = u; sink(y)\n")]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 1,
        }]),
    )
    .expect("taint_reaches");

    let y_sinks = evidence
        .reasoning
        .as_ref()
        .expect("reasoning summary")
        .per_sink
        .iter()
        .filter(|sink| {
            matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. } if path == "y" && access == "use"
            )
        })
        .collect::<Vec<_>>();
    assert!(!y_sinks.is_empty());
    assert!(
        y_sinks
            .iter()
            .any(|sink| sink.reachability == Reachability::Reached),
        "same-line body local must be reached, not treated as a parameter boundary"
    );
}

#[test]
fn same_line_collapsed_occurrence_fails_open_with_warning() {
    let fixture = fixture(&[("app.py", "def f(u):\n    sink(y); y = u; baz(y)\n")]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::OrderingUnavailable { .. })
        )
    }));

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    let y_uses = reasoning
        .per_sink
        .iter()
        .filter(|sink| {
            matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. } if path == "y" && access == "use"
            )
        })
        .collect::<Vec<_>>();
    assert!(!y_uses.is_empty(), "line sink should include y uses");
    assert!(
        y_uses
            .iter()
            .any(|sink| sink.reachability == Reachability::Reached),
        "collapsed same-line uses must fail open to avoid a false NotReached verdict"
    );
}

#[test]
fn same_line_loop_carried_field_occurrence_fails_open_with_warning() {
    let fixture = fixture(&[(
        "app.py",
        "def f(cond):\n    user = input()\n    while cond:\n        sink(o.data); o.data = user\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::OrderingUnavailable { .. })
        )
    }));
    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(
        reasoning.per_sink.iter().any(|sink| {
            matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. }
                    if path == "o.data"
                        && access == "use"
                        && sink.reachability == Reachability::Reached
            )
        }),
        "same-line loop-carried field flow must fail open instead of reporting NotReached"
    );
}

#[test]
fn identifier_substring_in_callee_name_does_not_block_reachability() {
    let fixture = fixture(&[("app.py", "def f(u):\n    id = u; valid(id)\n")]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(reasoning.per_sink.iter().any(|sink| {
        matches!(
            &sink.sink,
            SymbolRef::Variable { path, access, .. }
                if path == "id" && access == "use" && sink.reachability == Reachability::Reached
        )
    }));
}

#[test]
fn callee_identifier_collision_is_not_reported_as_sink() {
    let fixture = fixture(&[(
        "app.py",
        "def f(sink):\n    clean = 'ok'\n    sink(clean)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 3,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::NotReached));
    assert!(
        reasoning.per_sink.iter().all(|sink| {
            !matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. } if path == "sink" && access == "use"
            )
        }),
        "the call callee identifier must not be treated as the sink argument"
    );
}

#[test]
fn same_name_callee_argument_is_kept_as_sink_argument() {
    let fixture = fixture(&[("app.py", "def f(sink):\n    sink(sink)\n")]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(
        reasoning.per_sink.iter().any(|sink| {
            matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. }
                    if path == "sink"
                        && access == "use"
                        && sink.reachability == Reachability::Reached
            )
        }),
        "a same-name callee/argument occurrence should keep the legitimate argument sink"
    );
}

#[test]
fn go_level3_source_callee_is_suppressed_from_line_seed() {
    let fixture = fixture(&[(
        "app.go",
        "package p\nfunc invoke(cb func(int), x int) { cb(x) }\nfunc safe(value int) {}\nfunc caller() { invoke(safe, 1) }\n",
    )]);
    let resolved = resolve(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.go".into(),
            line: 2,
        }],
        SeedRole::Sink,
    )
    .expect("Go callback line seed");

    assert!(resolved.seeds[0]
        .locations
        .iter()
        .any(|location| location.path.base == "x"));
    assert!(resolved.seeds[0]
        .locations
        .iter()
        .all(|location| location.path.base != "cb"));
}

#[test]
fn go_level3_resolved_target_name_does_not_suppress_unrelated_argument() {
    let fixture = fixture(&[(
        "app.go",
        "package p\nfunc invoke(cb func(int), safe int) { cb(safe) }\nfunc safe(value int) {}\nfunc caller() { invoke(safe, 1) }\n",
    )]);
    let resolved = resolve(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.go".into(),
            line: 2,
        }],
        SeedRole::Sink,
    )
    .expect("Go callback line seed");

    assert!(resolved.seeds[0]
        .locations
        .iter()
        .any(|location| location.path.base == "safe"));
    assert!(resolved.seeds[0]
        .locations
        .iter()
        .all(|location| location.path.base != "cb"));
}

#[test]
fn go_level3_same_name_callback_argument_retains_argument_occurrence() {
    let source = "package p\nfunc invoke(cb func(any)) { cb(cb) }\nfunc safe(value any) {}\nfunc caller() { invoke(safe) }\n";
    let fixture = fixture(&[("app.go", source)]);
    let resolved = resolve(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.go".into(),
            line: 2,
        }],
        SeedRole::Sink,
    )
    .expect("Go callback line seed");

    assert!(
        resolved.seeds[0]
            .locations
            .iter()
            .any(|location| location.path.base == "cb"),
        "the same-name callback argument must retain the cb access path: {:?}",
        resolved.seeds[0].locations
    );
}

#[test]
fn same_line_multi_function_body_local_reaches_instead_of_boundary() {
    let fixture = fixture(&[(
        "app.js",
        "function a(u) { x = u; sink(x); } function b(u) { y = u; sink(y); }\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "b".into(),
            file: Some("app.js".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.js".into(),
            line: 1,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(
        reasoning.per_sink.iter().any(|sink| {
            matches!(
                &sink.sink,
                SymbolRef::Variable { path, access, .. }
                    if path == "y" && access == "use" && sink.reachability == Reachability::Reached
            )
        }),
        "body-local y in the second same-line function must be reached, not treated as a parameter boundary"
    );
}

#[test]
fn multiline_function_symbol_seed_resolves_parameter_node() {
    let fixture = fixture(&[("app.py", "def f(\n    user\n):\n    sink(user)\n")]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.py".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("multiline parameter symbol seed should resolve");

    assert_eq!(
        evidence.reasoning.as_ref().unwrap().reachability,
        Some(Reachability::Reached)
    );
}

#[test]
fn grouped_go_parameter_symbol_seed_includes_every_binding() {
    let fixture = fixture(&[("app.go", "package p\nfunc f(a, b string) { sink(b) }\n")]);
    let resolved = resolve(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.go".into()),
        }],
        SeedRole::Source,
    )
    .expect("grouped Go parameter b should resolve as a function seed");

    assert!(
        resolved
            .seeds
            .iter()
            .flat_map(|seed| &seed.locations)
            .any(|loc| { loc.file == "app.go" && loc.function == "f" && loc.path.base == "b" }),
        "the non-first grouped Go name must be available to reasoning seeds"
    );
}

#[test]
fn cross_function_sink_reached_via_exact_descent() {
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    g(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::Reached));
    assert!(!evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
        )
    }));
    let graph = evidence.graph.as_ref().expect("witness graph");
    assert!(
        graph.edges.iter().any(|edge| edge.kind == "CallDescent"),
        "descent edge should be represented in witness graph"
    );
}

#[test]
fn name_only_backed_hop_stays_boundary_exited() {
    let fixture = fixture(&[
        ("app.py",
         "class A:\n    def m(self, p):\n        sink(p)\n\ndef f(obj):\n    user = input()\n    obj.m(user)\n",
        )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 3,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::BoundaryExited));
    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
        )
    }));
}

#[test]
fn descent_depth_bound_yields_boundary_exited() {
    let fixture = fixture(&[
        ("app.py",
         "def h(p):\n    sink(p)\n\ndef g(p):\n    h(p)\n\ndef f(p):\n    g(p)\n\ndef top():\n    user = input()\n    f(user)\n",
        )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 11,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::BoundaryExited));
    assert!(reasoning.per_sink.iter().all(|sink| {
        matches!(
            &sink.sink,
            SymbolRef::Variable { path, .. } if path == "p"
                && sink.sources.iter().any(|source| source.reachability == Reachability::BoundaryExited)
        )
    }));
    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
        )
    }));
}

#[test]
fn descended_witness_surface() {
    // T4b: the witness graph carries a `CallDescent` edge and `descent_depth` records the number of
    // descent hops on the winning witness chain — both Stage B (additive) surfaces.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    g(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert_eq!(source.descent_depth, 1);

    let graph = evidence.graph.as_ref().expect("witness graph");
    assert!(
        graph.edges.iter().any(|e| e.kind == "CallDescent"),
        "witness graph must contain the descent edge: {:?}",
        graph.edges
    );
}

#[test]
fn frontier_mode_has_descended_frontier() {
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    g(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        None,
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(reasoning.reachability.is_none());
    assert!(reasoning.per_sink.is_empty());
    assert!(
        evidence.items.iter().any(
            |item| matches!(&item.symbol, Some(SymbolRef::Variable { path, .. }) if path == "p")
        ),
        "frontier should include reached callee sink argument through descent"
    );
    assert_eq!(evidence.graph, None);
    assert!(!evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
        )
    }));
}

#[test]
fn field_qualified_call_argument_reports_boundary_exited() {
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    o.data = input()\n    g(o.data)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert_eq!(reasoning.reachability, Some(Reachability::Reached));
    assert!(
        !evidence.warnings.iter().any(|warning| {
            matches!(
                &warning.kind,
                WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
            )
        }),
        "field-qualified arg->param flow may descend, so no boundary warning"
    );
}

#[test]
fn sink_resolution_errors_are_hard_failures() {
    let fixture = fixture(&[("app.py", "def f():\n    user = input()\n")]);
    let error = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 99,
        }]),
    )
    .expect_err("bad sink should be a hard error");

    assert!(matches!(error, QueryError::LocationOutOfRange { .. }));
}

// --- P10: path-proven sanitizer verdicts -----------------------------------------------------

fn sink_source<'a>(
    evidence: &'a prism::navigation::types::Evidence,
) -> &'a prism::navigation::types::SinkSourceResult {
    evidence
        .reasoning
        .as_ref()
        .expect("reasoning summary")
        .per_sink
        .first()
        .expect("one sink")
        .sources
        .first()
        .expect("one source")
}

#[test]
fn path_proven_sanitizer_downgrades_verdict_to_sanitized() {
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    safe = html.escape(user)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert_eq!(source.sanitized_by.len(), 1, "{:?}", source.sanitized_by);
    let site = &source.sanitized_by[0];
    assert_eq!(site.callee_text, "html.escape");
    assert_eq!(site.file, "app.py");
    assert_eq!(site.line, 3);

    let graph = evidence.graph.as_ref().expect("witness graph");
    assert!(
        graph.nodes.iter().any(|n| matches!(
            &n.symbol,
            Some(SymbolRef::Statement { kind, line, .. }) if kind == "SanitizerCall" && *line == 3
        )),
        "witness graph must contain the sanitizer call site node: {:?}",
        graph.nodes
    );
    assert!(
        graph.edges.iter().any(|e| e.kind == "SanitizedBy"),
        "witness graph must contain a SanitizedBy edge: {:?}",
        graph.edges
    );

    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::Cleansed { .. })
        ) && warning
            .message
            .contains("sanitizes this path via html.escape")
    }));
}

#[test]
fn raw_variable_bypassing_sanitizer_stays_reached() {
    // `safe` is sanitized, but the sink consumes the RAW `user` — the sanitizer sits in the
    // function body but not on THIS path. Must not be a false negative (verdict stays Reached).
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    safe = html.escape(user)\n    sink(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
    // Function-body presence still fires the advisory Cleansed warning (unchanged behavior).
    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::Cleansed { .. })
        )
    }));
}

#[test]
fn multi_hop_assignment_chain_through_sanitizer_is_sanitized() {
    // `a = escape(u); b = a; sink(b)` — the sanitizer transition is one hop back from the sink;
    // the rest of the chain is plain AssignmentPropagation. Verdict must still flip via chain
    // transitivity.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    u = input()\n    a = html.escape(u)\n    b = a\n    sink(b)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert_eq!(source.sanitized_by.len(), 1, "{:?}", source.sanitized_by);
    assert_eq!(source.sanitized_by[0].callee_text, "html.escape");
}

#[test]
fn sanitizer_in_a_different_function_does_not_affect_verdict() {
    // The sanitizer call lives in `helper`, not `f` (the source's own function) — body-presence
    // detection itself misses it (scoped to the source's enclosing function), so behavior is
    // completely unchanged: no Cleansed warning, no sanitized_by, ordinary Reached.
    let fixture = fixture(&[(
        "app.py",
        "def helper(x):\n    return html.escape(x)\n\ndef f():\n    user = input()\n    sink(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty());
    assert!(!evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::Cleansed { .. })
        )
    }));
}

#[test]
fn frontier_mode_has_no_sanitized_verdict() {
    // Frontier mode (no sinks) has no verdict at all — Sanitized is a witness-mode-only concept.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    safe = html.escape(user)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        None,
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(reasoning.reachability.is_none());
    assert!(reasoning.per_sink.is_empty());
}

#[test]
fn js_declaration_form_path_proven_sanitizer_is_sanitized() {
    // `const safe = escape(user)` — the JS/TS `variable_declarator` declaration form (not an
    // `assignment_expression`); codex catch: the generic assignment helpers alone don't cover
    // this, `declaration_value`/`declaration_name` must.
    let fixture = fixture(&[(
        "app.js",
        "function f() {\n  var user = input();\n  const safe = escape(user);\n  sink(safe);\n}\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.js".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.js".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert_eq!(source.sanitized_by.len(), 1, "{:?}", source.sanitized_by);
    assert_eq!(source.sanitized_by[0].callee_text, "escape");
    assert_eq!(source.sanitized_by[0].file, "app.js");
    assert_eq!(source.sanitized_by[0].line, 3);
}

/// A comment is no argument: the value after it is still the first one.
#[test]
fn a_comment_before_the_sanitizer_argument_is_not_counted() {
    for (file, source, sink) in [
        (
            "app.js",
            "function f() {\n  var user = input();\n  const safe = escape(/* note */ user);\n  sink(safe);\n}\n",
            4,
        ),
        (
            "app.py",
            "def f():\n    user = input()\n    safe = html.escape(\n        # note\n        user)\n    sink(safe)\n",
            6,
        ),
    ] {
        let fixture = fixture(&[(file, source)]);
        let at = |line| SeedSpec::Loc {
            file: file.into(),
            line,
        };
        let evidence = taint_reaches(&fixture.session, &[at(2)], Some(&[at(sink)])).unwrap();
        let source = sink_source(&evidence);
        assert_eq!(source.reachability, Reachability::Sanitized, "{file}");
    }
}

#[test]
fn js_declaration_form_bypass_stays_reached() {
    let fixture = fixture(&[(
        "app.js",
        "function f() {\n  var user = input();\n  const safe = escape(user);\n  sink(user);\n}\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.js".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.js".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty());
}

#[test]
fn go_paired_check_recognizer_is_excluded_from_verdict() {
    // `filepath.Clean` (Go path-traversal family) carries a `paired_check` — the BLOCKER ruling
    // excludes paired-check recognizers from verdict-affecting `Sanitized` entirely, even when
    // `strings.HasPrefix` is textually present too. Verdict must stay Reached (advisory-only).
    let fixture = fixture(&[(
        "app.go",
        "package m\n\nfunc f(base string, p string) string {\n\tclean := filepath.Clean(p)\n\tif strings.HasPrefix(clean, base) {\n\t\tsink(clean)\n\t}\n\treturn clean\n}\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.go".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.go".into(),
            line: 6,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(
        reasoning.per_sink.iter().any(|sink| sink
            .sources
            .iter()
            .any(|source| source.reachability == Reachability::Reached
                && source.sanitized_by.is_empty())),
        "paired-check recognizers must not produce a Sanitized verdict"
    );
}

// --- F1 BLOCKER: the Use must be inside the sanitizer's DATA-ARGUMENT span, not merely inside
// the call expression -----------------------------------------------------------------------

#[test]
fn second_argument_use_is_not_a_sanitizer_transition() {
    // `ast/rvalues.rs::rvalue_identifier_spans_on_lines` records EVERY call argument as a Use, not just
    // the first. `user` sits in the SECOND argument position of `escape(other, user)` — the
    // recognizer's data argument is arg[0] (`other`), so the transform never runs on `user`.
    // Pre-fix, any Use inside the RHS call span (including arg[1]) matched the window, producing
    // a false `Sanitized`. Must stay Reached.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    other = 'x'\n    safe = escape(other, user)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

#[test]
fn tainted_callee_identifier_is_not_a_sanitizer_transition() {
    // `escape` is a local variable holding tainted input, then CALLED as `escape(other)` — the DFG
    // records the callee identifier itself as a Use, and pre-fix that Use sat inside the RHS call
    // span too. The callee span is never the data argument, so this must not flip to Sanitized.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    escape = input()\n    safe = escape(other)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}
// --- F2 BLOCKER: language applicability in the VERDICT path --------------------------------

#[test]
fn go_cross_language_recognizer_name_does_not_produce_sanitized_verdict() {
    // Go is `sanitizer_supported` (via the paired-check path family), but `escape` is a bare-name
    // recognizer registered for Python/JS in `active_recognizers()`. `call_path_matches`'s
    // exact-match branch is NOT gated by language, so pre-fix `sanitizer_call_site` matched a Go
    // `escape(user)` call against the Python/JS entry, producing a false Sanitized verdict.
    let fixture = fixture(&[(
        "app.go",
        "package m\n\nfunc f(user string) string {\n\tsafe := escape(user)\n\tsink(safe)\n\treturn safe\n}\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.go".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.go".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    assert!(
        reasoning.per_sink.iter().any(|sink| sink
            .sources
            .iter()
            .any(|source| source.reachability == Reachability::Reached
                && source.sanitized_by.is_empty())),
        "a same-name recognizer from another language's table must not produce a Sanitized verdict for Go"
    );
}

// --- Item B (#7): advisory tier must apply the same language predicate ---------------------

#[test]
fn go_cross_language_recognizer_name_does_not_produce_cleansed_advisory() {
    // Same fixture as `go_cross_language_recognizer_name_does_not_produce_sanitized_verdict`
    // above, but pinning the ADVISORY tier this time: pre-fix, `function_body_cleansed_for` /
    // `cleansed_categories_for_source` iterate `active_recognizers()` unfiltered by language, so
    // this same Go `escape(user)` call fires a false `Cleansed` warning and a non-empty
    // `sanitizers_present_in_source_fn` even though the verdict itself was already correct
    // (Reached) via the P10 verdict-path fix. NOT cleansed, no Cleansed warning, finding present.
    let fixture = fixture(&[(
        "app.go",
        "package m\n\nfunc f(user string) string {\n\tsafe := escape(user)\n\tsink(safe)\n\treturn safe\n}\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Symbol {
            name: "f".into(),
            file: Some("app.go".into()),
        }],
        Some(&[SeedSpec::Loc {
            file: "app.go".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let reasoning = evidence.reasoning.as_ref().expect("reasoning summary");
    let source = reasoning
        .per_sink
        .first()
        .expect("one sink")
        .sources
        .first()
        .expect("one source");
    assert_eq!(
        source.reachability,
        Reachability::Reached,
        "finding present"
    );
    assert!(source.sanitized_by.is_empty());
    assert!(
        source.sanitizers_present_in_source_fn.is_empty(),
        "a same-name recognizer from another language's table must not surface an advisory \
         sanitizer category for Go: {:?}",
        source.sanitizers_present_in_source_fn
    );
    assert!(
        !evidence.warnings.iter().any(|warning| matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::Cleansed { .. })
        )),
        "a same-name recognizer from another language's table must not fire the advisory \
         Cleansed warning for Go"
    );
}

// --- F3 BLOCKER: Python `keyword_argument` must not be treated as the data-argument span ---------
//
// `ast/rvalues.rs::rvalue_identifier_spans_on_lines` records EVERY identifier under a call's argument list
// as a Use — including BOTH the `name` (label) and `value` sides of a Python `keyword_argument`
// node. Pre-fix, "first named child of the argument list" accepted the WHOLE `keyword_argument`
// span, so a Use sitting in the keyword LABEL (which can coincidentally share text with a real
// variable name) or in an unrelated tainted keyword argument would still flip the verdict to
// `Sanitized`. The fix requires: for a keyword form, the Use must sit inside the VALUE span of the
// keyword_argument whose NAME equals the recognizer's `data_param` (`"s"` for `html.escape`).

#[test]
fn python_keyword_label_use_is_not_a_sanitizer_transition() {
    // The tainted variable is named `s` — the SAME text as `html.escape`'s data-parameter name.
    // `html.escape(s=other)` passes untainted `other` as the data value; the only "s"-shaped Use
    // near the call is the keyword LABEL itself, not a reference to the tainted variable. Never
    // Sanitized. Since #1085 (Python use-role check) the label is no Use at all, so `s` has no
    // path to the sink: NotReached (it was Reached only through the label's false edge).
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    s = input()\n    other = 'x'\n    safe = html.escape(s=other)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::NotReached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

#[test]
fn python_tainted_non_data_kwarg_is_not_a_sanitizer_transition() {
    // `html.escape(quote=quote, s=other)` — the tainted value flows into `quote`, the CONFIG kwarg
    // (controls quote-character escaping), not `s`, the data kwarg. `other` (the actual `s=` value)
    // is untainted. The sanitizer transform never runs on the tainted value on this path.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    quote = input()\n    other = 'x'\n    safe = html.escape(quote=quote, s=other)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

// --- P14 Stage B: sanitizer contract survives interprocedural descent ----------------------

#[test]
fn sanitize_then_pass_across_descent_is_sanitized() {
    // The sanitizer transition (`safe = html.escape(user)`) is INTRA-caller; `safe` is then passed
    // across an Exact-gated descent into `g`, which sinks the (now-sanitized) parameter directly.
    // The transition is provable independent of the descent hop, so the verdict must stay Sanitized.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    safe = html.escape(user)\n    g(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert_eq!(source.sanitized_by.len(), 1, "{:?}", source.sanitized_by);
    assert_eq!(source.sanitized_by[0].callee_text, "html.escape");
    assert_eq!(
        source.descent_depth, 1,
        "the winning witness chain crosses exactly one descent hop"
    );

    let graph = evidence.graph.as_ref().expect("witness graph");
    assert!(
        graph.edges.iter().any(|e| e.kind == "CallDescent"),
        "witness graph must retain the descent edge alongside the sanitizer step: {:?}",
        graph.edges
    );
}

#[test]
fn callee_body_sanitizer_bypass_stays_reached() {
    // `g` sanitizes its param into an unused local (`safe = html.escape(p)`) but sinks the RAW `p`
    // directly. The sanitizer transition never runs on the value that reaches the sink, so the
    // verdict must stay Reached. This also pins that the arg->param `CallDescent` window itself is
    // never (mis)evaluated as a sanitizer transition.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    safe = html.escape(p)\n    sink(p)\n\ndef f():\n    user = input()\n    g(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 3,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
    assert_eq!(source.descent_depth, 1);
}

#[test]
fn python_keyword_data_arg_is_a_sanitizer_transition() {
    // `html.escape(s=user)` — the tainted value IS passed via the data kwarg by name. This is a
    // genuine sanitizer transition and must flip to Sanitized, symmetric with the positional form.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    safe = html.escape(s=user)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 4,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert_eq!(source.sanitized_by.len(), 1, "{:?}", source.sanitized_by);
    assert_eq!(source.sanitized_by[0].callee_text, "html.escape");
}

// --- P14 fix-wave BLOCKER: bypass-proven `Sanitized` (a `Sanitized` downgrade must be sound
// against every route to the sink, not just whichever first-enqueue-wins chain happened to reach
// it first). See src/reasoning/taint_reaches.rs's `witness_mode` and
// src/reasoning/sanitizer_walk.rs's `sanitizer_bypass_exclusions`. ---

#[test]
fn sanitizer_bypass_via_second_call_stays_reached() {
    // T-F1, THE regression pin. `g(safe)` is called before `g(raw)`; `g`'s single physical
    // parameter node is a confluence point, so first-enqueue-wins dedup means the ONLY witness
    // chain that can ever reach the sink winds through `safe` (the sanitized value) — but
    // `g(raw)` proves an actual, unsanitized route ALSO reaches the sink. Before this fix, the
    // sanitizer transition proven on the (sole, arbitrarily-selected) winning chain downgraded
    // the verdict to `Sanitized` even though `raw` bypasses it entirely: a false `Sanitized`.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    safe = html.escape(user)\n    raw = user\n    g(safe)\n    g(raw)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

#[test]
fn both_calls_sanitized_is_sanitized() {
    // T-F2: `g(safe1); g(safe2)` — BOTH arguments are, SEPARATELY, sanitizer outputs. Only ONE of
    // the two sanitizer transitions can ever appear on any single witness chain to `g`'s shared
    // parameter node (first-enqueue-wins), but excluding BOTH proven transitions (found by
    // scanning the whole first-parent tree, not just the winning chain) disconnects the sink
    // entirely — the verdict must be `Sanitized`.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    sink(p)\n\ndef f():\n    user = input()\n    safe1 = html.escape(user)\n    safe2 = html.escape(user)\n    g(safe1)\n    g(safe2)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert!(!source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

#[test]
fn callee_internal_sanitizer_covers_all_entries() {
    // T-F3: `g(a); g(b)` — two DIFFERENT callers reach `g`'s shared parameter, but the sanitizer
    // transition sits INSIDE `g`, downstream of the confluence node (`safe = html.escape(p);
    // sink(safe)`). Whichever caller wins the race, its flow still passes through the same proven
    // transition before the sink — cutting it disconnects every entry, so the verdict must be
    // `Sanitized`.
    let fixture = fixture(&[(
        "app.py",
        "def g(p):\n    safe = html.escape(p)\n    sink(safe)\n\ndef f():\n    a = input()\n    b = a\n    g(a)\n    g(b)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 3,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Sanitized);
    assert!(!source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

#[test]
fn intra_function_confluence_bypass_stays_reached() {
    // T-F4: the intra-function analogue of T-F1's hazard, with NO interprocedural descent
    // involved at all. `x = safe or raw` gives `x`'s Def node two same-line `Use` parents (`safe`
    // and `raw`) via `AssignmentPropagation` — a genuine confluence node, just like a shared
    // callee parameter. `safe` is sanitized; `raw` is the raw source value; first-enqueue-wins
    // means the ORIGINAL winning chain reaches `x` via `safe` (so the old chain-scoped check would
    // wrongly downgrade to `Sanitized`), but `raw`'s route bypasses the sanitizer just as `g(raw)`
    // does in T-F1. Verdict must stay Reached.
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    user = input()\n    safe = html.escape(user)\n    raw = user\n    x = safe or raw\n    sink(x)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
}

// --- P14 fix-wave 2 (fix-delta re-review, gpt-5.5 xhigh): the bypass re-walk must be
// verdict-classified with the three-valued `reachability_for_node_from_ordered` helper, not raw
// frontier membership; and `descent_depth` must describe whichever chain is actually displayed. ---

#[test]
fn sanitized_exact_plus_nameonly_boundary_stays_boundary_exited() {
    // W1: `a = A(); a.m(safe)` is an Exact-descendable call (constructor-typed receiver `a`)
    // whose argument is sanitized (`safe = html.escape(user)`); `obj.m(user)` is a SEPARATE,
    // NameOnly-backed call (untyped receiver `obj`, single-owner fallback) passing the RAW value
    // into the SAME method's parameter. The raw (unexcluded) walk reaches the sink only through
    // the Exact/sanitized route (the NameOnly hop is refused by the descent gate and recorded as
    // a boundary instead), so `raw_reachability == Reached` and the sanitizer transition is
    // proven on that one chain. Excluding it and re-walking leaves ONLY the NameOnly boundary
    // hop into `m`'s parameter — a residual that reaches a callee BOUNDARY, not a proven cut. The
    // truth is `BoundaryExited` (it outranks `Sanitized`); the pre-fix code tested raw frontier
    // membership only, saw the sink absent from the re-walk's frontier, and reported `Sanitized`.
    let fixture = fixture(&[(
        "app.py",
        "class A:\n    def m(self, p):\n        sink(p)\n\ndef f(obj):\n    user = input()\n    safe = html.escape(user)\n    a = A()\n    a.m(safe)\n    obj.m(user)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 3,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(
        source.reachability,
        Reachability::BoundaryExited,
        "a NameOnly residual boundary must not be reported as a proven Sanitized cut"
    );
    assert_eq!(source.reason, Some(prism::cpg::LossReason::NotExact));
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);
    assert_eq!(source.descent_depth, 0);
    assert!(evidence.warnings.iter().any(|warning| {
        matches!(
            &warning.kind,
            WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary { .. })
        )
    }));
}

#[test]
fn descent_depth_matches_displayed_bypass_chain() {
    // W2: `h(safe)` is a DIRECT, one-hop descent whose argument is sanitized; `w(raw)` reaches
    // the SAME sink (`h`'s parameter, via `w`'s own body forwarding to `h(p)`) through an extra
    // Exact wrapper hop — two `CallDescent` windows instead of one. The direct/sanitized route is
    // shorter, so it wins the original (unexcluded) first-parent chain to the sink — its
    // `descent_depth` is 1. Excluding the proven sanitizer transition and re-walking leaves ONLY
    // the wrapper route, which still reaches the sink (`Reached`, a genuine bypass) with
    // `descent_depth` 2. The witness graph is re-rendered along the bypass (wrapper) chain, so the
    // wire's `descent_depth` must describe THAT chain (2), not the original sanitized one (1).
    let fixture = fixture(&[(
        "app.py",
        "def h(p):\n    sink(p)\n\ndef w(p):\n    h(p)\n\ndef f():\n    user = input()\n    safe = html.escape(user)\n    raw = user\n    h(safe)\n    w(raw)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 8,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }]),
    )
    .expect("taint_reaches");

    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached);
    assert!(source.sanitized_by.is_empty(), "{:?}", source.sanitized_by);

    let graph = evidence.graph.as_ref().expect("witness graph");
    let displayed_descent_edges = graph
        .edges
        .iter()
        .filter(|e| e.kind == "CallDescent")
        .count();
    assert_eq!(
        source.descent_depth, displayed_descent_edges,
        "wire descent_depth must match the CallDescent edges of the DISPLAYED (bypass) witness graph"
    );
    assert_eq!(
        source.descent_depth, 2,
        "the displayed bypass chain routes through the wrapper (w -> h), not the direct sanitized call"
    );
}

// --- #2 return-flow taint (design v5) ---------------------------------------

fn assert_return_flow_reached(file: &str, src: &str, source_line: usize, sink_line: usize) {
    let fixture = fixture(&[(file, src)]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: file.into(),
            line: source_line,
        }],
        Some(&[SeedSpec::Loc {
            file: file.into(),
            line: sink_line,
        }]),
    )
    .expect("taint_reaches");
    let source = sink_source(&evidence);
    assert_eq!(source.reachability, Reachability::Reached, "{evidence:#?}");
    assert!(
        evidence
            .graph
            .as_ref()
            .is_some_and(|graph| graph.edges.iter().any(|edge| edge.kind == "ReturnFlow")),
        "the winning witness must contain ReturnFlow: {evidence:#?}"
    );
}

#[test]
fn return_flow_callee_internal_source_reaches_go_caller_lhs() {
    assert_return_flow_reached(
        "app.go",
        "package main\nfunc f() string {\n    s := read()\n    return s\n}\nfunc run() {\n    x := f()\n    sink(x)\n}\n",
        3,
        8,
    );
}

#[test]
fn return_flow_callee_internal_source_reaches_python_caller_lhs() {
    assert_return_flow_reached(
        "app.py",
        "def f():\n    s = read()\n    return s\n\ndef run():\n    x = f()\n    sink(x)\n",
        2,
        7,
    );
}

#[test]
fn return_flow_callee_internal_source_reaches_javascript_caller_lhs() {
    assert_return_flow_reached(
        "app.js",
        "function f() {\n  const s = read();\n  return s;\n}\nfunction run() {\n  const x = f();\n  sink(x);\n}\n",
        2,
        7,
    );
}

#[test]
fn return_flow_callee_internal_source_reaches_typescript_caller_lhs() {
    assert_return_flow_reached(
        "app.ts",
        "function f(): string {\n  const s = read();\n  return s;\n}\nfunction run(): void {\n  const x = f();\n  sink(x);\n}\n",
        2,
        7,
    );
}

#[test]
fn return_input_binary_expression_reaches_caller_lhs() {
    let fixture = fixture(&[(
        "app.py",
        "def f(user):\n    return user + 'x'\n\ndef run():\n    user = input()\n    value = f(user)\n    sink(value)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 7,
        }]),
    )
    .expect("taint_reaches");
    assert_eq!(sink_source(&evidence).reachability, Reachability::Reached);
    let graph = evidence.graph.as_ref().expect("witness graph");
    assert!(graph.edges.iter().any(|edge| edge.kind == "ReturnInput"));
    assert!(graph.edges.iter().any(|edge| edge.kind == "ReturnFlow"));
}

#[test]
fn return_flow_sanitizer_suppresses_assignment_shortcut_and_is_bypass_proven() {
    let fixture = fixture(&[(
        "app.py",
        "def f(user):\n    return html.escape(user)\n\ndef run():\n    user = input()\n    safe = f(user)\n    sink(safe)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 7,
        }]),
    )
    .expect("taint_reaches");
    let source = sink_source(&evidence);
    assert_eq!(
        source.reachability,
        Reachability::Sanitized,
        "{evidence:#?}"
    );
    assert_eq!(source.sanitized_by.len(), 1, "{evidence:#?}");
    assert_eq!(source.sanitized_by[0].callee_text, "html.escape");
}

#[test]
fn return_flow_python_keyword_label_is_not_a_semantic_return_input() {
    let fixture = fixture(&[(
        "app.py",
        "def target(*, s):\n    return 0\n\ndef f():\n    s = input()\n    other = clean()\n    return target(s=other)\n\ndef run():\n    value = f()\n    sink(value)\n",
    )]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 5,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 11,
        }]),
    )
    .expect("taint_reaches");
    assert_ne!(sink_source(&evidence).reachability, Reachability::Reached);
}

fn assert_nested_callable_return_does_not_escape(
    path: &str,
    source: &str,
    source_line: usize,
    sink_line: usize,
) {
    let fixture = fixture(&[(path, source)]);
    let evidence = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: path.into(),
            line: source_line,
        }],
        Some(&[SeedSpec::Loc {
            file: path.into(),
            line: sink_line,
        }]),
    )
    .expect("taint_reaches");
    assert_ne!(
        sink_source(&evidence).reachability,
        Reachability::Reached,
        "a nested callable's return must not become the outer function's return: {evidence:#?}"
    );
}

#[test]
fn return_flow_go_func_literal_return_is_fenced_from_outer_function() {
    assert_nested_callable_return_does_not_escape(
        "app.go",
        "package main\nfunc f() string {\n    s := read()\n    g := func() string { return s }\n    _ = g\n    return \"safe\"\n}\nfunc run() {\n    x := f()\n    sink(x)\n}\n",
        3,
        10,
    );
}

#[test]
fn return_flow_rust_async_block_return_is_fenced_from_outer_function() {
    assert_nested_callable_return_does_not_escape(
        "app.rs",
        "fn f() -> String {\n    let s = source();\n    let _future = async { return s; };\n    return safe();\n}\nfn run() {\n    let x = f();\n    sink(x);\n}\n",
        2,
        8,
    );
}

#[test]
fn return_flow_javascript_arrow_return_is_fenced_from_outer_function() {
    assert_nested_callable_return_does_not_escape(
        "app.js",
        "function f() {\n  const s = read();\n  const g = () => { return s; };\n  return \"safe\";\n}\nfunction run() {\n  const x = f();\n  sink(x);\n}\n",
        2,
        8,
    );
}

#[test]
fn return_literal_synthetic_is_not_source_seedable() {
    let fixture = fixture(&[(
        "app.py",
        "def f():\n    return 0\n\ndef run():\n    value = f()\n    sink(value)\n",
    )]);
    let error = taint_reaches(
        &fixture.session,
        &[SeedSpec::Loc {
            file: "app.py".into(),
            line: 2,
        }],
        Some(&[SeedSpec::Loc {
            file: "app.py".into(),
            line: 6,
        }]),
    )
    .expect_err("a return-value synthetic must never resolve as a source seed");
    assert!(matches!(error, QueryError::SymbolNotFound { .. }));
}
