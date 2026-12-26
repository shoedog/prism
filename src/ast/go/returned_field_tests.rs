//! `go_returned_field_base` (#1259): which returned field chains may also read their base.

use crate::ast::ParsedFile;
use crate::languages::Language;

const HEADER: &str = "package p\n\ntype T struct{ Name string; Items []T; Inner *T; m map[string]T }\n\nvar outer T\n\nfunc use(v ...any) {}\n\n";

/// The answers for the values of the returns of the last declared function or method, in order.
fn answers(rest: &str) -> Vec<Option<String>> {
    let source = format!("{HEADER}{rest}\n");
    let parsed = ParsedFile::parse("p/x.go", &source, Language::Go).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let owner = root
        .named_children(&mut cursor)
        .filter(|node| matches!(node.kind(), "function_declaration" | "method_declaration"))
        .last()
        .unwrap();
    parsed
        .return_value_nodes(&owner)
        .iter()
        .flat_map(|ret| &ret.values)
        .map(|value| parsed.go_returned_field_base(owner, (value.start_byte, value.end_byte)))
        .collect()
}

#[track_caller]
fn check(expected: Option<&str>, rows: &[&str]) {
    for row in rows {
        assert_eq!(answers(row), [expected.map(String::from)], "{row}");
    }
}

#[test]
fn a_formal_or_local_of_the_owner_is_the_base() {
    check(
        Some("p"),
        &[
            "func f(p T) string { return p.Name }",
            "func f(p *T) string { use(p); return p.Inner.Name }",
            "func f(p ...T) string { return p.Name }",
            "func f() (p T) { return p.Name }",
            "func f() string { p := outer; return p.Name }",
            "func f() string { var p T; return p.Name }",
            "func f() string { var (\n p T\n ); return p.Name }",
            "func f() string { p, q := outer, T{Name: \"x\"}; use(q); return p.Name }",
            "func f() string { p, ok := load(); use(ok); return p.Name }",
            "func f() string { for _, p := range outer.Items { return p.Name }; panic(0) }",
            // A positional literal fills no field by name.
            "func f() string { p := T{}; return p.Name }",
            // Writes through other names, and reads of the name, do not refuse.
            "func f(p T) string { var q T; q.Name = p.Name; q.Items[0] = p; return p.Name }",
            "func f(p T) string { use(T{Name: p.Name}, &T{Name: p.Name}); return p.Name }",
            "func f(p T) string { ch := make(chan T); ch <- p; return p.Name }",
            "func f() string { select { case p := <-ch: return p.Name } }",
            // Method declaration: the formal of a method.
            "func (t T) f(p T) string { return p.Name }",
        ],
    );
}

#[test]
fn the_operand_must_be_a_static_chain_on_one_line() {
    check(
        None,
        &[
            "func f(p T) string { return p.Items[0].Name }",
            "func f(p T) string { return p.Items[0:1][0].Name }",
            "func f(p T) string { return p.get().Name }",
            "func f(p T) string { return (p).Name }",
            "func f(p T) string { return (*p.Inner).Name }",
            "func f(p any) string { return p.(T).Name }",
            "func f(p T) string {\n return p.Inner.\n Name\n}",
            // Not a selector.
            "func f(p T) T { return p }",
            "func f(p T) int { return len(p.Name) }",
        ],
    );
}

#[test]
fn the_name_must_be_declared_once_in_the_owner_and_cover_the_operand() {
    check(
        None,
        &[
            "func f(q T) string { return outer.Name }",
            "func f(q T) string { return strings.Builder }",
            "func (p T) f() string { return p.Name }",
            "func f(p T) string { if true { p := outer; use(p) }; return p.Name }",
            "func f(p T) string { g := func(p T) {}; g(p); return p.Name }",
            "func f(p T) string { p, err := load(); use(err); return p.Name }",
            "func f() string { if true { p := outer; use(p) }; return outer.Name }",
            // Declared, but not where the operand is.
            "func f() string { if true { p := outer; use(p) }; return p.Name }",
            "func f() string { switch { case true: p := outer; use(p) }; return p.Name }",
            "func f() string { for p := outer; false; { use(p) }; return p.Name }",
            "func f(x any) string { switch p := x.(type) { default: use(p) }; return p.Name }",
            "func f() string { g := func() { p := outer; use(p) }; g(); return p.Name }",
            "func f() string { const p = 1; return p.Name }",
            "func f() string { type p struct{}; return p.Name }",
        ],
    );
    check(
        Some("p"),
        &[
            "func f(x any) string { switch p := x.(type) { case T: return p.Name }; panic(0) }",
            "func f() string { if p := outer; true { return p.Name }; panic(0) }",
        ],
    );
}

#[test]
fn a_write_through_the_name_or_its_address_refuses() {
    for write in [
        "p = outer",
        "p.Name = \"x\"",
        "p.Inner.Name += \"x\"",
        "p.Items[0].Name = \"x\"",
        "p.m[\"k\"] = outer",
        "*p.Inner = outer",
        "(p).Name = \"x\"",
        "p.get().Name = \"x\"",
        "p.Count++",
        "p.Count--",
        "_, p.Name = load()",
        "for p.Name = range outer.m {\n}",
        "for _, p = range outer.Items {\n}",
        "select { case p.Name = <-ch: }",
        "use(&p)",
        "use(&p.Name)",
        "use(&p.Items[0])",
        "g := func() { p.Name = \"x\" }\n g()",
        "if cond { p.Name = \"x\" }",
    ] {
        check(
            None,
            &[&format!(
                "func f(p T) string {{\n {write}\n return p.Name\n}}"
            )],
        );
    }
}

#[test]
fn a_keyed_literal_as_the_value_of_the_name_refuses() {
    check(
        None,
        &[
            "func f(s string) string { p := T{Name: s}; return p.Name }",
            "func f(s string) string { p := &T{Name: s}; return p.Name }",
            "func f(s string) string { p := (&T{Name: s}); return p.Name }",
            "func f(s string) string { var p = T{Name: s}; return p.Name }",
            "func f(s string) string { var p *T = &T{Name: s}; return p.Name }",
            "func f(s string) string { q, p := 1, T{Name: s}; use(q); return p.Name }",
            "func f(s string) string { p := map[string]string{\"k\": s}; return p.Name }",
            "func f(s string) string { for _, p := range map[int]T{1: {}} { return p.Name }; panic(s) }",
        ],
    );
}

#[test]
fn only_go_functions_and_the_whole_operand_answer() {
    let parsed =
        ParsedFile::parse("x.py", "def f(p):\n    return p.name\n", Language::Python).unwrap();
    let root = parsed.tree.root_node();
    assert_eq!(parsed.go_returned_field_base(root, (25, 31)), None);

    let source = format!("{HEADER}func f(p T) string {{ return p.Inner.Name }}\n");
    let parsed = ParsedFile::parse("p/x.go", &source, Language::Go).unwrap();
    let owner = parsed.all_functions().pop().unwrap();
    let at = source.find("return p").unwrap() + "return ".len();
    // A span that is no node, and an owner that is no function.
    assert_eq!(parsed.go_returned_field_base(owner, (at, at + 3)), None);
    assert_eq!(
        parsed.go_returned_field_base(parsed.tree.root_node(), (at, at + 12)),
        None
    );
}
