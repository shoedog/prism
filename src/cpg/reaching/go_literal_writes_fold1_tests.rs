//! Go A1 (#1089), review round 1 of PR #1099: the O2 field proof reads only types declared once at
//! the top level of the file (F2), and a read inside the writing literal is never certified (F3).
//! Each `moves` row failed on 2c175b2ba; each `keeps` row is its negative control. The programs are
//! parsed, never executed.
use super::fields::StructTable;
use super::tests::go;
use super::*;
use crate::cpg::CodePropertyGraph;

const EXACT: Option<FlowConfidence> = Some(FlowConfidence::Exact);
const CI: Option<FlowConfidence> = Some(CFG_INCOMPLETE);

/// The label of the edge `path@<line of from> -> *@<line of to>` in `file` of a package of several
/// files, the `to` line being searched after the `from` line.
fn edge_in(
    files: &[(&str, &str)],
    file: &str,
    path: &str,
    from: &str,
    to: &str,
) -> Option<FlowConfidence> {
    let parsed: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|(name, source)| {
            let parsed = ParsedFile::parse(name, source, Language::Go).unwrap();
            ((*name).to_owned(), parsed)
        })
        .collect();
    let source = files.iter().find(|(name, _)| *name == file).unwrap().1;
    let line = |marker: &str, after: usize| {
        source
            .lines()
            .enumerate()
            .skip(after)
            .find(|(_, l)| l.contains(marker))
            .map(|(i, _)| i + 1)
            .unwrap_or_else(|| panic!("no line holds {marker:?} after line {after}"))
    };
    let graph = CodePropertyGraph::build(&parsed);
    let from_line = line(from, 0);
    let to_line = line(to, from_line);
    let found = graph
        .dfg
        .edges()
        .iter()
        .find(|e| {
            e.from.file == file
                && e.from.path.to_string() == path
                && e.from.line == from_line
                && e.to.line == to_line
        })
        .map(|e| graph.dfg.label(e.from, e.to));
    found.flatten()
}

const B_GO: &str = "package pkg\n\ntype Inner struct{ F int }\ntype T struct{ Inner }\n";

/// a.go: `var s T; s.F = 1; go func() { s.Inner.F = 2 }(); return s.F` under `head`, the package's
/// `T` (in b.go) embedding `Inner`, so `s.F` is `s.Inner.F`.
fn promoted(head: &str) -> String {
    format!(
        "package pkg\n\n{head}\nfunc f() int {{\n\tvar s T\n\ts.F = 1\n\tgo func() {{\n\t\ts.Inner.F = 2\n\t}}()\n\treturn s.F\n}}\n"
    )
}

#[test]
fn f2_a_local_type_of_another_function_is_not_the_type_of_the_root() {
    // The local `T` of `unrelated` has two direct fields `F` and `Inner`; the `T` that `var s T`
    // names is the package's, which embeds `Inner`.
    let local = "func unrelated() {\n\ttype T struct {\n\t\tF     int\n\t\tInner Inner\n\t}\n\t_ = T{}\n}\n";
    let a = promoted(local);
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a), ("pkg/b.go", B_GO)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        CI
    );
    // A local type in a function literal or a block, and a type parameter, are local too.
    for head in [
        "func unrelated() {\n\t_ = func() {\n\t\ttype T struct {\n\t\t\tF     int\n\t\t\tInner Inner\n\t\t}\n\t}\n}\n",
        "func unrelated() {\n\t{\n\t\ttype T = struct {\n\t\t\tF     int\n\t\t\tInner Inner\n\t\t}\n\t}\n}\n",
    ] {
        let a = promoted(head);
        assert_eq!(
            edge_in(&[("pkg/a.go", &a), ("pkg/b.go", B_GO)], "pkg/a.go", "s.F", "s.F = 1", "return s.F"),
            CI,
            "{head}"
        );
    }
}

#[test]
fn f2_keeps_a_top_level_type_declared_once_in_the_file() {
    // The same shape, `T` declared once at the top level of a.go with two direct fields: proved.
    let a =
        promoted("type Inner struct{ F int }\ntype T struct {\n\tF     int\n\tInner Inner\n}\n");
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        EXACT
    );
}

