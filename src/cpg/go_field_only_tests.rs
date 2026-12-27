//! What a field-only Go formal (#1259) adds to the graph, and only that.

use super::super::{callee_legacy, step5b_reference, step5c_reference};
use crate::ast::go::field_only_formal::tests::BASE_GRAPH;
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::cpg::dfg_observation::{fieldwise_payload, lookup_indexes};
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::data_flow::DataFlowGraph;
use crate::languages::Language;
use petgraph::visit::EdgeRef;
use std::collections::BTreeMap;

fn assemble(path: &str, source: &str) -> CodePropertyGraph {
    let parsed = ParsedFile::parse(path, source, Language::Go).unwrap();
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let cg = CallGraph::build(&files);
    let dfg = DataFlowGraph::build(&files);
    let build = || CodePropertyGraph::assemble_graph(cg.clone(), dfg.clone(), &files, None);
    let built = build();
    for reference in [
        step5b_reference::with_serial(build),
        callee_legacy::with_legacy(build),
        step5c_reference::with_reference(build),
    ] {
        assert_eq!(fieldwise_payload(&built), fieldwise_payload(&reference));
        assert_eq!(lookup_indexes(&built), lookup_indexes(&reference));
        assert_eq!(built.return_flow_stats, reference.return_flow_stats);
        assert_eq!(built.go_return_sites, reference.go_return_sites);
        assert_eq!(direct_edges(&built), direct_edges(&reference));
    }
    built
}

/// The graph of `source`, and the graph the same source has without any projected formal.
fn pair(source: &str) -> (CodePropertyGraph, CodePropertyGraph) {
    (
        assemble("pkg/p.go", source),
        assemble(&format!("{BASE_GRAPH}p.go"), source),
    )
}

/// The text without the directory that tells the two graphs apart.
fn neutral(text: String) -> String {
    text.replace(BASE_GRAPH, "").replace("pkg/", "")
}

fn node(node: &CpgNode) -> String {
    neutral(format!("{node:?}"))
}

/// Every node, and every edge with the text of its ends, counted.
fn contents(cpg: &CodePropertyGraph) -> BTreeMap<String, usize> {
    let mut contents = BTreeMap::new();
    for weight in cpg.graph.node_weights() {
        *contents
            .entry(format!("node {}", node(weight)))
            .or_insert(0) += 1;
    }
    for edge in cpg.graph.edge_references() {
        let text = format!(
            "edge {} -{:?}-> {}",
            node(&cpg.graph[edge.source()]),
            edge.weight(),
            node(&cpg.graph[edge.target()])
        );
        *contents.entry(text).or_insert(0) += 1;
    }
    contents
}

/// `<access> <path>@<line>` for a variable, the function's name for a function.
fn label(node: &CpgNode) -> String {
    match node {
        CpgNode::Variable {
            path, access, line, ..
        } => format!("{access:?} {}{:?}@{line}", path.base, path.fields),
        CpgNode::ReturnValue { line, .. } => format!("ret@{line}"),
        CpgNode::Function { name, .. } => format!("func {name}"),
        other => format!("{other:?}"),
    }
}

fn direct_edges(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut edges: Vec<String> = cpg
        .graph
        .node_indices()
        .flat_map(|from| {
            cpg.direct_results.targets(from).map(move |(to, relation)| {
                format!(
                    "{} -{relation:?}-> {}",
                    label(&cpg.graph[from]),
                    label(&cpg.graph[to])
                )
            })
        })
        .collect();
    edges.sort();
    edges
}

/// The return flows, each with the answer to whether it removes the same-line hop.
fn return_flows(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut flows: Vec<String> = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::ReturnFlow { .. }))
        .map(|edge| {
            format!(
                "{} -{:?}-> {}",
                label(&cpg.graph[edge.source()]),
                edge.weight(),
                label(&cpg.graph[edge.target()])
            )
        })
        .collect();
    flows.sort();
    flows
}

