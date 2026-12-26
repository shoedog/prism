//! What a `new C()` link (#892) must not change. The link stays outside `CallGraph::calls`
//! and `callers`, so these texts were written on the base and hold on the head: the two
//! maps, the ordinary dump rows, `ego`, the graph, a taint walk and the review findings.

use crate::js_constructor_support::*;
use prism::navigation::{queries, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::slice::SliceConfig;
use prism_review::api::{parse_algorithms, review, AlgorithmParams, ReviewOptions};

fn section(out: &mut String, title: &str, mut lines: Vec<String>, sort: bool) {
    if sort {
        lines.sort();
    }
    out.push_str(&format!("== {title}\n"));
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

fn call_maps(s: &NavigationSession, out: &mut String) {
    let cg = s.index.call_graph();
    let calls = cg
        .calls
        .iter()
        .flat_map(|(id, sites)| {
            sites
                .iter()
                .map(move |site| format!("{id:?} {}", json(site)))
        })
        .collect();
    section(out, "calls", calls, false);
    let callers = cg
        .callers
        .iter()
        .flat_map(|(name, sites)| {
            sites
                .iter()
                .map(move |site| format!("{name} {}", json(site)))
        })
        .collect();
    section(out, "callers", callers, false);
    let dump = queries::call_site_dump(cg)
        .iter()
        .filter(|r| r["record_kind"] == "call_site")
        .map(|r| r.to_string())
        .collect();
    section(out, "dump call_site", dump, false);
}

fn graph(s: &NavigationSession, out: &mut String) {
    let cpg = s.index.cpg();
    let nodes = cpg.graph.node_weights().map(|n| format!("{n:?}")).collect();
    section(out, "graph nodes", nodes, true);
    let edges = cpg
        .graph
        .edge_indices()
        .map(|e| {
            let (a, b) = cpg.graph.edge_endpoints(e).unwrap();
            format!(
                "{:?} -> {:?} {:?}",
                cpg.graph[a], cpg.graph[b], cpg.graph[e]
            )
        })
        .collect();
    section(out, "graph edges", edges, true);
}

fn review_findings(files: Files, changed: &str, out: &mut String) {
    let dir = tempfile::tempdir().unwrap();
    write_tree(dir.path(), files);
    let src = files.iter().find(|(name, _)| *name == changed).unwrap().1;
    let lines: Vec<&str> = src.lines().collect();
    let mut diff = format!(
        "--- /dev/null\n+++ b/{changed}\n@@ -0,0 +1,{} @@\n",
        lines.len()
    );
    for line in &lines {
        diff.push_str(&format!("+{line}\n"));
    }
    let outcome = review(
        &ReviewOptions::new(dir.path()),
        &diff,
        &parse_algorithms("review").unwrap(),
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    )
    .unwrap();
    assert!(outcome.run.errors.is_empty(), "{:?}", outcome.run.errors);
    let findings = outcome.run.findings.iter().map(json).collect();
    section(out, "review findings", findings, false);
    let blocks = outcome
        .run
        .results
        .iter()
        .map(|r| format!("{:?} {}", r.algorithm, json(&r.blocks)))
        .collect();
    section(out, "review blocks", blocks, false);
}

/// Everything a link could reach if it were in the graph.
fn snapshot(files: Files, changed: &str, seed_line: Option<usize>, ego: &str) -> String {
    let s = session(files);
    let mut out = String::new();
    call_maps(&s, &mut out);
    let ego = queries::ego_graph(
        &s,
        Some(ego),
        Some(changed),
        None,
        2,
        &["Call", "Return", "DataFlow", "ControlFlow", "Contains"],
    )
    .unwrap();
    section(&mut out, "ego", vec![json(&ego)], false);
    graph(&s, &mut out);
    if let Some(line) = seed_line {
        let walk = taint_reaches(
            &s,
            &[SeedSpec::Loc {
                file: changed.into(),
                line,
            }],
            None,
        );
        let walk = match walk {
            Ok(evidence) => json(&evidence),
            Err(e) => format!("error {e:?}"),
        };
        section(&mut out, "taint walk", vec![walk], false);
    }
    review_findings(files, changed, &mut out);
    out
}

/// The second program of the plan: the seeds of its line must keep the use `Box.name`.
const NAME: &str = "import { Box } from './box.mjs';
function direct() {
  new Box(); console.log(Box.name);
}
direct();
";

#[test]
fn a_linked_call_changes_nothing_outside_navigation_callers_and_callees() {
    let actual = snapshot(FIRST_FILES, "main.mjs", None, "direct");
    assert_eq!(actual, include_str!("js_constructor_unchanged/first.txt"));
}

#[test]
fn the_seeds_of_a_line_with_new_keep_their_uses() {
    let actual = snapshot(&[BOX, ("main.mjs", NAME)], "main.mjs", Some(3), "direct");
    assert_eq!(actual, include_str!("js_constructor_unchanged/name.txt"));
}

#[test]
fn a_python_program_with_a_class_is_unchanged_in_everything() {
    let files: Files = &[
        (
            "box.py",
            "class Box:\n    def __init__(self, v):\n        self.v = v\n",
        ),
        (
            "main.py",
            "from box import Box\n\n\ndef direct(x):\n    b = Box(x)\n    print(b.v)\n\n\ndirect(input())\n",
        ),
    ];
    let mut actual = snapshot(files, "main.py", Some(5), "direct");
    let s = session(files);
    let stats = queries::call_stats(s.index.call_graph());
    section(&mut actual, "call stats", vec![stats.to_string()], false);
    let callees = queries::callees(&s, Some("direct"), Some("main.py"), None, 2).unwrap();
    section(&mut actual, "callees", vec![json(&callees)], false);
    assert_eq!(actual, include_str!("js_constructor_unchanged/python.txt"));
}
