//! Rule A and the definition kinds of rule B of #1259, on source text.

use super::{GoDefinition, MAX_OWNER_IDENTIFIERS};
use crate::ast::ParsedFile;
use crate::languages::Language;

/// A file whose path starts so is parsed as before #1259: no formal is projected. Tests compare
/// the graph of one source under both paths.
pub(crate) const BASE_GRAPH: &str = "__base_graph__/";

fn parse(path: &str, source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, Language::Go).unwrap()
}

/// `<path>@<line>` for every projected read of the parameter `p` of the first function.
fn reads(function: &str) -> Option<Vec<String>> {
    let source = format!("package m\n\n{function}\n");
    let parsed = parse("m.go", &source);
    let owner = parsed.all_functions()[0];
    let reads = parsed.go_field_only_named(owner, "p")?;
    Some(
        reads
            .iter()
            .flat_map(|(path, lines)| {
                lines
                    .keys()
                    .map(move |line| format!("{}.{}@{line}", path.base, path.fields.join(".")))
            })
            .collect(),
    )
}

#[track_caller]
fn projects(function: &str, want: &[&str]) {
    let want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
    assert_eq!(reads(function), Some(want), "{function}");
}

#[track_caller]
fn refuses(function: &str) {
    assert_eq!(reads(function), None, "{function}");
}

#[test]
fn field_reads_are_projected() {
    projects("func f(p T) {\n\tsink(p.Name)\n}", &["p.Name@4"]);
    projects("func f(p T) { sink(p.Name) }", &["p.Name@3"]);
    projects("func f(a, p T) {\n\tsink(p.In.Name)\n}", &["p.In.Name@4"]);
    projects("func (s S) f(p T) {\n\tsink(p.Name)\n}", &["p.Name@4"]);
    projects(
        "func f(p T) {\n\tif p.Ok {\n\t}\n\tfor range p.Items {\n\t}\n\tg := func() { sink(p.Name) }\n\t_ = p.Err.(E)\n}",
        &["p.Err@9", "p.Items@6", "p.Name@8", "p.Ok@4"],
    );
    // Beside a method call, a called field and an indexed field on lines of their own.
    projects(
        "func f(p T) {\n\tp.M()\n\tp.Fn(1)\n\t_ = p.Items[0]\n\tsink(p.Name)\n}",
        &["p.Name@7"],
    );
    // A call of the value a field holds reads the field.
    projects("func f(p T) {\n\tp.Fn.(func())()\n}", &["p.Fn@4"]);
}

#[test]
fn a_read_an_ordinary_parameter_would_not_have_is_not_projected() {
    for body in [
        "p.M()",
        "p.In.M()",
        "(p.Fn)()",
        "((p.Fn))()",
        "go p.M()",
        "_ = p.Items[0]",
        "_ = p.Items[1:]",
        "_ = m[p.Key]",
        "_ = xs[f(p.Key)]",
        "_ = f(p.Name)[0]",
        "_ = p.\n\t\tName",
        // Not the first occurrence on its line.
        "p.M(); sink(p.Name)",
        "sink(p.Items[0], p.Name)",
        "sink(func() { p.M() }, p.Name)",
    ] {
        refuses(&format!("func f(p T) {{\n\t{body}\n}}"));
    }
    projects(
        "func f(p T) {\n\tuse(p.Marker); sink(p.Name)\n}",
        &["p.Marker@4"],
    );
}

#[test]
fn an_occurrence_that_is_no_base_of_a_selector_refuses() {
    for body in [
        "use(p)",
        "db.Where(p).First()",
        "_ = (*p).Name",
        "_ = (p).Name",
        "_ = p[0]",
        "_ = *p",
        "m := map[T]string{p: \"x\"}",
        "_ = S{p: 1}",
        "q := p",
    ] {
        refuses(&format!("func f(p T) {{\n\t{body}\n\tsink(p.Name)\n}}"));
    }
    // Another name, and a field of that name, are no occurrence.
    projects("func f(p T) {\n\tsink(q.p, p.p)\n}", &["p.p@4"]);
}