/// What the graph has that the base graph lacks, as labels. Panics on anything the base has and
/// the graph lacks.
fn added(built: &CodePropertyGraph, base: &CodePropertyGraph) -> Vec<String> {
    let mut left = contents(built);
    for (entry, count) in contents(base) {
        let now = left
            .get_mut(&entry)
            .unwrap_or_else(|| panic!("lost: {entry}"));
        *now = now
            .checked_sub(count)
            .unwrap_or_else(|| panic!("lost: {entry}"));
    }
    let labels = |graph: &CodePropertyGraph| {
        let mut all = BTreeMap::new();
        for weight in graph.graph.node_weights() {
            let text = format!("node {}", neutral(label(weight)));
            *all.entry(text).or_insert(0i64) += 1;
        }
        for edge in graph.graph.edge_references() {
            let text = format!(
                "{} -{:?}-> {}",
                neutral(label(&graph.graph[edge.source()])),
                edge.weight(),
                neutral(label(&graph.graph[edge.target()]))
            );
            *all.entry(text).or_insert(0) += 1;
        }
        all
    };
    let mut now = labels(built);
    for (entry, count) in labels(base) {
        *now.entry(entry).or_insert(0) -= count;
    }
    now.into_iter()
        .flat_map(|(entry, count)| std::iter::repeat_n(entry, count.max(0) as usize))
        .collect()
}

const HEADER: &str =
    "package p\n\ntype T struct{ Name, Marker string }\n\nfunc use(v ...any) {}\n\n";

#[test]
fn plain_read_adds_one_definition_one_field_edge_and_one_argument_edge() {
    let source = format!(
        "{HEADER}func get(p T) {{\n\tx := p.Name\n\tuse(x)\n}}\n\nfunc c(z T) {{\n\td := z\n\tget(d)\n}}\n"
    );
    let (built, base) = pair(&source);
    let added = added(&built, &base);
    assert_eq!(
        added,
        [
            "Def p[]@7 -DataFlow(Exact)-> Use p[\"Name\"]@8",
            "Use d[]@14 -DataFlow(Exact)-> Def p[]@7",
            "func get -Contains-> Def p[]@7",
            "node Def p[]@7",
        ],
        "{added:#?}"
    );
}

/// The lines of the `Use`s whose value goes into the definition of `get`'s `p`.
fn bound(cpg: &CodePropertyGraph) -> Vec<usize> {
    let mut lines: Vec<usize> = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .filter(|edge| {
            matches!(&cpg.graph[edge.target()], CpgNode::Variable {
                function, access: VarAccess::Def, path, ..
            } if function == "get" && path.base == "p" && !path.has_fields())
        })
        .filter_map(|edge| match &cpg.graph[edge.source()] {
            CpgNode::Variable { line, .. } => Some(*line),
            _ => None,
        })
        .collect();
    lines.sort_unstable();
    lines
}

const GET: &str = "func get(p T) {\n\tuse(p.Name)\n}\n";

/// The number of arguments bound to `get`'s `p` when `body` is the body of the caller.
#[track_caller]
fn bindings(body: &str) -> usize {
    let source = format!(
        "{HEADER}func mk(s T) T {{ return s }}\n\n\
         func c(z T, zp *T, zs []T, h struct{{ F T }}, q bool, s string) {{\n{body}\n}}\n\n{GET}"
    );
    let (built, base) = pair(&source);
    assert_eq!(bound(&base), Vec::<usize>::new(), "{body}");
    bound(&built).len()
}

#[test]
fn only_a_whole_name_is_bound() {
    assert_eq!(bindings("d := z\nget(d)"), 1);
    assert_eq!(bindings("d := z\nget(&d)"), 1);
    assert_eq!(bindings("get(z)"), 1);
    for argument in ["h.F", "zs[0]", "mk(z)", "T{}", "*zp", "(z)", "&(z)", "&T{}"] {
        assert_eq!(bindings(&format!("get({argument})")), 0, "{argument}");
    }
    // The second read of a name on a line is not bound.
    assert_eq!(bindings("d := z\nuse(d); get(d)"), 0);
    assert_eq!(bindings("d := z\nget(d); get(d)"), 1);
}

#[test]
fn a_field_of_the_name_refuses_the_site() {
    assert_eq!(bindings("d := z\nd.Marker = s\nget(d)"), 0);
    assert_eq!(bindings("d := z\nd.Marker = s\nw := d\nget(w)"), 0);
    assert_eq!(bindings("d := z\nd.Marker = s\nw := mk(d)\nget(w)"), 0);
    assert_eq!(bindings("h.F.Name = s\nd := h.F\nget(d)"), 0);
    // A field store to another name, or after the copy that the value went through.
    assert_eq!(bindings("d := z\ne := z\ne.Marker = s\nuse(e)\nget(d)"), 1);
}

