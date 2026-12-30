use super::*;

macro_rules! fixture {
    ($path:literal) => {
        include_str!(concat!("../../tests/fixtures/go_platform_methods/", $path))
    };
}

#[test]
fn platform_bodies_share_the_return_limit_by_declaring_type() {
    let source = fixture!("p23/a.go");
    let rows = [
        ("a", source),
        ("t_linux", fixture!("p23/t_linux.go")),
        ("t_windows", fixture!("p23/t_windows.go")),
        ("t_darwin", fixture!("p23/t_darwin.go")),
        ("t_freebsd", fixture!("p23/t_freebsd.go")),
    ];
    for extra_types in [0, 3] {
        let mut extended = source.replace(
            r#"func (*G) Name23() string { return "" }"#,
            r#"func (*G) Name23() string {
 origin := "value"
 return origin
}"#,
        );
        for name in ["D", "E", "F"].into_iter().take(extra_types) {
            extended.push_str(&format!(
                "\ntype {name} struct{{}}\nfunc ({name}) Do23() {{}}\nfunc ({name}) Name23() string {{ return \"\" }}\n"
            ));
        }
        let mut rows = rows;
        rows[0].1 = &extended;
        let files = parse_files(Language::Go, &rows, "go");
        let cpg = CodePropertyGraph::build(&files);
        let case = Case { files, cpg };
        let caller = case
            .cpg
            .call_graph
            .calls
            .values()
            .flatten()
            .find(|site| site.caller.name == "Flow" && site.callee_name == "Name23")
            .unwrap();
        let targets = case.cpg.call_graph.resolve_call_site_full(caller).resolved;
        assert_eq!(targets.len(), 6 + extra_types);
        assert_eq!(
            case.cpg
                .return_flow_stats
                .return_flow_skipped_go_target_limit,
            usize::from(extra_types > 0)
        );
        if extra_types == 0 {
            assert_eq!(case.cpg.return_flow_stats.return_flow_edges, 6);
            let root = case.def(&extended, "origin :=", 0);
            let sink = case.use_(&extended, "println(result)", 8);
            let trace = case.walk(true, true, &[root]);
            assert!(
                trace.in_frontier(sink),
                "the assigned return reaches the sink"
            );
        }
    }
}

#[test]
fn platform_second_return_preserves_the_previous_target_on_each_route() {
    let source = fixture!("second/a.go");
    let field = source
        .replace(
            "\ntype T struct{ id int }",
            "type Box struct{ i I }\ntype T struct{ id int }",
        )
        .replace("func inner(i I)", "func (b Box) inner()")
        .replace("i.ID()", "b.i.ID()")
        .replace("func outer(i I)", "func outer(b Box)")
        .replace("inner(i)", "b.inner()");
    let embedded = source
        .replace(
            "\ntype T struct{ id int }",
            "type Box struct{ I }\ntype T struct{ id int }",
        )
        .replace("(i I)", "(b Box)")
        .replace("i.ID()", "b.ID()")
        .replace("inner(i)", "inner(b)");
    let local = source.replace("x := i.ID()", "var local I = i; x := local.ID()");
    let assertion = source
        .replace(
            "\ntype T struct{ id int }",
            "type Any interface{}\ntype T struct{ id int }",
        )
        .replace("(i I)", "(i Any)")
        .replace("i.ID()", "i.(I).ID()");
    let routes = [
        ("parameter", source),
        ("field", &field),
        ("embedded interface", &embedded),
        ("local", &local),
        ("assertion", &assertion),
    ];
    for (route, source) in routes {
        second_return(route, source, "", 2, Some(10), &[23, 24, 28, 29, 30]);
    }
}

