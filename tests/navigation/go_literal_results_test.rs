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

fn check_go(body: &str, root: &str, expected: &[(&str, VarAccess, &str)]) {
    use VarAccess::{Def, Use};
    let source = format!("{GO}{body}\n}}\n");
    let cpg = build("m.go", &source, Language::Go);
    let root_at = source.find(root).unwrap() + root.len() - 1;
    let root_access = if root.starts_with("host(") { Def } else { Use };
    let seed = cpg
        .node_indices()
        .find(|&i| matches!(cpg.node(i), CpgNode::Variable { access, start_byte, .. } if *access == root_access && *start_byte == root_at))
        .expect("source occurrence");
    let trace = cpg.taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On);
    let mut actual: Vec<_> = trace
        .frontier()
        .into_iter()
        .filter(|&i| i != seed)
        .filter_map(|i| match cpg.node(i) {
            CpgNode::Variable {
                function,
                path,
                start_byte,
                access,
                ..
            } if function == "host" => Some((path.to_string(), *access, *start_byte)),
            _ => None,
        })
        .collect();
    actual.sort();
    let mut want: Vec<_> = expected
        .iter()
        .map(|&(path, access, marker)| {
            let start = source
                .find(marker)
                .unwrap_or_else(|| panic!("missing marker {marker}"));
            let byte = match access {
                Def => start + marker.find(path).unwrap(),
                Use if marker.starts_with("look(") => start + 5,
                Use => start + marker.rfind(path).unwrap(),
            };
            (path.to_owned(), access, byte)
        })
        .collect();
    want.sort();
    assert_eq!(actual, want, "{body}");
}

macro_rules! check_pair {
    ($name:ident, $wrapper:literal, $statement:literal) => {
        #[test]
        fn $name() {
            use VarAccess::{Def, Use};
            let body = format!($wrapper, concat!($statement, "\nlook(a)\nlook(b)"));
            check_go(
                &body,
                "return 0, x",
                &[("b", Def, $statement), ("b", Use, "look(b)")],
            );
        }
    };
}

check_pair!(plain_control, "{}", "a, b := pair(e)");
check_pair!(short_callback, "with(func() {{\n{}\n}})", "a, b := pair(e)");
check_pair!(
    plain_assignment,
    "with(func() {{\nvar a, b int\n{}\n}})",
    "a, b = pair(e)"
);
check_pair!(var_spec, "with(func() {{\n{}\n}})", "var a, b = pair(e)");
check_pair!(
    var_group,
    "with(func() {{\n{}\n}})",
    "var (
a, b = pair(e)
)"
);
check_pair!(
    nested_literal,
    "with(func() {{\nwith(func() {{\n{}\n}})\n}})",
    "a, b := pair(e)"
);
check_pair!(
    deferred_literal,
    "defer func() {{\n{}\n}}()",
    "a, b := pair(e)"
);
check_pair!(
    goroutine_literal,
    "go func() {{\n{}\n}}()",
    "a, b := pair(e)"
);
check_pair!(
    bound_literal,
    "f := func() {{\n{}\n}}\nf()",
    "a, b := pair(e)"
);
check_pair!(
    composite_literal,
    "fs := []func(){{func() {{\n{}\n}}}}\nfs[0]()",
    "a, b := pair(e)"
);

#[test]
fn scalar_result_and_separate_declaration() {
    use VarAccess::{Def, Use};
    check_go(
        "with(func() {\na := 0\nb := id(e)\nlook(a)\nlook(b)\n})",
        "return x",
        &[("b", Def, "b := id(e)"), ("b", Use, "look(b)")],
    );
}

