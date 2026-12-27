//! Go arguments that hand their value on without being the bare actual (#1223): complete programs
//! with their data-flow edges, the verdict of one walk and the answer for each occurrence.
//!
//! `tests/fixtures/FIXTURES-go-arg-forms-2.json` holds the converted (`f(T(x))`) and the spread
//! (`f(a, xs...)`) arguments. `before`/`occurrences_before` are the answers of the tree without
//! the edges of `added`, which are the spread edges; `after`/`occurrences_after`/`edges_after`
//! are the answers checked here. The programs are loaded from disk: without the inventory of a
//! directory no predeclared name is proved.

use prism::cpg::{CpgEdge, CpgNode, VarAccess};
use prism::navigation::types::SymbolRef;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

/// One end of an edge: file, owner (`name@line`), path, access, first and last byte.
type End = (String, String, String, String, usize, usize);
/// One edge as a row of the fixture: both ends, the confidence and the doubt.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    from_file: String,
    from_owner: String,
    from_path: String,
    from_access: String,
    from_start: usize,
    from_end: usize,
    to_file: String,
    to_owner: String,
    to_path: String,
    to_access: String,
    to_start: usize,
    to_end: usize,
    confidence: String,
    doubt: String,
}

/// A source and a sink occurrence (path, access, first and last byte) and their answer.
type Occurrence = (
    String,
    String,
    usize,
    usize,
    String,
    String,
    usize,
    usize,
    String,
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Program {
    name: String,
    files: BTreeMap<String, String>,
    seed: (String, usize),
    sink: (String, usize),
    before: String,
    after: String,
    occurrences_before: Vec<Occurrence>,
    occurrences_after: Vec<Occurrence>,
    added: Vec<Edge>,
    edges_after: Vec<Edge>,
}

struct Answer {
    edges: Vec<Edge>,
    verdict: String,
    occurrences: Vec<Occurrence>,
}

fn end(node: &CpgNode) -> Option<End> {
    let CpgNode::Variable {
        file,
        function,
        function_start_line,
        path,
        access,
        start_byte,
        end_byte,
        ..
    } = node
    else {
        return None;
    };
    Some((
        file.clone(),
        format!("{function}@{function_start_line}"),
        path.to_string(),
        match access {
            VarAccess::Def => "def",
            VarAccess::Use => "use",
        }
        .to_string(),
        *start_byte,
        *end_byte,
    ))
}

fn answer(program: &Program) -> Answer {
    let dir = tempfile::tempdir().unwrap();
    for (file, source) in &program.files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    let session = NavigationSession { repo, index };

    let graph = &session.index.cpg().graph;
    let mut edges = Vec::new();
    for edge in graph.edge_indices() {
        let CpgEdge::DataFlow(label) = &graph[edge] else {
            continue;
        };
        let (from, to) = graph.edge_endpoints(edge).unwrap();
        let (Some(a), Some(b)) = (end(&graph[from]), end(&graph[to])) else {
            panic!(
                "{}: a data-flow edge off the variables: {:?} -> {:?}",
                program.name, graph[from], graph[to]
            );
        };
        edges.push(Edge {
            from_file: a.0,
            from_owner: a.1,
            from_path: a.2,
            from_access: a.3,
            from_start: a.4,
            from_end: a.5,
            to_file: b.0,
            to_owner: b.1,
            to_path: b.2,
            to_access: b.3,
            to_start: b.4,
            to_end: b.5,
            confidence: label.level().to_string(),
            doubt: label.doubt_spelling().unwrap_or_default().to_string(),
        });
    }
    edges.sort();

    let at = |(file, line): &(String, usize)| SeedSpec::Loc {
        file: file.clone(),
        line: *line,
    };
    let evidence = taint_reaches(&session, &[at(&program.seed)], Some(&[at(&program.sink)]))
        .unwrap_or_else(|error| panic!("{}: {error:?}", program.name));
    let summary = evidence.reasoning.expect("reasoning summary");
    let part = |symbol: &SymbolRef| match symbol {
        SymbolRef::Variable {
            path,
            access,
            start_byte,
            end_byte,
            ..
        } => (path.clone(), access.clone(), *start_byte, *end_byte),
        other => panic!("{}: {other:?} is no occurrence", program.name),
    };
    let mut occurrences = Vec::new();
    for sink in &summary.per_sink {
        let to = part(&sink.sink);
        for result in &sink.sources {
            let from = part(&result.source);
            occurrences.push((
                from.0,
                from.1,
                from.2,
                from.3,
                to.0.clone(),
                to.1.clone(),
                to.2,
                to.3,
                format!("{:?}", result.reachability),
            ));
        }
    }
    occurrences.sort();
    Answer {
        edges,
        verdict: summary
            .reachability
            .map_or_else(|| "-".to_string(), |verdict| format!("{verdict:?}")),
        occurrences,
    }
}

fn sorted<T: Ord + Clone>(rows: &[T]) -> Vec<T> {
    let mut rows = rows.to_vec();
    rows.sort();
    rows
}

/// Every program of one fixture file: all its edges, the verdict and each occurrence.
fn check(json: &str, programs: usize, gaining: usize, verdicts: usize, occurrences: usize) {
    let all: Vec<Program> = serde_json::from_str(json).expect("fixture");
    assert_eq!(all.len(), programs);
    let count = |keep: &dyn Fn(&Program) -> bool| all.iter().filter(|p| keep(p)).count();
    assert_eq!(count(&|p| !p.added.is_empty()), gaining);
    assert_eq!(count(&|p| p.before != p.after), verdicts);
    assert_eq!(
        count(&|p| p.occurrences_before != p.occurrences_after),
        occurrences
    );
    let mut wrong = Vec::new();
    for program in &all {
        assert!(
            program
                .added
                .iter()
                .all(|edge| program.edges_after.contains(edge)),
            "{}: an added edge is not among the edges",
            program.name
        );
        let got = answer(program);
        let expected = sorted(&program.edges_after);
        let missing: Vec<_> = expected.iter().filter(|e| !got.edges.contains(e)).collect();
        let extra: Vec<_> = got.edges.iter().filter(|e| !expected.contains(e)).collect();
        if got.edges != expected {
            wrong.push(format!(
                "{}: edges: missing {missing:?}, extra {extra:?}, {} for {}",
                program.name,
                got.edges.len(),
                expected.len()
            ));
        }
        if got.verdict != program.after {
            wrong.push(format!(
                "{}: verdict {} for {}",
                program.name, got.verdict, program.after
            ));
        }
        if got.occurrences != sorted(&program.occurrences_after) {
            wrong.push(format!(
                "{}: occurrences {:?} for {:?}",
                program.name, got.occurrences, program.occurrences_after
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

#[test]
fn converted_and_spread_arguments() {
    check(
        include_str!("../fixtures/FIXTURES-go-arg-forms-2.json"),
        124,
        9,
        7,
        7,
    );
}

#[test]
fn converted_fields_and_computed_receivers_follow_the_plain_walk() {
    let mut differences = Vec::new();
    for (params, before, operand) in [
        ("p *P", "to(0, ", "(*p).N"),
        ("p **P", "to(0, ", "(**p).N"),
        ("p P", "to(0, ", "(&p).N"),
        ("p any", "to(0, ", "p.(P).N"),
        ("xs []P, i int", "to(0, ", "xs[i].N"),
        ("m map[int]P, k int", "to(0, ", "m[k].N"),
        ("xs []P, a, b int", "to(0, ", "xs[a:b][0].N"),
        ("p P", "to(0, ", "(*p.Inner).N"),
        ("xs []P, i int", "to(xs[i].N, ", "xs[i].N"),
        ("a, b N, x int", "(a + b).M(0, ", "x"),
    ] {
        let program = |conversion: &str| {
            let source = format!(
                "package a\n\ntype P struct {{ N int; Inner *P }}\ntype N int\n\nfunc to(a, p any) {{\n\tprintln(a, p)\n}}\n\nfunc (N) M(a, p any) {{\n\tprintln(a, p)\n}}\n\nfunc run({params}) {{\n\t{before}{conversion})\n}}\n"
            );
            Program {
                name: format!("{params}: {before}{conversion})"),
                files: BTreeMap::from([("a.go".into(), source)]),
                seed: ("a.go".into(), 15),
                sink: ("a.go".into(), if before.starts_with("to") { 7 } else { 11 }),
                before: String::new(),
                after: String::new(),
                occurrences_before: Vec::new(),
                occurrences_after: Vec::new(),
                added: Vec::new(),
                edges_after: Vec::new(),
            }
        };
        // Padding keeps the operand and all other variable occurrences at the same bytes.
        let cast = if before == "to(xs[i].N, " {
            "uint64"
        } else {
            "int"
        };
        let plain = answer(&program(&format!(
            "{}{operand} ",
            " ".repeat(cast.len() + 1)
        )));
        let converted = answer(&program(&format!("{cast}({operand})")));
        let bindings = |answer: Answer| {
            answer
                .edges
                .into_iter()
                .filter(|e| e.from_owner == "run@14" && e.to_owner != e.from_owner)
                .collect::<Vec<_>>()
        };
        let same_walk =
            plain.verdict == converted.verdict && plain.occurrences == converted.occurrences;
        let plain_edges = bindings(plain);
        let converted_edges = bindings(converted);
        if plain_edges.is_empty() || !same_walk || plain_edges != converted_edges {
            differences.push(format!("{params}: {before}{operand}) plain {plain_edges:?}, converted {converted_edges:?}, same walk: {same_walk}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