#[test]
fn each_whole_definition_is_one_of_the_listed_kinds() {
    for body in [
        "d := mk(z)\nget(d)",
        "for _, d := range zs {\nget(d)\n}",
        "d := <-make(chan T)\nget(d)",
        "var a any = z\nd := a.(T)\nget(d)",
        "var a any = z\nswitch d := a.(type) {\ncase T:\nget(d)\n}",
        "d := zs[0]\nget(d)",
        "d := h.F\nget(d)",
        // A definition without a value is ignored beside another.
        "var d T\nif q {\nd = z\n}\nget(d)",
        "d := &T{}\nif q {\nd = zp\n}\nget(d)",
    ] {
        assert_eq!(bindings(body), 1, "{body}");
    }
    for body in [
        "var d T\nget(d)",
        "d := &T{}\nget(d)",
        "d := T{}\nget(d)",
        "d := new(T)\nget(d)",
        "d := T{Name: s}\nget(d)",
        "d := []T{z}\nget(d)",
        "d := *zp\nget(d)",
        "d := zs[1:]\nget(d)",
        "d := &z\nget(d)",
        "d := s + s\nget(d)",
        "d := z\nif q {\nd = T{Name: s}\n}\nget(d)",
        "var d T\nif q {\nvar e T\nd = e\n}\nget(d)",
        // A name twice.
        "var a, b T\nfor q {\nb = a\na = b\n}\nget(a)",
    ] {
        assert_eq!(bindings(body), 0, "{body}");
    }
}

#[test]
fn a_copy_is_followed_for_eight_steps() {
    let chain = |copies: usize| {
        let mut body = "w1 := z\n".to_string();
        for i in 2..=copies {
            body.push_str(&format!("w{i} := w{}\n", i - 1));
        }
        format!("{body}get(w{copies})")
    };
    assert_eq!(bindings(&chain(1)), 1);
    assert_eq!(bindings(&chain(8)), 1);
    assert_eq!(bindings(&chain(9)), 0);
    // A second read of the same chain is answered from the first walk, with its length.
    let twice = format!(
        "{}\nget(w9)\nget(w8)",
        chain(9).replace("get(w9)", "get(w8)")
    );
    assert_eq!(bindings(&twice), 2);
}

#[test]
fn an_interface_with_two_implementations_is_not_bound() {
    let source = format!(
        "{HEADER}type I interface{{ Get(p T) }}\n\ntype A struct{{}}\n\ntype B struct{{}}\n\n\
         func (A) Get(p T) {{\n\tuse(p.Name)\n}}\n\nfunc (B) Get(p T) {{\n\tuse(p.Name)\n}}\n\n\
         func c(z T, i I) {{\n\td := z\n\ti.Get(d)\n}}\n"
    );
    let (built, base) = pair(&source);
    let added = added(&built, &base);
    assert!(
        !added.iter().any(|entry| entry.starts_with("Use d")),
        "{added:#?}"
    );
}

/// The rows where a certificate decides the verdict, and the sites around them.
fn certification_rows() -> Vec<(&'static str, String)> {
    let row = |callee: &str, caller: &str| format!("{HEADER}{callee}\n\n{caller}\n");
    let caller = "func c(z T) {\n\td := z\n\ta := get(d)\n\tuse(a)\n}";
    let two = "func get(p, q T) string {\n\tuse(q)\n\treturn p.Name\n}";
    vec![
        (
            "constant_result",
            row("func get(p T) int {\n\tuse(p.Name)\n\treturn 7\n}", caller),
        ),
        (
            "field_result",
            row("func get(p T) string {\n\treturn p.Name\n}", caller),
        ),
        (
            "two_parameters_first",
            row(two, "func c(z, y T) {\n\ta := get(z, y)\n\tuse(a)\n}"),
        ),
        (
            "two_parameters_second",
            row(two, "func c(z, y T) {\n\ta := get(y, z)\n\tuse(a)\n}"),
        ),
        (
            "returned_over_lines",
            row(
                "func get(p T) string {\n\treturn p.Name\n}",
                "func c(z T) {\n\ta := get(\n\t\tz,\n\t)\n\tuse(a)\n}",
            ),
        ),
        // Not a read of the parameter, but `classify_parameter_use` takes the declared field
        // for one: the parameter is an ordinary one, for the certificate too.
        (
            "certified_same_name_field",
            row("func get(p T) int {\n\tvar row struct{ p int }\n\tuse(row, p.Name)\n\treturn 7\n}", caller),
        ),
        (
            "certified_bare",
            row("func get(p T) int {\n\tuse(p)\n\treturn 7\n}", caller),
        ),
        (
            "recursive",
            row(
                "func get(p T, z T) string {\n\tif z.Marker == \"\" {\n\t\ta := get(z, z)\n\t\treturn a\n\t}\n\treturn p.Name\n}",
                "func c(z T) {\n\ta := get(z, z)\n\tuse(a)\n}",
            ),
        ),
        (
            "one_implementation",
            row(
                "type I interface{ Get(p T) string }\n\ntype A struct{}\n\nfunc (A) Get(p T) string {\n\treturn p.Name\n}",
                "func c(z T, i I) {\n\ta := i.Get(z)\n\tuse(a)\n}",
            ),
        ),
        (
            "two_implementations",
            row(
                "type I interface{ Get(p T) string }\n\ntype A struct{}\n\ntype B struct{}\n\n\
                 func (A) Get(p T) string {\n\treturn p.Name\n}\n\nfunc (B) Get(p T) string {\n\treturn \"\"\n}",
                "func c(z T, i I) {\n\ta := i.Get(z)\n\tuse(a)\n}",
            ),
        ),
        (
            "a_read_in_a_literal_argument",
            row(
                "func ret(v T, f func()) T {\n\tuse(v)\n\tf()\n\treturn v\n}",
                "func c(p T, d T) {\n\ta := ret(d, func() {\n\t\tif p.Name == \"\" {\n\t\t}\n\t})\n\tuse(a, p.Marker)\n}",
            ),
        ),
    ]
}