fn check_store_arguments(statement: &str, literal: bool, reads: usize, sinks: &[&str]) {
    use VarAccess::{Def, Use};
    let body = if literal {
        format!("func() {{ {statement} }}()")
    } else {
        statement.to_owned()
    };
    let initial = if statement == "x = 2" { "1" } else { "get()" };
    let source = format!(
        "package m
type W struct {{ f int; p *int; a *W }}
func get() *W {{ return nil }}
func sink(w *W) {{}}
func fw(w *W) int {{
    sink(w)
    return 1
}}
func h(w *W) int {{
    sink(w)
    return 2
}}
func host(m map[*W]int) {{
    x := {initial}
    var y int
    _ = y
    {body}
}}
"
    );
    let cpg = build("m.go", &source, Language::Go);
    let at = source.find(statement).unwrap();
    let seed = cpg.node_indices().find(|&i| matches!(cpg.node(i),
        CpgNode::Variable { access: Def, start_byte, .. } if *start_byte == source.find("x :=").unwrap()
    )).unwrap();
    let frontier = cpg
        .taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
        .frontier();
    let mut reached = Vec::new();
    for (callee, offset) in [("fw", 0), ("h", 1)] {
        let sink_at = source.match_indices("sink(w)").nth(offset).unwrap().0 + 5;
        if frontier.iter().any(|&i| {
            matches!(cpg.node(i),
                CpgNode::Variable { access: Use, start_byte, .. } if *start_byte == sink_at
            )
        }) {
            reached.push(callee);
        }
    }
    assert_eq!(reached, sinks, "{statement}: sinks reached");
    let actual: Vec<_> = cpg
        .node_indices()
        .filter_map(|i| match cpg.node(i) {
            CpgNode::Variable {
                access: Use,
                start_byte,
                path,
                ..
            } if path.is_simple()
                && path.base == "x"
                && (at..at + statement.len()).contains(start_byte) =>
            {
                assert!(
                    frontier.contains(&i),
                    "{statement}: source did not reach x at offset {}",
                    start_byte - at
                );
                Some(start_byte - at)
            }
            _ => None,
        })
        .collect();
    let expected: Vec<_> = statement
        .match_indices('x')
        .skip(usize::from(!literal))
        .map(|(i, _)| i)
        .take(reads)
        .collect();
    assert_eq!(actual, expected, "{statement}: x read order");
}

macro_rules! store_arguments {
    ($name:ident, $stmt:literal, $literal:literal, $reads:literal, $sinks:expr) => {
        #[test]
        fn $name() {
            check_store_arguments($stmt, $literal, $reads, $sinks);
        }
    };
}

store_arguments!(store_args_field, "x.f = fw(x)", true, 2, &["fw"]);
store_arguments!(store_args_index, "m[x] = fw(x)", true, 2, &["fw"]);
store_arguments!(store_args_deref, "*x.p = fw(x)", true, 2, &["fw"]);
store_arguments!(store_args_parallel, "x.f, y = fw(x), 1", true, 2, &["fw"]);
store_arguments!(store_args_nested_field, "x.a.f = fw(x.a)", true, 2, &["fw"]);
store_arguments!(store_args_if, "if true { x.f = fw(x) }", true, 2, &["fw"]);
store_arguments!(
    store_args_two_calls,
    "x.f = fw(x) + h(x)",
    true,
    3,
    &["fw", "h"]
);
store_arguments!(
    store_args_read_order,
    "x.f, y = fw(x), h(x)",
    true,
    3,
    &["fw", "h"]
);
store_arguments!(store_args_write_only, "x = 2", true, 0, &[]);
store_arguments!(store_args_operand_only, "x.f = 1", true, 1, &[]);
store_arguments!(
    store_args_next_statement,
    "x.f = 1; fw(x)",
    true,
    2,
    &["fw"]
);
store_arguments!(store_args_plain, "x.f = fw(x)", false, 1, &["fw"]);

#[test]
fn two_call_results() {
    use VarAccess::{Def, Use};
    let body = "a, b := id(e), other(y)\nlook(a)\nlook(b)";
    let want = [("a", Def, "a, b :="), ("a", Use, "look(a)")];
    check_go(body, "return x", &want);
    check_go(&format!("with(func() {{\n{body}\n}})"), "return x", &want);
}

#[test]
fn same_line_statements() {
    use VarAccess::{Def, Use};
    check_go(
        "with(func() {\na, b := pair(e); c := b; unrelated := 0\nlook(a)\nlook(b)\nlook(c)\nlook(unrelated)\n})",
        "return 0, x",
        &[
            ("b", Def, "a, b :="), ("b", Use, "look(b)"), ("c", Def, "c := b"),
            ("c", Use, "look(c)"), ("b", Use, "c := b"),
        ],
    );
}

#[test]
fn swap_reads_old_values() {
    use VarAccess::{Def, Use};
    check_go(
        "with(func() {\na := id(e)\nb := 0\na, b = b, a; look(a); look(b)\n})",
        "b, a",
        &[("b", Def, "a, b ="), ("b", Use, "look(b)")],
    );
}