#[test]
fn platform_second_return_requires_a_previous_singleton() {
    let source = fixture!("second/a.go");
    let second_target = "\ntype Other struct{ I }\nfunc (Other) ID() int { return 0 }\n";
    let two = format!("{source}{second_target}");
    second_return(
        "two previous targets including a promoted satisfier",
        &two,
        "",
        3,
        None,
        &[23, 24],
    );
    let none = source.replace("func (g *G) Stop() {}", "");
    second_return(
        "no previous target",
        &none,
        "\nfunc (*G) Stop() {}\n",
        2,
        None,
        &[23, 24],
    );

    let promoted = source
        .replace(
            "type G struct{ id int }",
            "type G struct{ id int; Stopper }",
        )
        .replace("func (g *G) Stop() {}", "type Stopper interface{ Stop() }");
    second_return(
        "sole previous promoted satisfier",
        &promoted,
        "",
        2,
        Some(10),
        &[23, 24, 28, 29, 30],
    );
}

#[test]
fn platform_second_return_keeps_only_the_previous_target_above_five_types() {
    let mut source = fixture!("second/a.go").to_owned();
    let mut platform_methods = String::new();
    for name in ["U", "V", "W", "X"] {
        source.push_str(&format!(
            "\ntype {name} struct{{}}\nfunc ({name}) ID() int {{ return 0 }}\n"
        ));
        platform_methods.push_str(&format!("\nfunc ({name}) Stop() {{}}\n"));
    }
    second_return(
        "six types",
        &source,
        &platform_methods,
        6,
        Some(10),
        &[23, 24, 28, 29, 30],
    );
}

fn second_return(
    row: &str,
    source: &str,
    platform_methods: &str,
    targets: usize,
    preserved_line: Option<usize>,
    expected: &[usize],
) {
    let linux = format!("{}{platform_methods}", fixture!("second/t_linux.go"));
    let windows = format!("{}{platform_methods}", fixture!("second/t_windows.go"));
    let files = parse_files(
        Language::Go,
        &[("a", source), ("t_linux", &linux), ("t_windows", &windows)],
        "go",
    );
    let cpg = CodePropertyGraph::build(&files);
    let case = Case { files, cpg };
    let graph = &case.cpg.call_graph;
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "inner" && site.callee_name == "ID")
        .unwrap();
    let outcome = graph.resolve_call_site_binding(site);
    assert_eq!(outcome.resolved.len(), targets, "{row}");
    assert_eq!(
        outcome
            .preserved_returns
            .ordinary
            .map(|target| target.start_line),
        preserved_line,
        "{row}"
    );
    assert_eq!(
        case.cpg
            .return_flow_stats
            .return_flow_skipped_go_target_limit,
        usize::from(targets > 5),
        "{row}"
    );
    let roots: Vec<_> = case
        .cpg
        .graph
        .node_indices()
        .filter(|&id| {
            matches!(case.cpg.node(id), CpgNode::Variable { file, line: 11, access: VarAccess::Use, .. }
                if file == "a.go")
        })
        .collect();
    assert!(!roots.is_empty());
    let trace = case.walk(true, true, &roots);
    let reached: BTreeSet<_> = trace
        .frontier_by_root
        .values()
        .flatten()
        .map(|&id| case.cpg.node(id))
        .filter(|node| node.file() == "a.go" && node.line() != 11)
        .map(CpgNode::line)
        .collect();
    assert_eq!(reached, expected.iter().copied().collect(), "{row}");
}