#[test]
fn a_write_an_address_or_a_second_declaration_refuses() {
    for body in [
        "p.Name = v",
        "p.Other = v",
        "p.Age++",
        "p.Age--",
        "p.Age += 1",
        "p.Items[0] = v",
        "for p.Name = range xs {\n\t}",
        "for _, p.Name = range xs {\n\t}",
        "p.Name = <-ch",
        "select {\n\tcase p.Name = <-ch:\n\t}",
        "use(&p.Name)",
        "use(&p.In.Name)",
        "g := func() { p.Name = v }",
        "{\n\t\tp := other()\n\t\t_ = p.Name\n\t}",
        "g := func(p T) { sink(p.Name) }",
        "g := func() (p T) { return }",
        "type p int",
        "const p = 1",
        "switch p := x.(type) {\n\t}",
        "for p := range xs {\n\t\tsink(p.Name)\n\t}",
    ] {
        refuses(&format!("func f(p T) {{\n\t{body}\n\tsink(p.Name)\n}}"));
    }
}

#[test]
fn only_a_named_parameter_of_a_clean_function_or_method() {
    refuses("func f(p ...T) {\n\tsink(p.Name)\n}");
    refuses("func (p T) f() {\n\tsink(p.Name)\n}");
    refuses("func f() (p T) {\n\tsink(p.Name)\n\treturn\n}");
    refuses("func f(q T) {\n\tsink(p.Name)\n}");
    refuses("func f(p T) {\n\tsink(p.Name)\n\t:= \n}");
    refuses("func f(p T)");
    refuses("func f(p T) {\n}");

    // The blank name, a function literal, and another language.
    let parsed = parse("m.go", "package m\n\nfunc f(_ T) {\n\tsink(_.Name)\n}\n");
    assert!(parsed
        .go_field_only_named(parsed.all_functions()[0], "_")
        .is_none());
    let source = "package m\n\nvar f = func(p T) { sink(p.Name) }\n";
    let parsed = parse("m.go", source);
    let at = source.find("func(p").unwrap();
    let literal = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(at, at + 4)
        .and_then(|keyword| keyword.parent())
        .unwrap();
    assert_eq!(literal.kind(), "func_literal");
    assert!(parsed.go_field_only_named(literal, "p").is_none());
    let parsed =
        ParsedFile::parse("m.py", "def f(p):\n    sink(p.name)\n", Language::Python).unwrap();
    assert!(parsed
        .go_field_only_named(parsed.all_functions()[0], "p")
        .is_none());
    assert!(!parsed.go_field_only_at(6..7));
}

/// A function with exactly `count` identifiers: the name, the parameter, its type, `sink`, the
/// read and then one `_` for each identifier that is left.
fn with_identifiers(count: usize) -> String {
    let extra = count - 5;
    format!(
        "func f(p int) {{\n\tsink(p.Name)\n{}}}",
        "\t_ = 1\n".repeat(extra)
    )
}

#[test]
fn an_owner_over_the_identifier_limit_is_refused() {
    // `int` is a type identifier, so the five above are four.
    let source = with_identifiers(MAX_OWNER_IDENTIFIERS + 1);
    projects(&source, &["p.Name@4"]);
    let source = with_identifiers(MAX_OWNER_IDENTIFIERS + 2);
    refuses(&source);
}

#[test]
fn the_formal_is_found_at_its_identifier_only() {
    let source = "package m\n\nfunc f(p T) {\n\tsink(p.Name)\n}\n";
    let parsed = parse("m.go", source);
    let formal = source.find("p T").unwrap();
    let read = source.find("p.Name").unwrap();
    assert!(parsed.go_field_only_at(formal..formal + 1));
    assert!(!parsed.go_field_only_at(read..read + 1));
    assert!(!parsed.go_field_only_at(formal..formal + 3));
    assert!(!parsed.go_field_only_at(0..1));

    let base = parse(&format!("{BASE_GRAPH}m.go"), source);
    assert!(!base.go_field_only_at(formal..formal + 1));
}

