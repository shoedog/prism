//! Go A1 (#1089): the write inventory's target reading, the file-local field proof, the creation
//! statement, the fence, and one label row per rule path (each `moves` row fails on base, each
//! `keeps` row is its negative control). The programs are parsed, never executed.
use super::fields::StructTable;
use super::targets::{read, reassigning_targets};
use super::*;
use crate::cpg::CodePropertyGraph;

pub(super) fn go(source: &str) -> ParsedFile {
    ParsedFile::parse("pkg/a.go", source, Language::Go).unwrap()
}

/// `(path, plain, fallback)` of every reassigning target spelled in the file's literals.
pub(super) fn targets_of(body: &str) -> Vec<(String, bool, bool)> {
    let parsed = go(&format!(
        "package pkg\n\nfunc f() {{\n\tg(func() {{\n{body}\n\t}})\n}}\n"
    ));
    let mut literals = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "func_literal" {
            literals.push(node);
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    let mut sites = Vec::new();
    for literal in literals {
        reassigning_targets(literal, &mut sites);
    }
    sites
        .into_iter()
        .flat_map(|site| read(&parsed, site))
        .map(|t| (t.path.to_string(), t.plain, t.fallback))
        .collect()
}

#[test]
fn the_module_never_takes_a_child_by_position() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cpg/reaching");
    for file in [
        "go_literal_writes.rs",
        "go_literal_writes/targets.rs",
        "go_literal_writes/fields.rs",
    ] {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        let needle = ["named_child", "("].concat();
        assert!(!text.contains(&needle), "{file} reads a child by position");
    }
}

#[test]
fn target_reading_is_total_and_skips_comment_extras() {
    let t = |p: &str, plain: bool, fallback: bool| (p.to_owned(), plain, fallback);
    assert_eq!(targets_of("x = 2"), vec![t("x", true, false)]);
    assert_eq!(targets_of("x++"), vec![t("x", true, false)]);
    assert_eq!(targets_of("(x)++"), vec![t("x", false, false)]);
    assert_eq!(targets_of("(/* c */ x)++"), vec![t("x", false, false)]);
    assert_eq!(targets_of("(/* c */ x) = 2"), vec![t("x", false, false)]);
    assert_eq!(targets_of("*p = 2"), vec![t("p", false, false)]);
    assert_eq!(targets_of("s.f.g += 1"), vec![t("s.f.g", false, false)]);
    // An element store is one component below its collection, and nothing is recorded below it.
    assert_eq!(targets_of("ts[0].g++"), vec![t("ts[]", false, false)]);
    assert_eq!(targets_of("a[i][j] = 1"), vec![t("a[]", false, false)]);
    // The path limit: recorded at the cut.
    assert_eq!(
        targets_of("s.a.b.c.d.e.f = 1"),
        vec![t("s.a.b.c.d.e", false, false)]
    );
    // The fallback: every identifier of an unclassified target, never plain.
    assert_eq!(
        targets_of("(*ptrOf(&x))++"),
        vec![t("ptrOf", false, true), t("x", false, true)]
    );
    assert_eq!(targets_of("_ = 2"), vec![]);
    assert_eq!(
        targets_of("for _, x = range xs {\n}"),
        vec![t("x", true, false)]
    );
    assert_eq!(
        targets_of("select {\ncase x = <-ch:\n}"),
        vec![t("x", true, false)]
    );
    // Introducing targets declare variables of the literal and are not reassignments.
    assert_eq!(
        targets_of("x := 5\nvar y int\nfor _, z := range xs {\n}"),
        vec![]
    );
}

#[test]
fn field_proof_needs_direct_named_fields_of_a_struct_declared_once_in_the_file() {
    let parsed = go("package pkg\n\ntype In struct{ F int }\ntype Out struct {\n\tIn\n\tG int\n\tP *Pair\n}\ntype Pair struct{ A, B int }\ntype Twice struct{ A, B int }\ntype Gen[T any] struct{ A, B T }\n\nfunc f() {\n\ttype Twice int\n}\n");
    let table = StructTable::of_file(&parsed);
    let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(table.disjoint("Pair", &[], "A", "B"));
    assert!(table.disjoint("Out", &v(&["P"]), "A", "B"));
    assert!(table.disjoint("Out", &[], "G", "P"));
    // An embedded component can promote a field: never proved.
    assert!(!table.disjoint("Out", &[], "In", "F"));
    assert!(!table.disjoint("Out", &[], "G", "F"));
    assert!(!table.disjoint("Out", &v(&["In"]), "F", "G"));
    // `[]`, a type declared twice, a generic type, an unknown type.
    assert!(!table.disjoint("Pair", &[], "A", "[]"));
    assert!(!table.disjoint("Twice", &[], "A", "B"));
    assert!(!table.disjoint("Gen", &[], "A", "B"));
    assert!(!table.disjoint("T", &[], "f", "g"));
}

