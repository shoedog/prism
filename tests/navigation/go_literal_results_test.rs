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

fn check_reads(statement: &str, reads: &[(&str, usize)], writes: &[(&str, usize)]) {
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
    let source = "fn get(x: i32) -> (i32, i32) { (0, x) }
fn host(e: i32) {
    with(|| {
        let (a, b) = get(e);
        look(a);
        look(b);
    });
}
fn with(f: impl FnOnce()) { f(); }
fn look(x: i32) {}
";
    let cpg = build("lib.rs", source, Language::Rust);
    let at = source.find("(a, b) =").unwrap();
    let targets = [at + 1, at + 4];
    let rhs = source.find("get(e)").unwrap() + 4;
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
    assert!(uses.contains(&rhs), "closure let lost its initializer read");
    assert!(
        targets.iter().all(|target| !uses.contains(target)),
        "tuple let published target Uses at {targets:?}"
    );
}