#[test]
fn every_certificate_and_counter_is_the_base_one() {
    let (mut certified, mut unbound) = (0, 0);
    for (name, source) in certification_rows() {
        let (built, base) = pair(&source);
        assert_eq!(built.return_flow_stats, base.return_flow_stats, "{name}");
        assert_eq!(return_flows(&built), return_flows(&base), "{name}");
        assert_eq!(direct_edges(&built), direct_edges(&base), "{name}");
        let added = added(&built, &base);
        assert!(
            !added.iter().any(|entry| entry.starts_with("node Use")),
            "{name}: {added:#?}"
        );
        assert_eq!(added.is_empty(), name.starts_with("certified"), "{name}");
        certified += built.return_flow_stats.return_flow_suppression_certified;
        unbound += built
            .return_flow_stats
            .return_flow_suppression_void_unbound_uses;
    }
    // The rows hold calls of both kinds.
    assert!(certified > 0 && unbound > 0, "{certified} {unbound}");
}

#[test]
fn direct_result_edges_are_the_base_ones() {
    let producer = format!(
        "{HEADER}func show(a, b string) {{\n\tuse(b)\n}}\n\nfunc get(p T) string {{\n\tv := p.Name\n\treturn v\n}}\n\n\
         func c(z T) {{\n\tshow(\"clean\", (get(z)))\n}}\n"
    );
    let (built, base) = pair(&producer);
    assert!(!direct_edges(&base).is_empty());
    assert_eq!(direct_edges(&built), direct_edges(&base));

    let consumer = |read: &str| {
        format!(
            "{HEADER}func mk(s T) T {{\n\treturn s\n}}\n\nfunc get(a string, p T) {{\n\tuse({read})\n}}\n\n\
             func c(z T) {{\n\tget(\"clean\", (mk(z)))\n}}\n"
        )
    };
    let (built, base) = pair(&consumer("p.Name"));
    assert_eq!(direct_edges(&base), Vec::<String>::new());
    assert_eq!(direct_edges(&built), Vec::<String>::new());
    // An ordinary parameter takes the result, so the row can tell the two apart.
    let (built, _) = pair(&consumer("p"));
    assert!(!direct_edges(&built).is_empty());
}

/// Over the identifier limit the owner keeps the edges and labels it has today, at 2,048
/// definitions too, where one more would give each of its edges a refusal label.
#[test]
fn an_owner_over_the_identifier_limit_gets_no_definition() {
    let owner = |assignments: usize| {
        format!(
            "{HEADER}func get(p T) {{\n\tsink(p.Name)\n\tx := 0\n{}\tuse(x)\n}}\n\n\
             func c(z T) {{\n\tget(z)\n}}\n",
            "\tx = 1\n".repeat(assignments - 1)
        )
    };
    let small = pair(&owner(10));
    assert_eq!(bound(&small.0).len(), 1);
    for assignments in [1_001, 2_048] {
        let (built, base) = pair(&owner(assignments));
        assert_eq!(bound(&built), Vec::<usize>::new(), "{assignments}");
        assert_eq!(contents(&built), contents(&base), "{assignments}");
    }
}
