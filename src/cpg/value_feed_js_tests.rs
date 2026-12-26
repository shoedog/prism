//! `ValueFeed` edges of JavaScript, TypeScript and TSX: the endpoints are the nodes with exactly
//! the certified bytes, in one owner.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};

use super::value_feed_stage_tests::{
    assert_flat_records_kept, assert_walk_records_kept, walk, Pair, MODES,
};
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::cpg_cache::{self, CacheResult};
use crate::languages::Language;

const TYPED_EXTENSIONS: [&str; 2] = ["a.ts", "a.tsx"];
const EXTENSIONS: [&str; 3] = ["a.js", "a.ts", "a.tsx"];

fn parse(files: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    let parsed = files.iter().map(|&(path, source)| {
        let language = match path.rsplit('.').next().unwrap() {
            "py" => Language::Python,
            "js" => Language::JavaScript,
            "ts" => Language::TypeScript,
            "tsx" => Language::Tsx,
            other => panic!("no language for .{other}"),
        };
        let file = ParsedFile::parse(path, source, language).unwrap();
        (path.to_string(), file)
    });
    parsed.collect()
}

fn graph(files: &[(&str, &str)]) -> CodePropertyGraph {
    CodePropertyGraph::build(&parse(files))
}

/// `function:path@line[start..end]:access`.
fn show(cpg: &CodePropertyGraph, node: NodeIndex) -> String {
    match &cpg.graph[node] {
        CpgNode::Variable {
            path,
            function,
            line,
            access,
            start_byte,
            end_byte,
            ..
        } => {
            let access = match access {
                VarAccess::Def => "def",
                VarAccess::Use => "use",
            };
            format!("{function}:{path}@{line}[{start_byte}..{end_byte}]:{access}")
        }
        other => format!("{other:?}"),
    }
}

/// `from -> to role` of every `ValueFeed` edge, sorted.
fn feeds(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut out: Vec<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| match edge.weight() {
            CpgEdge::ValueFeed(role) => {
                let (from, to) = (show(cpg, edge.source()), show(cpg, edge.target()));
                Some(format!("{from} -> {to} {role:?}"))
            }
            _ => None,
        })
        .collect();
    out.sort();
    out
}

fn node(cpg: &CodePropertyGraph, shown: &str) -> NodeIndex {
    let found = cpg.graph.node_indices().find(|&n| show(cpg, n) == shown);
    found.unwrap_or_else(|| panic!("no node {shown}"))
}

fn assert_feeds(paths: &[&str], source: &str, want: &[&str]) {
    for path in paths {
        assert_eq!(feeds(&graph(&[(path, source)])), want, "{path}");
    }
}

/// `function f(<param>) { const t = g( <argument lines> ); return t; }`.
fn g1(param: &str, arguments: &str) -> String {
    format!("function f({param}) {{\n  const t = g(\n{arguments}\n  );\n  return t;\n}}\n")
}

/// Two `x` nodes stand on the argument line; only the certified one has the edge.
#[test]
fn g1_the_edge_starts_at_the_certified_occurrence_only() {
    let source = g1("x", "    x, ...x");
    for path in EXTENSIONS {
        let cpg = graph(&[(path, &source)]);
        // The refused occurrence has a node of its own.
        node(&cpg, "f:x@3[41..42]:use");
        assert_eq!(
            feeds(&cpg),
            ["f:x@3[35..36]:use -> f:t@2[24..25]:def Argument"],
            "{path}"
        );
    }
}

const G2: &str = "\
export function outer(a: string) {
  const cb = async (b: string) => {
    const t = await wrap(
      a, b
    );
    return t;
  };
  let u;
  u = wrap(
    a
  );
  return [cb, u];
}
";

/// A captured variable's nodes are the nested function's own; the enclosing function's zero-width
/// copy of the read takes no edge.
#[test]
fn g2_owners_and_zero_width_copies() {
    for path in TYPED_EXTENSIONS {
        let cpg = graph(&[(path, G2)]);
        node(&cpg, "outer:a@4[97..97]:use");
        assert_eq!(
            feeds(&cpg),
            [
                "cb:a@4[103..104]:use -> cb:t@3[81..82]:def Argument",
                "cb:b@4[106..107]:use -> cb:t@3[81..82]:def Argument",
                "outer:a@10[159..160]:use -> outer:u@9[145..146]:def Argument",
            ],
            "{path}"
        );
    }
}

