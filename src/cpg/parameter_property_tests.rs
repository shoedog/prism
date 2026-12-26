//! Data flow from TS/TSX constructor parameters with modifiers or decorators (#1254).

use super::build::CodePropertyGraph;
use super::{CpgEdge, CpgNode, FlowConfidence, VarAccess};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

const LANGUAGES: [Language; 2] = [Language::TypeScript, Language::Tsx];

fn build(language: Language, source: &str) -> CodePropertyGraph {
    let file = match language {
        Language::TypeScript => "property.ts",
        Language::Tsx => "property.tsx",
        _ => unreachable!(),
    };
    let parsed = ParsedFile::parse(file, source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{language:?}: {source}");
    CodePropertyGraph::build(&BTreeMap::from([(file.to_string(), parsed)]))
}

/// One data-flow edge inside the constructor, from a definition to a read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    path: String,
    from: usize,
    from_bytes: (usize, usize),
    to: usize,
    exact: bool,
}

fn constructor_edges(cpg: &CodePropertyGraph) -> BTreeSet<Edge> {
    cpg.graph
        .edge_indices()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(confidence) = cpg.graph[edge] else {
                return None;
            };
            let (from, to) = cpg.graph.edge_endpoints(edge)?;
            match (cpg.node(from), cpg.node(to)) {
                (
                    CpgNode::Variable {
                        path,
                        function,
                        access: VarAccess::Def,
                        line,
                        start_byte,
                        end_byte,
                        ..
                    },
                    CpgNode::Variable {
                        path: read,
                        function: reader,
                        access: VarAccess::Use,
                        line: read_line,
                        ..
                    },
                ) if function == "constructor" && reader == "constructor" && path == read => {
                    Some(Edge {
                        path: path.to_string(),
                        from: *line,
                        from_bytes: (*start_byte, *end_byte),
                        to: *read_line,
                        exact: confidence == FlowConfidence::Exact,
                    })
                }
                _ => None,
            }
        })
        .collect()
}

fn lines_of(edges: &BTreeSet<Edge>) -> Vec<(&str, usize, usize, bool)> {
    edges
        .iter()
        .map(|e| (e.path.as_str(), e.from, e.to, e.exact))
        .collect()
}

#[test]
fn property_reaches_its_read() {
    let source = "function run(c: any) { exec(c); }\n\
class A {\n  constructor(\n    private readonly a: string,\n    @Inject(X) private b: string,\n    @Inject(Y) c: string,\n    readonly d = 1,\n    e?: string,\n  ) {\n    run(a); run(b);\n    run(c); run(d); run(e);\n  }\n}\n";
    for language in LANGUAGES {
        let edges = constructor_edges(&build(language, source));
        for (name, declaration, read) in [
            ("a", "a: string", 10),
            ("b", "b: string", 10),
            ("c", "c: string,\n    readonly", 11),
            ("d", "d = 1", 11),
            ("e", "e?: string", 11),
        ] {
            let start = source.find(declaration).unwrap();
            let expected = Edge {
                path: name.to_string(),
                from: 3,
                from_bytes: (start, start + 1),
                to: read,
                exact: true,
            };
            assert!(
                edges.contains(&expected),
                "{language:?}: {name}: {edges:#?}"
            );
        }
    }
}

#[test]
fn property_reassigned_in_the_body() {
    let program = |parameter: &str| {
        format!(
            "class A {{\n  constructor({parameter}) {{\n    run(a);\n    a = 1;\n    run(a);\n  }}\n}}\n"
        )
    };
    for language in LANGUAGES {
        let property = constructor_edges(&build(language, &program("private a: any")));
        assert!(
            lines_of(&property).contains(&("a", 2, 3, true)),
            "{language:?}: {property:?}"
        );
        assert!(
            !lines_of(&property).contains(&("a", 2, 5, true)),
            "{language:?}: the overwritten parameter reaches the second read: {property:?}"
        );
        let control = constructor_edges(&build(language, &program("a: any")));
        assert_eq!(lines_of(&property), lines_of(&control), "{language:?}");
    }
}

#[test]
fn plain_list_is_unchanged() {
    let source = "function run(c: any) { exec(c); }\n\
class A {\n  constructor(\n    a: string,\n    b: string,\n    c: string,\n    d = 1,\n    e?: string,\n  ) {\n    run(a); run(b);\n    run(c); run(d); run(e);\n  }\n}\n";
    for language in LANGUAGES {
        let edges = constructor_edges(&build(language, source));
        assert_eq!(
            lines_of(&edges),
            [
                ("a", 3, 10, true),
                ("b", 3, 10, true),
                ("c", 3, 11, true),
                ("d", 3, 11, true),
                ("e", 3, 11, true),
            ],
            "{language:?}: {edges:?}"
        );
    }
}
