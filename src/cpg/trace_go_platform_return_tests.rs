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
fn platform_second_return_is_pinned_for_1201() {
    let source = fixture!("second/a.go");
    let rows = [
        ("a", source),
        ("t_linux", fixture!("second/t_linux.go")),
        ("t_windows", fixture!("second/t_windows.go")),
    ];
    let files = parse_files(Language::Go, &rows, "go");
    let cpg = CodePropertyGraph::build(&files);
    let case = Case { files, cpg };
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
    assert_eq!(
        reached,
        BTreeSet::from([23, 24]),
        "#1201: a pool return cannot cross the second return"
    );
}