#[test]
fn f2_the_table_reads_top_level_types_only() {
    let parsed = go("package pkg\n\ntype A struct{ x, y int }\ntype B struct{ x, y int }\n\nfunc f() {\n\ttype B struct{ x, y int }\n\t_ = B{}\n}\n\nfunc g[A any]() {}\n");
    let table = StructTable::of_file(&parsed);
    // `A` is also a type parameter, `B` also a local type: neither is proved.
    assert!(!table.disjoint("A", &[], "x", "y"));
    assert!(!table.disjoint("B", &[], "x", "y"));
    let once = go("package pkg\n\ntype A struct{ x, y int }\n");
    assert!(StructTable::of_file(&once).disjoint("A", &[], "x", "y"));
}

/// a.go: a package `T` with direct fields `F` and `Inner` and a `U` embedding `Inner`; `s := new(T)`
/// under `prelude`, where `new` may be a user function returning `*U`.
fn new_route(prelude: &str, file_tail: &str) -> String {
    format!(
        "package pkg\n\ntype Inner struct{{ F int }}\ntype T struct {{\n\tF     int\n\tInner Inner\n}}\ntype U struct{{ Inner }}\n{file_tail}\nfunc f() int {{\n{prelude}\n\ts := new(T)\n\ts.F = 1\n\tgo func() {{\n\t\ts.Inner.F = 2\n\t}}()\n\treturn s.F\n}}\n"
    )
}

#[test]
fn f2_a_shadowed_new_does_not_spell_the_root_type() {
    // `new` is a local function of the owner and `T` a local value: `s` is a `*U`.
    let a = new_route("\tnew := func(int) *U { return &U{} }\n\tT := 0", "");
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        CI
    );
    // `new` is a package function of another file; `T` a local value of the owner.
    let a = new_route("\tT := 0", "");
    let b = "package pkg\n\nfunc new(int) *U { return &U{} }\n";
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a), ("pkg/b.go", b)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        CI
    );
    // `new` is declared elsewhere in the file (here a parameter of another function).
    let a = new_route("", "func other(new int) { _ = new }\n");
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        CI
    );
}

#[test]
fn f2_keeps_the_builtin_new_of_a_top_level_type() {
    let a = new_route("", "");
    assert_eq!(
        edge_in(
            &[("pkg/a.go", &a)],
            "pkg/a.go",
            "s.F",
            "s.F = 1",
            "return s.F"
        ),
        EXACT
    );
}

const OPERANDS: &str = "type S struct{ F int }\ntype N struct{ In S }\ntype L []S\n\nfunc (L) M() int { return 0 }\nfunc g(int) S { return S{} }\n";

/// `x := 0; return func() int { x++; return <read> }()`: the literal writes `x` and then reads it
/// inside a selector's operand.
fn operand_read(read: &str) -> String {
    format!(
        "package pkg\n\n{OPERANDS}\nfunc f(a [2]S, b [2]N, l L) int {{\n\tx := 0\n\treturn func() int {{\n\t\tx++\n\t\treturn {read}\n\t}}()\n}}\n"
    )
}

/// The selector operand shapes of a read of `x` inside a literal.
const SHAPES: [&str; 6] = [
    "a[x].F",
    "g(x).F",
    "(a[x]).F",
    "l[x:].M()",
    "b[x].In.F",
    "a[(x)].F",
];

#[test]
fn f3_a_read_in_a_selector_operand_inside_the_writing_literal_is_not_exact() {
    for read in SHAPES {
        let source = operand_read(read);
        assert_eq!(
            edge_in(
                &[("pkg/a.go", &source)],
                "pkg/a.go",
                "x",
                "x := 0",
                &format!("return {read}")
            ),
            CI,
            "{read}"
        );
    }
}

#[test]
fn f3_keeps_the_same_read_in_direct_code() {
    for read in SHAPES {
        let source = format!(
            "package pkg\n\n{OPERANDS}\nfunc f(a [2]S, b [2]N, l L) int {{\n\tx := 0\n\tfunc() {{\n\t\t_ = 1\n\t}}()\n\treturn {read}\n}}\n"
        );
        assert_eq!(
            edge_in(
                &[("pkg/a.go", &source)],
                "pkg/a.go",
                "x",
                "x := 0",
                &format!("return {read}")
            ),
            EXACT,
            "{read}"
        );
    }
}