#[test]
fn platform_embedded_interface_keeps_former_returns() {
    let embedded = fixture!("second/a.go")
        .replace(
            "\ntype T struct{ id int }",
            "type Box struct{ I }\ntype T struct{ id int }",
        )
        .replace("(i I)", "(b Box)")
        .replace("i.ID()", "b.ID()")
        .replace("inner(i)", "inner(b)");
    let own_called = embedded
        .replace(
            "type G struct{ id int }",
            "type G struct{ id int; Stopper }",
        )
        .replace("func (g *G) Stop() {}", "type Stopper interface{ Stop() }");
    let promoted_called = embedded
        .replace("type G struct{ id int }", "type Base struct{ id int }")
        .replace("(g *G) ID()", "(g *Base) ID()")
        .replace(
            "func (g *G) Stop() {}",
            "type G struct{ Base }; func (g *G) Stop() {}",
        );
    let sole_direct =
        format!("{embedded}\ntype Other struct{{ I }}\nfunc (Other) ID() int {{ return 0 }}\n");

    let mut failures = Vec::new();
    for (row, source, targets) in [
        ("own ID, promoted Stop", own_called, 2),
        ("promoted ID, own Stop", promoted_called, 2),
        ("several previous targets, sole direct", sole_direct, 3),
    ] {
        let files = parse_files(
            Language::Go,
            &[
                ("a", &source),
                ("t_linux", fixture!("second/t_linux.go")),
                ("t_windows", fixture!("second/t_windows.go")),
            ],
            "go",
        );
        let mut case = Case {
            cpg: CodePropertyGraph::build(&files),
            files,
        };
        let roots = case.cpg.graph.node_indices().filter(|&id| {
            matches!(case.cpg.node(id), CpgNode::Variable { file, line: 11, access: VarAccess::Use, .. }
                if file == "a.go")
        }).collect::<Vec<_>>();
        assert!(!roots.is_empty());
        let trace = case.walk(true, true, &roots);
        let reached = trace
            .frontier_by_root
            .values()
            .flatten()
            .map(|&id| case.cpg.node(id))
            .filter(|node| node.file() == "a.go" && node.line() != 11)
            .map(CpgNode::line)
            .collect::<BTreeSet<_>>();
        if reached != BTreeSet::from([23, 24, 28, 29, 30]) {
            failures.push(format!("{row}: reached {reached:?}"));
        }

        let graph = &mut case.cpg.call_graph;
        let site = graph
            .calls
            .values()
            .flatten()
            .find(|site| site.caller.name == "inner" && site.callee_name == "ID")
            .unwrap()
            .clone();
        for route in ["concrete receiver", "S4 fallback"] {
            if route == "S4 fallback" {
                // Force the legacy S4 route while keeping the embedded-interface index.
                graph
                    .go_declaration_kind_index
                    .retain(|owner, _| owner.name != "Box");
            }
            let outcome = graph.resolve_call_site_binding(&site);
            assert_eq!(outcome.resolved.len(), targets, "{row}, {route}");
            let preserved = outcome
                .preserved_returns
                .ordinary
                .map(|target| target.start_line);
            if preserved != Some(10) {
                failures.push(format!("{row}, {route}: preserved {preserved:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn platform_return_limit_distinguishes_external_test_package() {
    let mut production = "package p\ntype I interface{ M(int) int }\n".to_owned();
    for name in ["T", "U1", "U2", "U3", "U4"] {
        production.push_str(&format!(
            "type {name} struct{{}}\nfunc ({name}) M(x int) int {{ return x }}\n"
        ));
    }
    let external = "package p_test\nimport \"mod/p\"\ntype T struct{}\nfunc (T) M(x int) int { return x }\nfunc use(i p.I) int { v := i.M(1); return v }";
    let files = parse_files(
        Language::Go,
        &[("p/iface", &production), ("p/ext_test", external)],
        "go",
    );
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("go.mod"), "module mod\n\ngo 1.22\n").unwrap();
    let inputs = crate::repo_loader::scope_graph_build_inputs(repo.path(), &files);
    let cpg =
        CodePropertyGraph::build_enriched_with_scope_graph_inputs(&files, None, Some(&inputs));
    let graph = &cpg.call_graph;
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "use" && site.callee_name == "M")
        .unwrap();
    let outcome = graph.resolve_call_site_binding(site);
    assert_eq!(outcome.resolved.len(), 6);
    let mut count_graph = graph.clone();
    for clause in [Some("p_test"), Some(""), None] {
        match clause {
            Some(clause) => {
                count_graph
                    .go_file_profiles
                    .get_mut("p/ext_test.go")
                    .unwrap()
                    .package_clause = clause.into()
            }
            None => {
                count_graph.go_file_profiles.remove("p/ext_test.go");
            }
        }
        let pool = crate::cpg::go_returns::ReturnPool::classify(
            &count_graph,
            &files["p/ext_test.go"],
            Some(site),
            &outcome.resolved,
            &outcome.preserved_returns,
        );
        assert!(
            matches!(
                pool,
                crate::cpg::go_returns::ReturnPool::Skipped(
                    crate::cpg::go_returns::Skipped::GoTargetLimit
                )
            ),
            "clause {clause:?}"
        );
    }
}