#[test]
fn g2_walks_gain_the_target_and_its_later_read() {
    for name in TYPED_EXTENSIONS {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join(name), G2).unwrap();
        let pair = Pair::at(dir.path());
        let cpg = &pair.head.index.cpg;
        for (root, want) in [
            (
                "cb:b@2[55..56]:def",
                ["cb:t@3[81..82]:def", "cb:t@6[126..127]:use"],
            ),
            // The captured read `a` on line 4 is a known limit: no `t`.
            (
                "outer:a@1[22..23]:def",
                ["outer:u@12[180..181]:use", "outer:u@9[145..146]:def"],
            ),
        ] {
            let root_node = node(cpg, root);
            for mode in MODES {
                let base = walk(&pair.base, root_node, mode);
                let head = walk(&pair.head, root_node, mode);
                let gained: BTreeSet<_> = head
                    .frontier()
                    .difference(&base.frontier())
                    .map(|&n| show(cpg, n))
                    .collect();
                assert_eq!(
                    gained.into_iter().collect::<Vec<_>>(),
                    want,
                    "{name} {root} {mode:?}"
                );
            }
        }
    }
}

#[test]
fn g3_each_occurrence_of_a_repeated_read_has_its_edge() {
    assert_feeds(
        &EXTENSIONS,
        &g1("a", "    a, a"),
        &[
            "f:a@3[35..36]:use -> f:t@2[24..25]:def Argument",
            "f:a@3[38..39]:use -> f:t@2[24..25]:def Argument",
        ],
    );
}

#[test]
fn g4_a_refused_route_has_no_edge() {
    assert_feeds(&EXTENSIONS, &g1("x", "    x ? x : \"no\""), &[]);
}

#[test]
fn g5_a_read_in_a_function_on_another_line_takes_no_edge() {
    assert_feeds(
        &EXTENSIONS,
        &g1("a", "    a,\n    () => a"),
        &["f:a@3[35..36]:use -> f:t@2[24..25]:def Argument"],
    );
}

#[test]
fn every_build_route_has_the_same_edges_js() {
    let wrapped = |f: &str, argument: &str, after: &str| {
        format!(
            "function {f}(a) {{\n  const t = g(\n    {argument},\n  );{after}\n  return t;\n}}\n"
        )
    };
    let sources = |b: &str, c: &str| -> BTreeMap<String, String> {
        [
            ("a.ts", wrapped("fa", "a", "")),
            ("b.ts", b.to_string()),
            ("c.tsx", c.to_string()),
        ]
        .map(|(path, source)| (path.to_string(), source))
        .into()
    };
    let parsed = |sources: &BTreeMap<String, String>| {
        let files: Vec<_> = sources.iter().map(|(p, s)| (&p[..], &s[..])).collect();
        parse(&files)
    };
    let first = sources(&wrapped("fb", "a", ""), &wrapped("fc", "a.b", ""));
    let second = sources(&wrapped("fb", "a", " v();"), &wrapped("fc", "a", ""));
    let cold = CodePropertyGraph::build(&parsed(&first));
    assert_eq!(
        feeds(&cold),
        [
            "fa:a@3[36..37]:use -> fa:t@2[25..26]:def Argument",
            "fb:a@3[36..37]:use -> fb:t@2[25..26]:def Argument",
        ]
    );
    let dir = tempfile::TempDir::new().unwrap();
    let hashes = cpg_cache::compute_file_hashes(&first);
    cpg_cache::save_cache(&cold, &hashes, false, dir.path()).unwrap();
    let CacheResult::Hit(hit) = cpg_cache::load_cache(&hashes, false, dir.path()) else {
        panic!("an unchanged tree must hit")
    };
    assert_eq!(feeds(&hit), feeds(&cold));
    let hashes = cpg_cache::compute_file_hashes(&second);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = cpg_cache::load_cache(&hashes, false, dir.path())
    else {
        panic!("changed files must hit partially")
    };
    let files = parsed(&second);
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    let fresh = feeds(&CodePropertyGraph::build(&files));
    assert_eq!(feeds(&partial), fresh);
    assert_eq!(
        fresh,
        [
            "fa:a@3[36..37]:use -> fa:t@2[25..26]:def Argument",
            "fc:a@3[36..37]:use -> fc:t@2[25..26]:def Argument",
        ]
    );
}

