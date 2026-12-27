//! A Go parameter list declares its names, it does not read them (#1310): complete programs with
//! the verdict of one walk and every data-flow edge with its label.
//!
//! `tests/fixtures/param_read.json` holds them. `before` is the verdict and `removed` the edges
//! of the tree without the rule; `after` and `edges_after` are the answers checked here. Names
//! that start `later slice:` are languages where the fault stays.

use super::taint_reaches_test::fixture;
use prism::cpg::{CpgEdge, CpgNode, VarAccess};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use serde::Deserialize;

/// Line, name and access of both ends, then confidence and doubt.
type Edge = (usize, String, String, usize, String, String, String, String);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Program {
    name: String,
    file: String,
    source: String,
    seed_line: usize,
    sink_line: usize,
    before: String,
    after: String,
    removed: Vec<Edge>,
    edges_after: Vec<Edge>,
}

fn end(node: &CpgNode) -> (usize, String, String) {
    let CpgNode::Variable {
        line, path, access, ..
    } = node
    else {
        panic!("a data-flow edge off the variables: {node:?}");
    };
    let access = match access {
        VarAccess::Def => "def",
        VarAccess::Use => "use",
    };
    (*line, path.to_string(), access.to_string())
}

/// The verdict of the walk from the seed line to the sink line, and every data-flow edge.
fn answer(program: &Program) -> (String, Vec<Edge>) {
    let fixture = fixture(&[(&program.file, &program.source)]);
    let graph = &fixture.session.index.cpg().graph;
    let mut edges: Vec<Edge> = graph
        .edge_indices()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(label) = &graph[edge] else {
                return None;
            };
            let (from, to) = graph.edge_endpoints(edge).unwrap();
            let (from, to) = (end(&graph[from]), end(&graph[to]));
            Some((
                from.0,
                from.1,
                from.2,
                to.0,
                to.1,
                to.2,
                label.level().to_string(),
                label.doubt_spelling().unwrap_or_default().to_string(),
            ))
        })
        .collect();
    edges.sort();
    let at = |line| SeedSpec::Loc {
        file: program.file.clone(),
        line,
    };
    let evidence = taint_reaches(
        &fixture.session,
        &[at(program.seed_line)],
        Some(&[at(program.sink_line)]),
    )
    .unwrap_or_else(|error| panic!("{}: {error:?}", program.name));
    let summary = evidence.reasoning.expect("reasoning summary");
    let verdict = summary
        .reachability
        .map_or_else(|| "-".to_string(), |verdict| format!("{verdict:?}"));
    (verdict, edges)
}

#[test]
fn a_parameter_list_declares_its_names() {
    let all: Vec<Program> =
        serde_json::from_str(include_str!("../fixtures/param_read.json")).expect("fixture");
    assert_eq!(all.len(), 39);
    assert_eq!(all.iter().filter(|p| !p.removed.is_empty()).count(), 22);
    assert_eq!(all.iter().filter(|p| p.before != p.after).count(), 12);
    let mut wrong = Vec::new();
    for program in &all {
        let (verdict, edges) = answer(program);
        let mut expected = program.edges_after.clone();
        expected.sort();
        if edges != expected {
            let missing: Vec<_> = expected.iter().filter(|e| !edges.contains(e)).collect();
            let extra: Vec<_> = edges.iter().filter(|e| !expected.contains(e)).collect();
            wrong.push(format!(
                "{}: edges: missing {missing:?}, extra {extra:?}, {} for {}",
                program.name,
                edges.len(),
                expected.len()
            ));
        }
        if verdict != program.after {
            wrong.push(format!(
                "{}: verdict {verdict} for {}",
                program.name, program.after
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