fn check_reads(
    statement: &str,
    reads: &[(&str, usize)],
    writes: &[(&str, usize)],
) -> CodePropertyGraph {
    let body = format!("with(func() {{\nvar b int\nx := e\nm := map[int]int{{}}\nk := 0\np := struct{{f int}}{{}}\n{statement}\nlook(b)\n}})");
    let source = format!("{GO}{body}\n}}\n");
    let cpg = build("m.go", &source, Language::Go);
    let at = source.find(statement).unwrap();
    let actual: Vec<_> = cpg
        .node_indices()
        .filter_map(|i| match cpg.node(i) {
            CpgNode::Variable {
                path,
                access: VarAccess::Use,
                start_byte,
                ..
            } if (at..at + statement.len()).contains(start_byte) => {
                Some((path.to_string(), start_byte - at))
            }
            _ => None,
        })
        .collect();
    let wanted: Vec<_> = reads
        .iter()
        .filter(|(path, byte)| !actual.contains(&(path.to_string(), *byte)))
        .collect();
    let fabricated: Vec<_> = writes
        .iter()
        .filter(|(path, byte)| actual.contains(&(path.to_string(), *byte)))
        .collect();
    assert!(wanted.is_empty() && fabricated.is_empty(), "{statement}: missing reads {wanted:?}, write-only Uses {fabricated:?}; actual Uses {actual:?}");
    cpg
}

#[test]
fn read_and_write() {
    check_reads("x, b = pair(x)", &[("x", 12)], &[("x", 0), ("b", 3)]);
}

#[test]
fn index_operand_reads() {
    check_reads("m[k], b = pair(e)", &[("m", 0), ("k", 2)], &[("b", 6)]);
}

#[test]
fn selector_receiver_reads() {
    check_reads("p.f, b = pair(e)", &[("p", 0)], &[("p.f", 0), ("b", 5)]);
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
fn cached_graph_keeps_literal_slot_and_write_order() {
    use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};

    let source = format!(
        "{GO}with(func() {{\na, b := pair(e); c := b; unrelated := 0\nlook(a)\nlook(c)\nlook(unrelated)\n}})\n}}\n"
    );
    let cold = build("m.go", &source, Language::Go);
    let seed_at = source.find("return 0, x").unwrap() + "return 0, ".len();
    let seed = cold.node_indices().find(|&i| matches!(cold.node(i),
        CpgNode::Variable { access: VarAccess::Use, start_byte, .. } if *start_byte == seed_at
    )).unwrap();
    let hashes = compute_file_hashes(&BTreeMap::from([("m.go".into(), source)]));
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        save_cache(&cold, &hashes, false, dir.path()).unwrap(),
        SaveOutcome::Saved
    );
    let CacheResult::Hit(hit) = load_cache(&hashes, false, dir.path()) else {
        panic!("expected a full CPG cache hit");
    };
    let cold = cold.taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On);
    let warm = hit.taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On);
    assert_eq!(warm.parents_by_root, cold.parents_by_root);
    assert_eq!(warm.frontier(), cold.frontier());
    for idx in warm.frontier() {
        if let CpgNode::Variable { path, .. } = hit.node(idx) {
            assert!(path.base != "a" && path.base != "unrelated", "{path}");
        }
    }
}

#[test]
fn deferred_var_spec_registers_rhs_slots() {
    use VarAccess::{Def, Use};
    check_go(
        "defer func() {\nvar a, b = e, y\nlook(a)\nlook(b)\n}()",
        "host(e",
        &[
            ("e", Use, "b = e"),
            ("a", Def, "a, b ="),
            ("a", Use, "look(a)"),
        ],
    );
}

#[test]
fn indexed_and_selected_targets_keep_other_return_slot() {
    use VarAccess::{Def, Use};
    for lhs in ["m[k], b = pair(e)", "p.f, b = pair(e)"] {
        check_go(
            &format!("with(func() {{\nvar b int\nm := map[int]int{{}}\nk := 0\np := struct{{f int}}{{}}\n{lhs}\nlook(b)\n}})"),
            "return 0, x",
            &[("b", Def, lhs), ("b", Use, "look(b)")],
        );
    }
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
fn go_literal_bare_overwrite_with_same_field_name() {
    check_go_overwrite(
        "closurePtr := id(e)\nlook(closurePtr)\nclosurePtr = fr.closurePtr\nlook(closurePtr)",
        "closurePtr",
        true,
        None,
    );
}

#[test]
fn go_literal_bare_read_with_same_field_name() {
    check_go_overwrite("closurePtr := id(e)\nlook(closurePtr)\nclosurePtr = fr.closurePtr + closurePtr\nlook(closurePtr)", "closurePtr", true, Some(29));
    check_go_overwrite(
        "closurePtr := id(e)\nlook(closurePtr)\nclosurePtr = fr.closurePtr\nlook(closurePtr)",
        "closurePtr",
        false,
        Some(0),
    );
}

#[test]
fn go_literal_selector_store_keeps_call_operands() {
    let cpg = check_reads("p.f(x).g = e", &[("p", 0), ("p.f", 0), ("x", 4)], &[]);
    assert!(
        cpg.call_graph
            .calls
            .values()
            .flatten()
            .any(|site| { site.callee_name == "f" && site.qualifier.as_deref() == Some("p") }),
        "selector store lost the call p.f(x)"
    );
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