#[test]
fn every_record_of_the_walk_is_kept_on_the_js_fixtures() {
    let gained = assert_walk_records_kept("value_feed_js");
    assert!(gained.iter().all(|&count| count > 0), "{gained:?}");
}

#[test]
fn every_record_of_the_flat_walk_is_kept_on_the_js_fixtures() {
    assert_flat_records_kept("value_feed_js");
}

/// The graph's read of a declaration's value outside a call is zero-width, so a bare copy there
/// takes no edge (a known limit); the plain assignment has one.
#[test]
fn a_bare_copy_has_an_edge_in_an_assignment_only() {
    for path in EXTENSIONS {
        for value in ["\n    x", " (\n    x)", " await\n    x"] {
            let source = format!("async function f(x) {{\n  const t ={value};\n  return t;\n}}\n");
            assert_eq!(
                feeds(&graph(&[(path, &source)])),
                [""; 0],
                "{path}: {source}"
            );
        }
        let source = "function f(x) {\n  let t;\n  t =\n    x;\n  return t;\n}\n";
        assert_eq!(
            feeds(&graph(&[(path, source)])),
            ["f:x@4[35..36]:use -> f:t@3[27..28]:def Copy"],
            "{path}"
        );
    }
}

/// A class inside a function has its methods' variables under the method and under that function,
/// so two pairs hold the certified bytes and there is no edge (a known limit).
#[test]
fn a_method_of_a_class_in_a_function_takes_no_edge() {
    let class = "class C {\n  m(a) {\n    const t = g(\n      a\n    );\n    return t;\n  }\n}\n";
    for path in EXTENSIONS {
        assert_eq!(feeds(&graph(&[(path, class)])).len(), 1, "{path}: control");
        let nested = format!("function o() {{\n{class}}}\n");
        let cpg = graph(&[(path, &nested)]);
        assert_eq!(feeds(&cpg), [""; 0], "{path}");
    }
}

/// No source text gives these graphs: an endpoint with no node, or with two, takes no edge.
#[test]
fn a_missing_or_doubled_endpoint_gives_no_edge() {
    let files = parse(&[("a.ts", &g1("a", "    a"))]);
    let built = CodePropertyGraph::build(&files);
    let read = node(&built, "f:a@3[35..36]:use");
    let target = node(&built, "f:t@2[24..25]:def");
    let add = |change: &dyn Fn(&mut CodePropertyGraph)| {
        let mut cpg = CodePropertyGraph::build(&files);
        cpg.graph
            .retain_edges(|graph, edge| !matches!(graph[edge], CpgEdge::ValueFeed(_)));
        change(&mut cpg);
        let any = CodePropertyGraph::add_value_feeds(&files, &mut cpg.graph, &cpg.location_index);
        assert_eq!(any, !feeds(&cpg).is_empty());
        feeds(&cpg).len()
    };
    assert_eq!(add(&|_| {}), 1, "control");
    for (end, line) in [(read, 3), (target, 2)] {
        let at = ("a.ts".to_string(), line);
        let removed = add(&|cpg| {
            cpg.location_index
                .get_mut(&at)
                .unwrap()
                .retain(|&n| n != end);
        });
        assert_eq!(removed, 0, "no node of line {line}");
        let doubled = add(&|cpg| {
            let copy = cpg.graph.add_node(cpg.graph[end].clone());
            cpg.location_index.get_mut(&at).unwrap().push(copy);
        });
        assert_eq!(doubled, 0, "two nodes of line {line}");
    }
}

/// Control: Python keeps one edge per certified path and line.
#[test]
fn a_python_read_twice_on_a_line_has_one_edge() {
    let source = "def f(a):\n    t = g(\n        a, a\n    )\n    return t\n";
    assert_eq!(feeds(&graph(&[("a.py", source)])).len(), 1);
}
