//! The final stage keeps earlier witnesses, including ordinary whole-container reads.

use super::taint_reaches_test::fixture;
use prism::navigation::types::{GraphPayload, Reachability};
use prism::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches};

const SHORTCUT: &str = r#"package p
func f(v string, ok bool) {
    s := v
    m := map[string]string{}
    m["k"] = s
    var picked any
    if ok {
        a := s + "a"
        b := a + "b"
        c := b + "c"
        picked = c
    } else {
        picked = m
    }
    sink(picked)
}
func sink(v any) {}
"#;

fn witness(files: &[(&str, &str)], file: &str, source: usize, sink: usize) -> GraphPayload {
    let fx = fixture(files);
    let at = |line| SeedSpec::Loc {
        file: file.into(),
        line,
    };
    let answer = taint_reaches(&fx.session, &[at(source)], Some(&[at(sink)])).unwrap();
    assert!(answer
        .reasoning
        .unwrap()
        .per_sink
        .iter()
        .any(|sink| { sink.reachability == Reachability::Reached }));
    answer.graph.expect("reached witness")
}

#[test]
fn go_element_stage_preserves_the_longer_existing_witness() {
    let control = SHORTCUT.replace(r#"m["k"] = s"#, "          ");
    let original = witness(&[("a.go", &control)], "a.go", 3, 15);
    assert!(original
        .nodes
        .iter()
        .any(|node| node.location.start_line == 10));
    assert_eq!(witness(&[("a.go", SHORTCUT)], "a.go", 3, 15), original);
}

#[test]
fn go_element_stage_leaves_literal_and_other_language_edges_ordinary() {
    let literal = r#"package p
func f(v string) {
    s := v
    m := []string{s}
    m[0] = "x"
    sink(m)
}
func sink(v any) {}
"#;
    let control = literal.replace(r#"m[0] = "x""#, "          ");
    let original = witness(&[("literal.go", &control)], "literal.go", 3, 6);
    assert!(original
        .nodes
        .iter()
        .any(|node| node.location.start_line == 4));
    assert_eq!(
        witness(&[("literal.go", literal)], "literal.go", 3, 6),
        original
    );

    // Main already has d.[] -> d in Python, with the same label as Go's new edge.
    let py = "def f(v):\n    s = v\n    d = {}\n    d[\"a\"] = s\n    sink(d)\n";
    let fx = fixture(&[("a.go", literal), ("p.py", py)]);
    let cpg = fx.session.index.cpg();
    let root = cpg
        .nodes_at("p.py", 2)
        .into_iter()
        .find(|&n| {
            cpg.to_var_location(n).is_some_and(|at| {
                at.path.base == "s" && at.kind == prism::data_flow::VarAccessKind::Def
            })
        })
        .unwrap();
    let sink = cpg
        .nodes_at("p.py", 5)
        .into_iter()
        .find(|&n| cpg.to_var_location(n).is_some_and(|at| at.path.base == "d"))
        .unwrap();
    let trace = cpg.taint_trace_nodes(&[root], None);
    assert!(trace.frontier_by_root[&root].contains(&sink));
    assert!(!trace.added.contains(root, sink));
}
