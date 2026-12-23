//! #891: demoting a cross-file `free_single` hit to NameOnly adds no data-flow edge. Main's
//! Exact hit seeded the new-source guard from the literal argument `{a: x}`, which suppressed
//! the local `x` Def -> `observe(x)` Use edge of an earlier formal; the demotion keeps that seed.
use prism::{
    ast::ParsedFile,
    cpg::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess},
    languages::Language,
};
use std::collections::BTreeMap;

/// Local Def -> Use edges of `x` inside `start` of `app.js`, and edges leaving `x` into `lib.js`.
fn x_edges(app: &str) -> (usize, usize) {
    let lib = "export const fixed = (p) => {\n  use(p.a);\n};\n";
    let files: BTreeMap<_, _> = [("lib.js", lib), ("app.js", app)]
        .into_iter()
        .map(|(p, s)| {
            (
                p.to_string(),
                ParsedFile::parse(p, s, Language::JavaScript).unwrap(),
            )
        })
        .collect();
    let cpg = CodePropertyGraph::build(&files);
    let (mut local, mut foreign) = (0, 0);
    for e in cpg.graph.edge_indices() {
        if !matches!(cpg.graph[e], CpgEdge::DataFlow(_)) {
            continue;
        }
        let (a, b) = cpg.graph.edge_endpoints(e).unwrap();
        if let (
            CpgNode::Variable {
                file,
                path,
                access: VarAccess::Def,
                ..
            },
            CpgNode::Variable {
                file: to,
                access: VarAccess::Use,
                ..
            },
        ) = (cpg.node(a), cpg.node(b))
        {
            if file == "app.js" && path.to_string() == "x" {
                if to == "app.js" {
                    local += 1;
                } else {
                    foreign += 1;
                }
            }
        }
    }
    (local, foreign)
}

#[test]
fn the_demoted_literal_hit_keeps_the_guard_seed_and_adds_no_edge() {
    // One statement per line: the DFG keeps one Use per path and line, so on a single line
    // the literal's `x` Use has no incoming edge and the guard's reverse walk cannot reach
    // the formal.
    let (local, foreign) =
        x_edges("export const start = x => {\n  observe(x);\n  fixed({a: x});\n};\n");
    assert_eq!(
        (local, foreign),
        (0, 0),
        "local Def->Use edge restored or foreign edge added"
    );
}
