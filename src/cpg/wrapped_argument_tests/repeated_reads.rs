use super::{
    crossing, crossings, node_at, parse_files, reached, CodePropertyGraph, CpgEdge, VarAccess,
    BOTH, H, PAIR,
};
use petgraph::visit::EdgeRef;

fn assert_two_reads(arguments: &str) {
    let mut results = Vec::new();
    for (language, ext) in BOTH {
        if ext == "tsx" && arguments.contains("<string>") {
            continue;
        }
        let source = format!("{PAIR}function run(x: string) {{\n  pair({arguments});\n}}\n");
        let files = parse_files(language, &[("a", &source)], ext);
        let cpg = CodePropertyGraph::build(&files);
        let expected = source
            .match_indices('x')
            .skip(1)
            .zip(["a", "b"])
            .map(|((read, _), name)| {
                let formal = source.find(&format!("{name}: string")).unwrap();
                crossing("run", (read, read + 1), "pair", name, (formal, formal + 1))
            })
            .collect::<Vec<_>>();
        assert_eq!(crossings(&cpg), expected, "{ext}: {arguments}");
        let reads = reached(&cpg, &files, "x");
        let actual = ["a", "b"].map(|parameter| {
            reads
                .iter()
                .any(|(owner, name, _, is_use)| owner == "pair" && name == parameter && *is_use)
        });
        results.push((ext, actual));
    }
    assert!(
        results.iter().all(|(_, sinks)| *sinks == [true, true]),
        "{arguments}: {results:?}"
    );
}

macro_rules! paired_reads {
    ($name:ident, $args:literal) => {
        #[test]
        fn $name() {
            assert_two_reads("x, x");
            assert_two_reads($args);
        }
    };
}

paired_reads!(as_assertions, "x as string, x as string");
paired_reads!(satisfies, "x satisfies string, x satisfies string");
paired_reads!(angle_assertions, "<string>x, <string>x");
paired_reads!(non_null, "x!, x!");
paired_reads!(mixed, "x, x as string");
paired_reads!(parenthesized, "(x as string), ((x as string))");

fn input_edges(body: &str, prefix: &str) -> Vec<(usize, super::FlowConfidence)> {
    let source = format!("{H}function run(x: string) {{\n  {body}\n}}\n");
    let files = parse_files(super::Language::TypeScript, &[("a", &source)], "ts");
    let cpg = CodePropertyGraph::build(&files);
    let read = source.find(prefix).unwrap() + prefix.len();
    let read = node_at(&cpg, "a.ts", read, VarAccess::Use);
    let mut incoming: Vec<_> = cpg
        .graph
        .edges_directed(read, petgraph::Direction::Incoming)
        .filter_map(|edge| {
            let CpgEdge::DataFlow(confidence) = edge.weight() else {
                return None;
            };
            let def = cpg.to_var_location(edge.source())?;
            (def.function == "run").then_some((def.start_byte, *confidence))
        })
        .collect();
    incoming.sort_unstable_by_key(|(start, _)| *start);
    incoming
}

#[test]
fn ternary_matches_bare_read() {
    let prefix = "typeof x === 'object' && x !== null ? show(";
    assert_eq!(
        input_edges(&format!("{prefix}x as string) : x;"), prefix),
        input_edges(&format!("{prefix}x) : x;"), prefix),
    );
}

#[test]
fn member_then_whole_matches_bare_read() {
    let prefix = "pair(x.length, ";
    assert_eq!(
        input_edges(&format!("{prefix}x as string);"), prefix),
        input_edges(&format!("{prefix}x);"), prefix),
    );
}

#[test]
fn write_between_reads_keeps_cutting() {
    let bare = input_edges("show(x);\n  x = 42;\n  show(x);", "42;\n  show(");
    let assignment = H.len() + "function run(x: string) {\n  show(x);\n  ".len();
    assert_eq!(bare, [(assignment, super::FlowConfidence::Exact)]);
    assert_eq!(
        input_edges("show(x);\n  x = 42;\n  show(x as string);", "42;\n  show(",),
        bare,
    );
}

/// The exact-read rule covers the whole function, so a wrapper outside a call counts as well.
#[test]
fn wrapped_initializer_leaves_both_later_reads_exact() {
    for value in ["x as string", "x!", "x satisfies string"] {
        let source =
            format!("{PAIR}function run(x: string) {{\n  let y = {value};\n  pair(y, y);\n}}\n");
        let files = parse_files(super::Language::TypeScript, &[("a", &source)], "ts");
        let cpg = CodePropertyGraph::build(&files);
        let reads = reached(&cpg, &files, "x");
        for parameter in ["a", "b"] {
            assert!(
                reads.iter().any(|(owner, name, _, is_use)| owner == "pair"
                    && name == parameter
                    && *is_use),
                "{value}: {parameter}"
            );
        }
    }
}

#[test]
fn wrapped_assignment_source_reads_the_parameter() {
    let formal = H.len() + "function run(".len();
    assert_eq!(
        input_edges("let k;\n  pair(x, x);\n  k = x as string;", "k = "),
        [(formal, super::FlowConfidence::Exact)],
    );
}
