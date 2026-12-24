use std::collections::{BTreeMap, BTreeSet};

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
func with(f func()) {}
func look(x int) {}
func host(e int) {
";

fn build(file: &str, source: &str, language: Language) -> CodePropertyGraph {
    let parsed = ParsedFile::parse(file, source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    CodePropertyGraph::build(&BTreeMap::from([(file.to_owned(), parsed)]))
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
    for (form, open, close) in FORMS {
        let (source, assignment, _) =
            render_parity("any", "x = id(x)", "x", false, false, open, close);
        let graph = build("m.go", &source, Language::Go);
        assert!(
            prism::navigation::queries::dfg_edge_dump(&graph)
                .iter()
                .any(|edge| {
                    edge.from.line == assignment
                        && edge.from.access == "use"
                        && edge.from.path.base == "x"
                        && edge.to.access == "def"
                        && edge.to.path.base == "a"
                        && edge.to.line < assignment
                }),
            "{form}: the RHS use did not reach the parameter of id"
        );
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

const PARITY_PRELUDE: &str = "package m
import \"math\"
var _ = math.Pi
type T struct { f, g any; i int; n *int; p *T }
func (v *T) pick(x int) *T { return v }
func use(a any) {}
func id(a any) any { return a }
func other(a any) any { return a }
func get(a any) (any, any) { return nil, a }
func pair(a any) (any, any) { return a, nil }
func tInt(t *T) int { return t.i }
func cell(a T) T {
    return a
}
func wrap(f func()) { f() }
func wrapArg(a any, f func()) { f() }
func apply(f func() int) int { return f() }
func discard(f func() int) int { return 0 }
func touch(a *int) {}
";

const FORMS: [(&str, &str, &str); 4] = [
    ("plain", "{", "}"),
    ("iife", "func() {", "}()"),
    ("callback", "wrap(func() {", "})"),
    ("bound", "g := func() {", "}\ng()"),
];

#[derive(Default)]
struct Snapshot {
    nodes: BTreeSet<(usize, String, VarAccess)>,
    pairs: BTreeSet<((usize, String, &'static str), (usize, String, &'static str))>,
    flat: BTreeSet<usize>,
    framed: BTreeSet<usize>,
}

fn parity_cases() -> impl Iterator<Item = [&'static str; 5]> {
    include_str!("go_literal_cases.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let parts: Vec<_> = line.split('|').collect();
            parts.try_into().unwrap_or_else(|_| panic!("{line}"))
        })
}

fn render_parity(
    ty: &str,
    body: &str,
    sinks: &str,
    inside: bool,
    inline: bool,
    open: &str,
    close: &str,
) -> (String, usize, usize) {
    let outside = if inside { "" } else { "x := source()" };
    let seed = if inside { "x := source()" } else { "" };
    let head = format!("{PARITY_PRELUDE}func source() {ty} {{ panic(0) }}\nfunc host() {{\n{outside}\n{open}\n{seed}\n");
    let body_line = head.lines().count() + 1;
    let body = body.replace('~', if inline { "; " } else { "\n" });
    let sink_line = body_line + body.lines().count();
    let sinks = sinks
        .split('~')
        .filter(|s| !s.is_empty())
        .map(|s| format!("use({s})"))
        .collect::<Vec<_>>()
        .join("\n");
    (
        format!("{head}{body}\n{sinks}\n{close}\n}}\n"),
        body_line,
        sink_line,
    )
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

#[test]
fn same_line_var_initializer_keeps_the_call_result_flow() {
    for (_, open, close) in &FORMS[2..] {
        let (source, _, sink) = render_parity(
            "T",
            "c := cell(x); var y = c.i",
            "y",
            false,
            false,
            open,
            close,
        );
        let graph = build("m.go", &source, Language::Go);
        let ret = source.find("return a\n}").unwrap() + "return ".len();
        let seed = graph.node_indices().find(|&i| matches!(graph.node(i),
            CpgNode::Variable { access: VarAccess::Use, start_byte, .. } if *start_byte == ret
        )).unwrap();
        assert!(
            graph
                .taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
                .frontier()
                .iter()
                .any(|&i| matches!(graph.node(i),
                    CpgNode::Variable { line, .. } if *line == sink
                )),
            "{open}: the return no longer reaches use(y)"
        );
    }
}

#[test]
fn plain_and_literal_statements_use_the_same_flow_rules() {
    let known = include_str!("go_literal_known_differences.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .collect::<BTreeSet<_>>();
    let mut actual = BTreeSet::new();
    for [row, ty, body, sinks, required] in parity_cases() {
        let mut differences = BTreeSet::new();
        for inside in [false, true] {
            for inline in [false, true] {
                let (program, _, _) = render_parity(ty, body, sinks, inside, inline, "{", "}");
                let plain = parity_snapshot(&program);
                for (form, open, close) in FORMS {
                    let (program, body_line, sink_line) =
                        render_parity(ty, body, sinks, inside, inline, open, close);
                    let close_line = program.lines().count() - if form == "bound" { 2 } else { 1 };
                    let literal = parity_snapshot(&program);
                    if !inline {
                        let path = match row {
                            "parenthesized-element" => Some("s.m[]"),
                            "field-overwrite" => Some("c.i"),
                            _ => None,
                        };
                        if let Some(path) = path {
                            assert!(
                                !literal.nodes.contains(&(
                                    body_line + 2,
                                    path.to_owned(),
                                    VarAccess::Use
                                )),
                                "{row} {form}: invented a read at the store"
                            );
                        }
                    }
                    for marker in required.split(',').filter(|marker| *marker != "-") {
                        let (origin, index) = if let Some(index) = marker.strip_prefix('b') {
                            (body_line, if inline { "1" } else { index })
                        } else {
                            (sink_line, marker)
                        };
                        let line = origin + index.parse::<usize>().unwrap() - 1;
                        assert!(
                            literal.framed.contains(&line),
                            "{row} {form} inside={inside} inline={inline}: lost line {line} ({marker})"
                        );
                    }
                    for (index, _) in sinks.split('~').filter(|s| !s.is_empty()).enumerate() {
                        let ordinal = (index + 1).to_string();
                        if literal.framed.contains(&(sink_line + index))
                            && !required.split(',').any(|marker| marker == ordinal)
                        {
                            differences.insert(format!(
                                "{form}:extra-sink-{ordinal}-{}-{}",
                                if inside { "inside" } else { "outside" },
                                if inline { "inline" } else { "separate" }
                            ));
                        }
                    }
                    // The opening/closing statements are scaffolding, including
                    // the binding and call of g in the bound form.
                    let in_program = |line| line != body_line - 2 && line < close_line;
                    macro_rules! compare {
                        ($field:ident, $keep:expr) => {
                            for (name, left, right) in [
                                ("plain-only", &plain.$field, &literal.$field),
                                ("literal-only", &literal.$field, &plain.$field),
                            ] {
                                if left.difference(right).any($keep) {
                                    differences
                                        .insert(format!("{form}:{name}-{}", stringify!($field)));
                                }
                            }
                        };
                    }
                    compare!(nodes, |&(line, _, _)| in_program(line));
                    compare!(pairs, |&((from, _, _), (to, _, _))| in_program(from)
                        && in_program(to));
                    compare!(flat, |&line| in_program(line));
                    compare!(framed, |&line| in_program(line));
                }
            }
        }
        if !differences.is_empty() {
            actual.insert(format!(
                "{row} {}",
                differences.into_iter().collect::<Vec<_>>().join(",")
            ));
        }
    }
    let actual: BTreeSet<_> = actual.iter().map(String::as_str).collect();
    let resolved: Vec<_> = known.difference(&actual).copied().collect();
    let new: Vec<_> = actual.difference(&known).copied().collect();
    assert!(
        resolved.is_empty() && new.is_empty(),
        "resolved differences:\n{}\nnew differences:\n{}",
        resolved.join("\n"),
        new.join("\n")
    );
}
