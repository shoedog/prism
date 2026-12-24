use std::collections::BTreeMap;

use prism::ast::ParsedFile;
use prism::cpg::{CodePropertyGraph, CpgNode, ReturnFlowMode, VarAccess};
use prism::languages::Language;

const GO: &str = "package m
func pair(x int) (int, int) {
    return 0, x
}
func id(x int) int {
    return x
}
func other(y int) int { return y }
func with(f func()) {}
func look(x int) {}
func host(e, y int) {
";

fn build(file: &str, source: &str, language: Language) -> CodePropertyGraph {
    let parsed = ParsedFile::parse(file, source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    CodePropertyGraph::build(&BTreeMap::from([(file.to_owned(), parsed)]))
}

#[test]
fn python_lambda_named_expression() {
    let source =
        "def get(x):\n    return x\ndef host(e):\n    f = lambda: (a := get(e))\n    return f()\n";
    let cpg = build("m.py", source, Language::Python);
    let at = source.find("a :=").unwrap();
    assert!(!cpg.node_indices().any(|i| matches!(cpg.node(i),
        CpgNode::Variable { path, start_byte, access: VarAccess::Use, .. } if path.base == "a" && *start_byte == at
    )), "lambda walrus target a published a Use at its write bytes");
}

#[test]
fn rust_callback_tuple_pattern() {
    check_rust_pattern("(a, b)", "(0, x)", "(i32, i32)", true);
}

fn check_rust_pattern(pattern: &str, result: &str, ty: &str, closure: bool) {
    let body = format!("let {pattern} = get(e);\nlook(a);\nlook(b);");
    let body = if closure {
        format!("with(|| {{\n{body}\n}});")
    } else {
        body
    };
    let source = format!("struct Pair {{ first: i32, second: i32 }}\nfn get(x: i32) -> {ty} {{ {result} }}\nfn host(e: i32) {{\n{body}\n}}\nfn with(f: impl FnOnce()) {{ f(); }}\nfn look<T>(x: T) {{}}\n");
    let cpg = build("lib.rs", &source, Language::Rust);
    let at = source.find(&format!("let {pattern}")).unwrap() + 4;
    let uses: Vec<_> = cpg
        .node_indices()
        .filter_map(|i| match cpg.node(i) {
            CpgNode::Variable {
                start_byte,
                access: VarAccess::Use,
                ..
            } => Some(*start_byte),
            _ => None,
        })
        .collect();
    for read in ["get(e)", "look(a)", "look(b)"] {
        assert!(
            uses.contains(&(source.find(read).unwrap() + read.find('(').unwrap() + 1)),
            "{pattern}: lost {read}"
        );
    }
    let phantom: Vec<_> = uses
        .into_iter()
        .filter(|byte| (at..at + pattern.len()).contains(byte))
        .map(|byte| byte - at)
        .collect();
    assert!(
        phantom.is_empty(),
        "{pattern}: let pattern published Uses at offsets {phantom:?}"
    );
}

#[test]
fn rust_callback_tuple_mut() {
    check_rust_pattern("(mut a, mut b)", "(0, x)", "(i32, i32)", true);
}

#[test]
fn rust_callback_nested_tuple_ref() {
    check_rust_pattern("((ref a,), ref b)", "((0,), x)", "((i32,), i32)", true);
}

#[test]
fn rust_callback_struct_pattern() {
    check_rust_pattern(
        "Pair { first: a, second: b }",
        "Pair { first: 0, second: x }",
        "Pair",
        true,
    );
}

#[test]
fn rust_plain_tuple_mut() {
    check_rust_pattern("(mut a, mut b)", "(0, x)", "(i32, i32)", false);
}

fn check_go_overwrite(body: &str, path: &str, literal: bool, expected_read: Option<usize>) {
    let body = if literal {
        format!("with(func() {{\n{body}\n}})")
    } else {
        body.to_owned()
    };
    let source =
        format!("{GO}c := struct{{n int}}{{}}\nfr := struct{{closurePtr int}}{{}}\n{body}\n}}\n");
    let cpg = build("m.go", &source, Language::Go);
    let first_line =
        source[..source.find(&body).unwrap()].lines().count() + usize::from(literal) + 1;
    let use_offsets = |line| {
        let line_at = source
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum::<usize>();
        cpg.nodes_at("m.go", line)
            .into_iter()
            .filter_map(|i| match cpg.node(i) {
                CpgNode::Variable {
                    path: p,
                    start_byte,
                    access: VarAccess::Use,
                    ..
                } if p.to_string() == path => Some(start_byte - line_at),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(
        !use_offsets(first_line + 1).is_empty(),
        "{path}: lost the read before the store"
    );
    assert!(
        !use_offsets(first_line + 3).is_empty(),
        "{path}: lost the read after the store"
    );
    assert_eq!(
        use_offsets(first_line + 2),
        expected_read.into_iter().collect::<Vec<_>>(),
        "{path}: unexpected Use offsets on the overwrite line"
    );
}

#[test]
fn go_literal_field_overwrite() {
    check_go_overwrite(
        "c.n = id(e)\nlook(c.n)\nc.n = 0\nlook(c.n)",
        "c.n",
        true,
        None,
    );
}

#[test]
fn go_literal_field_read_modify_write() {
    for (statement, at) in [("c.n = c.n + 1", 6), ("c.n += 1", 0)] {
        check_go_overwrite(
            &format!("c.n = id(e)\nlook(c.n)\n{statement}\nlook(c.n)"),
            "c.n",
            true,
            Some(at),
        );
    }
}

#[test]
fn go_plain_field_overwrite() {
    check_go_overwrite(
        "c.n = id(e)\nlook(c.n)\nc.n = 0\nlook(c.n)",
        "c.n",
        false,
        None,
    );
}

#[test]
fn go_bare_overwrite_with_same_field_name_keeps_the_plain_fallback() {
    for literal in [false, true] {
        check_go_overwrite(
            "closurePtr := id(e)\nlook(closurePtr)\nclosurePtr = fr.closurePtr\nlook(closurePtr)",
            "closurePtr",
            literal,
            Some(0),
        );
    }
}

#[test]
fn go_literal_bare_read_with_same_field_name() {
    check_go_overwrite("closurePtr := id(e)\nlook(closurePtr)\nclosurePtr = fr.closurePtr + closurePtr\nlook(closurePtr)", "closurePtr", true, Some(29));
}

fn check_selector_operand_edges(setup: &str, store: &str, written: &str, reads: &[&str]) {
    use prism::navigation::queries::dfg_edge_dump;

    let fixture = |entry: &str, exit: &str| {
        let source = format!(
            "package m\ntype E struct {{ a *E; f int }}\nfunc g() *E {{ return nil }}\nfunc host(x []*E, i int, m map[int]*E, k int) {{\ny := g()\n{entry}\n{setup}\n{store}\n{exit}\n}}\n"
        );
        let line = source[..source.find(store).unwrap()].lines().count() + 1;
        let cpg = build("m.go", &source, Language::Go);
        let edges = dfg_edge_dump(&cpg)
            .into_iter()
            .filter(|e| e.from.access == "def" && e.to.access == "use" && e.to.line == line)
            .map(|e| (e.from.line, e.from.path.to_string(), e.to.path.to_string()))
            .collect::<Vec<_>>();
        let calls_g = cpg
            .call_graph
            .calls
            .values()
            .flatten()
            .any(|site| site.line == line && site.callee_name == "g");
        (edges, calls_g)
    };
    let (mut plain, plain_calls_g) = fixture("{", "}");
    if !reads.contains(&written) {
        plain.retain(|(_, _, to)| to != written);
    }
    for read in reads {
        assert!(
            plain.iter().any(|(_, _, to)| to == read),
            "{store}: plain edges {plain:?} lack {read}"
        );
    }
    let (literal, literal_calls_g) = fixture("func() {", "}()");
    assert_eq!(
        literal, plain,
        "{store}: incoming DataFlow edges (literal vs plain)"
    );
    if store == "g().f = 1" {
        assert!(
            plain_calls_g && literal_calls_g,
            "{store}: lost the receiver call"
        );
    }
}

#[test]
fn selector_operand_constant_index() {
    check_selector_operand_edges("x[0] = y", "x[0].f = 1", "x[]", &["x[]"]);
}

#[test]
fn selector_operand_nested_field() {
    check_selector_operand_edges("x := g()\nx.a = y", "x.a.f = 1", "x.a.f", &["x", "x.a"]);
}

#[test]
fn selector_operand_indexed_chain() {
    check_selector_operand_edges("x[i] = y", "x[i].a.f = 1", "x[]", &["x[]", "i"]);
}

#[test]
fn selector_operand_dereference() {
    check_selector_operand_edges("p := g()", "(*p).f = 1", "p.f", &["p"]);
}

#[test]
fn selector_operand_map_index() {
    check_selector_operand_edges("m[k] = y", "m[k].f = 1", "m[]", &["m[]", "k"]);
}

#[test]
fn selector_operand_call() {
    check_selector_operand_edges("g().f = 0", "g().f = 1", "g().f", &[]);
}

#[test]
fn rust_callback_mut_binding_dataflow() {
    use prism::navigation::queries::dfg_edge_dump;

    let edges = |entry: &str, exit: &str, same_line: &str| {
        let source = format!("fn with(f: impl FnOnce()) {{ f(); }}\nfn host() {{\n{entry}\nlet mut n = 0;{same_line}\nn += 1;\nlet _ = n;\n{exit}\n}}\nfn take(arg: i32) {{ let _ = arg; }}\n");
        dfg_edge_dump(&build("lib.rs", &source, Language::Rust))
    };
    for (owner, entry, exit) in [
        ("plain function", "{", "}"),
        ("closure", "with(|| {", "});"),
    ] {
        let local: Vec<_> = edges(entry, exit, "")
            .into_iter()
            .filter(|e| e.from.path.base == "n" && e.to.path.base == "n")
            .map(|e| (e.from.line, e.to.line))
            .collect();
        assert!(
            !local.contains(&(5, 4)),
            "{owner} has a 5 -> 4 DataFlow edge into `let mut n`: {local:?}"
        );
        assert!(
            local.contains(&(4, 5)) && local.contains(&(5, 6)),
            "{owner} lost real reads: {local:?}"
        );
        assert!(
            edges(entry, exit, " take(n);").iter().any(|e| {
                e.from.line == 4
                    && e.from.path.base == "n"
                    && e.from.access == "use"
                    && e.to.line == 9
                    && e.to.path.base == "arg"
                    && e.to.access == "def"
            }),
            "{owner} lost the same-line read passed to take"
        );
    }
}

#[test]
fn go_literal_argument_uses_the_rhs_occurrence() {
    for (statement, callee) in [
        ("x.f = fw(x)", "fw"),
        ("m[x] = fw(x)", "fw"),
        ("*x.p = fw(x)", "fw"),
        ("x.f = 1; fw(x)", "fw"),
    ] {
        for (open, close) in [("{", "}"), ("func() {", "}()"), ("with(func() {", "})")] {
            let source = format!(
                "package m
type W struct {{ f int; p *int }}
func get() *W {{ return nil }}
func with(f func()) {{ f() }}
func sink(w *W) {{}}
func fw(arg *W) int {{
    sink(arg)
    return 1
}}
func host(m map[*W]int) {{
    x := get()
    {open}
    {statement}
    {close}
}}"
            );
            let cpg = build("m.go", &source, Language::Go);
            let seed = cpg
                .node_indices()
                .find(|&i| {
                    matches!(cpg.node(i), CpgNode::Variable {
                    access: VarAccess::Def, start_byte, ..
                } if *start_byte == source.find("x :=").unwrap())
                })
                .unwrap();
            let frontier = cpg
                .taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
                .frontier();
            assert!(
                frontier.iter().any(|&i| matches!(cpg.node(i),
                    CpgNode::Variable { function, path, access: VarAccess::Def, .. }
                        if function == callee && path.base == "arg"
                )),
                "{open} {statement}: lost the argument flow into {callee}"
            );
        }
    }
}

#[test]
fn go_literal_write_only_result_does_not_feed_peer() {
    for (open, close) in [("{", "}"), ("func() {", "}()"), ("with(func() {", "})")] {
        let source = format!(
            "{GO}{open}
resp, err := pair(e)
look(resp)
look(err)
{close}
}}"
        );
        let cpg = build("m.go", &source, Language::Go);
        let return_use = source.find("return 0, x").unwrap() + "return 0, ".len();
        let seed = cpg
            .node_indices()
            .find(|&i| {
                matches!(cpg.node(i), CpgNode::Variable {
                access: VarAccess::Use, start_byte, ..
            } if *start_byte == return_use)
            })
            .unwrap();
        let frontier = cpg
            .taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
            .frontier();
        let line = |text| source[..source.find(text).unwrap()].lines().count() + 1;
        let reached_line = |wanted| {
            frontier.iter().any(|&i| {
                matches!(cpg.node(i),
                    CpgNode::Variable { line, .. } if *line == wanted
                )
            })
        };
        assert!(reached_line(line("look(err)")), "{open}: lost err");
        assert!(!reached_line(line("look(resp)")), "{open}: reached resp");
    }
}

#[test]
fn plain_python_named_expression_in_call_keeps_main_inventory() {
    for source in [
        "def host(x):\n    return sink(a := x)\n",
        "def host(x):\n    def nested():\n        return sink(a := x)\n",
        "def host(x):\n    return sink(lambda default=(a := x): default)\n",
    ] {
        let cpg = build("m.py", source, Language::Python);
        let write = source.find("a :=").unwrap();
        assert!(
            cpg.node_indices().any(|i| matches!(cpg.node(i),
                CpgNode::Variable { access: VarAccess::Use, start_byte, .. }
                    if *start_byte == write
            )),
            "{source}"
        );
    }
}

const PARITY_PRELUDE: &str = "package m
import \"math\"
type T struct { f, g any; i int; n *int; p *T }
func (v *T) pick(x int) *T { return v }
func use(a any) {}
func id(a any) any { return a }
func other(a any) any { return a }
func get(a any) (any, any) { return nil, a }
func pair(a any) (any, any) { return a, nil }
func tInt(t *T) int { return t.i }
func wrap(f func()) { f() }
func wrapArg(a any, f func()) { f() }
func apply(f func() int) int { return f() }
func discard(f func() int) int { return 0 }
func touch(a *int) {}
";

#[derive(Default)]
struct Snapshot {
    nodes: std::collections::BTreeSet<(usize, String, VarAccess)>,
    pairs:
        std::collections::BTreeSet<((usize, String, &'static str), (usize, String, &'static str))>,
    flat: std::collections::BTreeSet<usize>,
    framed: std::collections::BTreeSet<usize>,
}

fn parity_cases() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)>
{
    include_str!("go_literal_cases.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let parts: Vec<_> = line.split('|').collect();
            assert_eq!(parts.len(), 4, "{line}");
            (parts[0], parts[1], parts[2], parts[3])
        })
}

fn render_parity(
    ty: &str,
    body: &str,
    sinks: &str,
    inside: bool,
    same_line: bool,
    literal: bool,
) -> String {
    let (open, close) = if literal {
        ("func() {", "}()")
    } else {
        ("{", "}")
    };
    let (outside, first) = if inside {
        ("", "x := source()")
    } else {
        ("x := source()", "")
    };
    let mut statements: Vec<_> = [first]
        .into_iter()
        .chain(body.split('~'))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    statements.extend(
        sinks
            .split('~')
            .filter(|s| !s.is_empty())
            .map(|s| format!("use({s})")),
    );
    if same_line {
        let outside = if inside { "" } else { "x := source(); " };
        format!("{PARITY_PRELUDE}func source() {ty} {{ panic(0) }}\nfunc host() {{\n{outside}{open} {} {close}\n}}\n", statements.join("; "))
    } else {
        format!("{PARITY_PRELUDE}func source() {ty} {{ panic(0) }}\nfunc host() {{\n{outside}\n{open}\n{}\n{close}\n}}\n", statements.join("\n"))
    }
}

fn parity_snapshot(source: &str) -> Snapshot {
    use prism::data_flow::{VarAccessKind, VarLocation};
    use prism::navigation::queries::dfg_edge_dump;

    let cpg = build("m.go", source, Language::Go);
    let mut snapshot = Snapshot::default();
    let source_byte = source.find("x := source()").unwrap();
    let mut root = None;
    for index in cpg.node_indices() {
        if let CpgNode::Variable {
            line,
            path,
            access,
            start_byte,
            end_byte,
            file,
            function,
            function_start_line,
        } = cpg.node(index)
        {
            snapshot.nodes.insert((*line, path.to_string(), *access));
            if *start_byte == source_byte && *access == VarAccess::Def {
                root = Some((
                    index,
                    VarLocation {
                        file: file.clone(),
                        function: function.clone(),
                        function_start_line: *function_start_line,
                        line: *line,
                        path: path.clone(),
                        start_byte: *start_byte,
                        end_byte: *end_byte,
                        kind: VarAccessKind::Def,
                    },
                ));
            }
        }
    }
    let (seed, location) = root.unwrap_or_else(|| panic!("source Def missing:\n{source}"));
    snapshot
        .flat
        .extend(cpg.dfg_forward_reachable(&location).iter().map(|v| v.line));
    snapshot.framed.extend(
        cpg.taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
            .frontier()
            .into_iter()
            .filter_map(|i| match cpg.node(i) {
                CpgNode::Variable { line, .. } => Some(*line),
                _ => None,
            }),
    );
    snapshot
        .pairs
        .extend(dfg_edge_dump(&cpg).into_iter().map(|e| {
            (
                (e.from.line, e.from.path.to_string(), e.from.access),
                (e.to.line, e.to.path.to_string(), e.to.access),
            )
        }));
    snapshot
}

fn parity_differences() -> Vec<String> {
    let mut differences = Vec::new();
    for (row, ty, body, sinks) in parity_cases() {
        for inside in [false, true] {
            for same_line in [false, true] {
                let plain =
                    parity_snapshot(&render_parity(ty, body, sinks, inside, same_line, false));
                let literal =
                    parity_snapshot(&render_parity(ty, body, sinks, inside, same_line, true));
                let source = if inside { "inside" } else { "outside" };
                let layout = if same_line { "inline" } else { "separate" };
                macro_rules! compare {
                    ($field:ident) => {
                        for (label, got, other) in [
                            ("plain-only", &plain.$field, &literal.$field),
                            ("literal-only", &literal.$field, &plain.$field),
                        ] {
                            for difference in got.difference(other) {
                                differences.push(format!(
                                    "{row} {source} {layout} {label} {} {difference:?}",
                                    stringify!($field)
                                ));
                            }
                        }
                    };
                }
                compare!(nodes);
                compare!(pairs);
                compare!(flat);
                compare!(framed);
            }
        }
    }
    differences
}

#[test]
fn plain_and_literal_statements_use_the_same_flow_rules() {
    let known = include_str!("go_literal_known_differences.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<std::collections::BTreeSet<_>>();
    let differences = parity_differences();
    let actual = differences
        .iter()
        .map(String::as_str)
        .collect::<std::collections::BTreeSet<_>>();
    let resolved: Vec<_> = known.difference(&actual).copied().collect();
    let new: Vec<_> = actual.difference(&known).copied().collect();
    assert!(
        resolved.is_empty() && new.is_empty(),
        "resolved differences:\n{}\nnew differences:\n{}",
        resolved.join("\n"),
        new.join("\n")
    );
}