/// The kind of the definition of `d` that the text `at` starts with.
fn definition(body: &str, at: &str) -> String {
    let source = format!("package m\n\nfunc f(z T) (r T) {{\n\t{body}\n}}\n");
    let parsed = parse("m.go", &source);
    let start = source.find(at).unwrap();
    let text = |node: tree_sitter::Node<'_>| parsed.node_text(&node).to_string();
    match parsed.go_whole_definition(start..start + 1) {
        GoDefinition::Parameter => "parameter".into(),
        GoDefinition::Empty => "empty".into(),
        GoDefinition::Computed(node) => format!("computed {}", text(node)),
        GoDefinition::Copy(node) => format!("copy {}", text(node)),
        GoDefinition::Refused => "refused".into(),
    }
}

#[test]
fn each_definition_has_its_kind() {
    for (body, want) in [
        ("d := g(z)", "computed g(z)"),
        ("var d = g(z)", "computed g(z)"),
        ("d = g(z)", "computed g(z)"),
        ("d, err := g(z)", "computed g(z)"),
        ("d := z.F", "computed z.F"),
        ("d := z[0]", "computed z[0]"),
        ("d, ok := z[0]", "computed z[0]"),
        ("d := z.(T)", "computed z.(T)"),
        ("d := <-z", "computed <-z"),
        ("d, ok := <-z", "computed <-z"),
        ("for _, d := range z {\n\t}", "computed z"),
        ("for d = range z {\n\t}", "computed z"),
        ("select {\n\tcase d := <-z:\n\t}", "computed <-z"),
        ("select {\n\tcase d = <-z:\n\t}", "computed <-z"),
        ("switch d := z.(type) {\n\t}", "computed z"),
        ("d := z", "copy z"),
        ("d := (z)", "copy z"),
        ("var d T = z", "copy z"),
        ("d, e := z, y", "copy z"),
        ("var d T", "empty"),
        ("var d, e T", "empty"),
        ("d := &T{}", "empty"),
        ("d := T{}", "empty"),
        ("d := T{ /* none */ }", "empty"),
        ("d := &(T{})", "empty"),
        ("d := new(T)", "empty"),
        ("d := make(T, 0)", "empty"),
        ("d := nil", "empty"),
        ("d := T{Name: z}", "refused"),
        ("d := []T{z}", "refused"),
        ("d := &T{Name: z}", "refused"),
        ("d := &z", "refused"),
        ("d := *z", "refused"),
        ("d := z[1:]", "refused"),
        ("d := \"a\"", "refused"),
        ("d := z + y", "refused"),
        ("d := func() {}", "refused"),
        ("d += z", "refused"),
        ("d++", "refused"),
        ("d, e := z", "refused"),
        ("const d = 1", "refused"),
    ] {
        assert_eq!(definition(body, "d"), want, "{body}");
    }
    // A parameter and a named result.
    assert_eq!(definition("", "z T"), "parameter");
    assert_eq!(definition("g := func(d T) {}", "d T"), "parameter");
    assert_eq!(definition("g := func(d ...T) {}", "d ."), "parameter");
    assert_eq!(definition("", "r T"), "empty");
    // The name on the right-hand side defines nothing.
    assert_eq!(definition("x := d", "d"), "refused");
    // No identifier at the span.
    assert_eq!(definition("var x T", " x"), "refused");
}

#[test]
fn the_names_a_value_reads_leave_function_literals_out() {
    let source = "package m\n\nfunc f() {\n\td := g(a.b.c, func() { use(h) },\n\t\te)\n}\n";
    let parsed = parse("m.go", source);
    let start = source.find('d').unwrap();
    let GoDefinition::Computed(value) = parsed.go_whole_definition(start..start + 1) else {
        panic!("a call result");
    };
    let mut names: Vec<String> = parsed
        .go_names_read(value)
        .iter()
        .map(|(path, line)| format!("{}{:?}@{line}", path.base, path.fields))
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["a[\"b\", \"c\"]@4", "a[\"b\"]@4", "a[]@4", "e[]@5", "g[]@4"]
    );
}