#[test]
fn a_literal_in_a_case_header_is_created_by_its_select_or_switch() {
    let parsed = go("package pkg\n\nfunc f(ch chan int, k int) {\n\tselect {\n\tdefault:\n\tcase ch <- func() int { return 0 }():\n\t}\n\tswitch {\n\tdefault:\n\tcase k == func() int { return 0 }():\n\t\tg(func() {})\n\t}\n\tgo func() {}()\n}\n");
    let mut found = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "func_literal" {
            let s = creation_statement(node);
            found.push((node.start_position().row + 1, s.kind().to_owned()));
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    found.sort();
    assert_eq!(
        found,
        vec![
            (6, "select_statement".to_owned()),
            (10, "expression_switch_statement".to_owned()),
            (11, "expression_statement".to_owned()),
            (13, "go_statement".to_owned()),
        ]
    );
}

#[test]
fn the_facts_exist_only_for_go_owners_with_a_literal_write() {
    let check = |source: &str, language: Language, expect: bool| {
        let parsed = ParsedFile::parse("a", source, language).unwrap();
        let owner = parsed.all_functions()[0];
        let facts = BindingFacts::new(&parsed, &owner, &[], std::iter::empty());
        assert_eq!(
            GoLiteralWrites::build(&parsed, owner, &[], 0, &facts).is_some(),
            expect,
            "{source}"
        );
    };
    check(
        "package p\n\nfunc f() {\n\tx := 1\n\tg(func() { x = 2 })\n}\n",
        Language::Go,
        true,
    );
    check(
        "package p\n\nfunc f() {\n\tx := 1\n\tg(func() { use(x) })\n}\n",
        Language::Go,
        false,
    );
    check(
        "package p\n\nfunc f() {\n\tx := 1\n\tx = 2\n}\n",
        Language::Go,
        false,
    );
    check(
        "function f() { let x = 1; g(() => { x = 2; }); }\n",
        Language::JavaScript,
        false,
    );
}

/// The label of the edge `path@from -> *@to` of a one-file Go program (`f` is the owner).
fn label(body: &str, path: &str, from: usize, to: usize) -> Option<FlowConfidence> {
    let source = format!(
        "package pkg\n\ntype T struct{{ f, g int }}\ntype In struct{{ F int }}\ntype Out struct {{\n\tIn\n}}\n\nfunc use(...interface{{}}) {{}}\nfunc run(f func()) {{ f() }}\n\nvar pkgX int\n\nfunc f(c bool, n int, ch chan int) {{\n{body}\n}}\n"
    );
    // The owner's body starts on line 15.
    let files = BTreeMap::from([("pkg/a.go".to_owned(), go(&source))]);
    let graph = CodePropertyGraph::build(&files);
    let found = graph
        .dfg
        .edges()
        .iter()
        .find(|e| {
            e.from.path.to_string() == path && e.from.line == from + 14 && e.to.line == to + 14
        })
        .map(|e| graph.dfg.label(e.from, e.to));
    found.flatten()
}

const EXACT: Option<FlowConfidence> = Some(FlowConfidence::Exact);
const CI: Option<FlowConfidence> = Some(CFG_INCOMPLETE);

#[test]
fn step0_and_l1_a_literal_def_kills_nothing_and_is_never_decided_by_the_reaching_sets() {
    let body = "\tx := 1\n\tg := func() {\n\t\tx = 2\n\t}\n\tx = 3\n\tg()\n\tuse(x)";
    // Base: `x@3 -> 7` killed by the direct write; the literal's own edge stays non-exact.
    assert_eq!(
        label(body, "x", 3, 7),
        CI,
        "L1: solver killed -> cfg_incomplete"
    );
    // The direct write after creation: base exact; a write of the literal can run in between.
    assert_eq!(label(body, "x", 5, 7), CI, "L2");
    // A binding-boundary `killed` does not depend on when the literal runs: the literal's own `x`
    // never reaches the outer read.
    let shadow = "\tx := 1\n\tfunc(x int) {\n\t\tx = 7\n\t\tuse(x)\n\t}(3)\n\tuse(x)";
    assert!(matches!(
        label(shadow, "x", 3, 6),
        Some(FlowConfidence::NameOnly(FlowDoubt::Killed { .. })) | None
    ));
    assert_eq!(label(shadow, "x", 1, 6), EXACT);
}

#[test]
fn l2_keeps_exact_only_under_the_certificate() {
    // keeps: the read precedes the creation statement (S1, S2, O1, O2, O3 hold).
    assert_eq!(
        label(
            "\tx := 1\n\tuse(x)\n\tgo func() {\n\t\tx = 2\n\t}()",
            "x",
            1,
            2
        ),
        EXACT
    );
    // keeps: the literal declares its own `x` (introducing target, attachment binding).
    assert_eq!(
        label(
            "\tx := 1\n\trun(func() {\n\t\tx := 5\n\t\tx++\n\t\tuse(x)\n\t})\n\tuse(x)",
            "x",
            1,
            7
        ),
        EXACT
    );
    // moves (O2): the creation statement precedes the read; `x++` has no def (source 2).
    assert_eq!(
        label(
            "\tx := 1\n\trun(func() {\n\t\tx++\n\t})\n\tuse(x)",
            "x",
            1,
            5
        ),
        CI
    );
    // moves: the write precedes the literal's own declaration, so it writes the outer `x`.
    assert_eq!(
        label(
            "\tx := 1\n\trun(func() {\n\t\tx = 2\n\t\tx := 5\n\t\tuse(x)\n\t})\n\tuse(x)",
            "x",
            1,
            7
        ),
        CI
    );
    // moves (O3): a loop holds the read and the creation statement.
    assert_eq!(label("\tx := 1\n\tfor i := 0; i < n; i++ {\n\t\tuse(x)\n\t\trun(func() {\n\t\t\tx = 2\n\t\t})\n\t}", "x", 1, 3), CI);
    // moves (projection): a literal in a case header is created by its `select`.
    assert_eq!(label("\tx := 1\n\tselect {\n\tdefault:\n\t\tuse(x)\n\tcase ch <- func() int { x = 2; return 0 }():\n\t}", "x", 1, 4), CI);
    // moves (O1): a label in the owner.
    assert_eq!(
        label(
            "\tx := 1\n\tuse(x)\nL:\n\tgo func() {\n\t\tx = 2\n\t}()\n\tgoto L",
            "x",
            1,
            2
        ),
        CI
    );
    // moves (S1): a package-level name.
    assert_eq!(
        label(
            "\tpkgX = 1\n\tuse(pkgX)\n\tgo func() {\n\t\tpkgX = 2\n\t}()",
            "pkgX",
            1,
            2
        ),
        CI
    );
    // moves (S2): a field path, even before the creation statement.
    assert_eq!(
        label(
            "\tvar s T\n\ts.f = 1\n\tuse(s.f)\n\tgo func() {\n\t\ts.f = 2\n\t}()",
            "s.f",
            2,
            3
        ),
        CI
    );
    // moves (S2): a write that is not plain.
    assert_eq!(
        label(
            "\tx := 1\n\tuse(x)\n\tgo func() {\n\t\t(x) = 2\n\t}()",
            "x",
            1,
            2
        ),
        CI
    );
}

#[test]
fn overlap_o2_pairs_promoted_spellings_unless_proved_disjoint() {
    // moves: `s.In.F` can be `s.F`.
    assert_eq!(
        label(
            "\tvar s Out\n\ts.F = 1\n\trun(func() {\n\t\ts.In.F = 2\n\t})\n\tuse(s.F)",
            "s.F",
            2,
            6
        ),
        CI
    );
    // keeps: `s.g` and `s.f` are two direct fields of `T`, declared in this file.
    assert_eq!(
        label(
            "\tvar s T\n\ts.f = 1\n\trun(func() {\n\t\ts.g = 2\n\t})\n\tuse(s.f)",
            "s.f",
            2,
            6
        ),
        EXACT
    );
    // keeps: an element store does not affect its collection's own path.
    assert_eq!(
        label(
            "\ta := make([]int, 1)\n\trun(func() {\n\t\ta[0] = 2\n\t})\n\tuse(a)",
            "a",
            1,
            5
        ),
        EXACT
    );
}

#[test]
fn rule_r_downgrades_a_recall_edge_written_by_a_literal_that_does_not_hold_the_read() {
    // moves: `s.f@2 -> use(s)@6` is a recall edge; the literal writes the contribution.
    assert_eq!(
        label(
            "\tvar s T\n\ts.f = 1\n\tgo func() {\n\t\ts.f = 2\n\t}()\n\tuse(s)",
            "s.f",
            2,
            6
        ),
        CI
    );
    // keeps: the literal's `s` is its own variable.
    assert_eq!(label("\tvar s T\n\ts.f = 1\n\trun(func() {\n\t\tvar s T\n\t\ts.f = 2\n\t\tuse(s)\n\t})\n\tuse(s)", "s.f", 2, 8), EXACT);
    // keeps: a sibling field proved disjoint.
    assert_eq!(
        label(
            "\tvar s T\n\ts.f = 1\n\tgo func() {\n\t\ts.g = 2\n\t}()\n\tuse(s)",
            "s.f",
            2,
            6
        ),
        EXACT
    );
}
