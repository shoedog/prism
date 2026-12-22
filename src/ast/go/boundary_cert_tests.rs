//! The boundary certificate (`boundary_cert`, issue #1088): which files are agreed, which
//! semicolons the scan finds, and the corpus gate's dump.

use super::boundary_cert::{go_boundary_scan, GoInsertion};
use super::qualifier_scope::{binding_at, GoBindingKind};
use crate::ast::ParsedFile;
use crate::languages::Language;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("app/x.go", source, Language::Go).unwrap()
}

const HEADER: &str = "package p\n\ntype T int\n\nfunc (T) Sizeof(int) any { return nil }\n\n";

/// (label, rest of the file after `HEADER`, agreed). Every source compiles with go 1.26.2
/// except the form-feed row, which Go rejects (illegal character) and Tree-sitter reads as
/// whitespace.
const ROWS: &[(&str, &str, bool)] = &[
    (
        "raw string spanning lines, a closing bracket before its newline",
        "var x = `a)\nb`\n",
        true,
    ),
    (
        "comment openers inside an interpreted string",
        "var x = \"a // b /* c\"\nvar y = 1\n",
        true,
    ),
    ("rune literal before a line comment", "var x = '/' // c\n", true),
    (
        "comment without a newline before the line's end",
        "var x = 1 /* c */\nvar y = 2\n",
        true,
    ),
    (
        "comment holding a newline after a complete statement",
        "func F() {\n\tx := 1 /* a\n\tb */\n\t_ = x\n}\n",
        true,
    ),
    (
        "every keyword and operator Go inserts after, at a line end",
        "func F() {\n\tx := 0\n\tx++\n\tx--\n\tfor {\n\t\tbreak\n\t}\n\tfor {\n\t\tif x > 0 {\n\t\t\tcontinue\n\t\t}\n\t\tbreak\n\t}\n\tswitch {\n\tcase true:\n\t\tfallthrough\n\tdefault:\n\t}\n\t_ = []int{1}[0]\n\treturn\n}\n",
        true,
    ),
    (
        "struct fields, interface elements and grouped specs",
        "type S struct {\n\ta int\n\t*T\n\tb string `t`\n}\n\ntype I interface {\n\tM()\n\t~int | ~string\n}\n\ntype (\n\tA = int\n\tB int\n)\n\nconst (\n\tc = iota\n\td\n)\n",
        true,
    ),
    (
        "no newline at the end of the file",
        "func F() {}",
        true,
    ),
    (
        "comment holding a newline after a field's function type",
        "type S struct {\n\ta func() /*\n\t*/ T\n}\n",
        false,
    ),
    (
        "comment holding a newline after an interface method",
        "type I interface {\n\tM() /*\n\t*/ T\n}\n",
        false,
    ),
    (
        "comment holding a newline after a call, before a parenthesized call",
        "func F() {\n\tx := T(0) /*\n\t*/ (func() {})()\n\t_ = x\n}\n",
        false,
    ),
    (
        "form feed after a statement",
        "var x = 1\x0c\nvar y = 2\n",
        false,
    ),
];

#[test]
fn which_files_are_boundary_agreed() {
    let mut failures = Vec::new();
    for (label, rest, agreed) in ROWS {
        let file = parse(&format!("{HEADER}{rest}"));
        assert!(
            !file.tree.root_node().has_error(),
            "{label}: Tree-sitter parse error"
        );
        if file.go_boundary_agreed() != *agreed {
            failures.push(format!("{label}: expected agreed = {agreed}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The semicolons Go inserts (go/scanner on the same source: after `p`, `int`, the method's
/// `}`, `int` of the field, the struct's `}` and `1`), each with its token.
#[test]
fn the_scan_finds_the_semicolons_go_inserts() {
    let source = format!("{HEADER}type S struct {{\n\ta int // c\n}}\n\nvar x = 1 /* c */\n");
    let file = parse(&source);
    let scan = go_boundary_scan(&file);
    let got: Vec<&str> = scan
        .insertions
        .iter()
        .map(|i| &source[i.start..i.end])
        .collect();
    assert_eq!(
        got,
        ["p", "int", "}", "int", "}", "1"],
        "{:?}",
        scan.insertions
    );
    assert!(scan.insertions.iter().all(|i| i.agreed));
    assert!(scan.anomaly.is_none());
}

/// A split inside a declaration that holds a parse error is read like any other, and the
/// error alone refuses the file: the clean declaration next to it answers nothing.
#[test]
fn a_split_inside_a_declaration_with_a_parse_error_refuses_the_file() {
    let source = format!(
        "{HEADER}func F(q T) {{ _ = q.Sizeof(0) }}\n\nfunc G() {{\n\tr := T(0) /*\n\t*/ (1)\n\t_ = r\n\tx := (1 +\n}}\n"
    );
    let file = parse(&source);
    let scan = go_boundary_scan(&file);
    let split = source.find("T(0) /*").unwrap() + 3;
    let at_split: Vec<&GoInsertion> = scan
        .insertions
        .iter()
        .filter(|i| i.end == split + 1)
        .collect();
    assert!(
        matches!(at_split.as_slice(), [i] if !i.agreed),
        "{at_split:?}"
    );
    assert!(file.tree.root_node().has_error());
    assert!(!file.go_boundary_agreed());
    let byte = source.find("_ = q.Sizeof").unwrap() + 4;
    assert!(matches!(
        binding_at(&file, "q", byte).kind,
        GoBindingKind::Unknown(_)
    ));
}

/// The dump of the corpus gate of PR #1094, which compares it with go/scanner and go/parser:
/// with `PRISM_GO_BOUNDARY_ROOT` and `PRISM_GO_BOUNDARY_OUT` set, one JSON line per `.go`
/// file under the root (`.git` and symbolic links skipped): the certificate's verdict, its
/// semicolons (start, end, agreed), the spans of the Tree-sitter nodes a reference compares with go/parser's, the
/// end of each list element Tree-sitter ends by a hidden terminator (two consecutive elements
/// of a `LISTS` node with no `;` between them: the `\n` terminator is a regex token, so no
/// leaf), and the top-level nodes with a parse error.
#[test]
#[ignore = "corpus gate dump; needs PRISM_GO_BOUNDARY_ROOT and PRISM_GO_BOUNDARY_OUT"]
fn go_boundary_gate_dump() {
    use std::io::Write;
    let root = std::path::PathBuf::from(std::env::var("PRISM_GO_BOUNDARY_ROOT").unwrap());
    let out = std::env::var("PRISM_GO_BOUNDARY_OUT").unwrap();
    let mut paths = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            let path = entry.path();
            if kind.is_dir() && entry.file_name() != ".git" {
                stack.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|e| e == "go") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let mut writer = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
    for path in paths {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(source) = std::fs::read_to_string(&path) else {
            let line = serde_json::json!({ "path": rel, "unreadable": true });
            writeln!(writer, "{line}").unwrap();
            continue;
        };
        let file = parse(&source);
        let scan = go_boundary_scan(&file);
        let tree_root = file.tree.root_node();
        let mut nodes = Vec::new();
        let mut terminators = Vec::new();
        dump_walk(&file, tree_root, &mut nodes, &mut terminators);
        let mut cursor = tree_root.walk();
        let error_tops: Vec<(usize, usize)> = tree_root
            .children(&mut cursor)
            .filter(|top| top.has_error())
            .map(|top| (top.start_byte(), top.end_byte()))
            .collect();
        let insertions: Vec<(usize, usize, bool)> = scan
            .insertions
            .iter()
            .map(|i| (i.start, i.end, i.agreed))
            .collect();
        let line = serde_json::json!({
            "path": rel,
            "agreed": file.go_boundary_agreed(),
            "ts_error": tree_root.has_error(),
            "anomaly": scan.anomaly,
            "insertions": insertions,
            "nodes": nodes,
            "terminators": terminators,
            "error_tops": error_tops,
        });
        writeln!(writer, "{line}").unwrap();
    }
}

/// Node kinds the gate's reference matches against go/parser's list elements.
const GATE_KINDS: &[&str] = &[
    "package_clause",
    "import_declaration",
    "function_declaration",
    "method_declaration",
    "var_declaration",
    "const_declaration",
    "type_declaration",
    "import_spec",
    "const_spec",
    "var_spec",
    "type_spec",
    "type_alias",
    "field_declaration",
    "method_elem",
    "type_elem",
    "expression_statement",
    "send_statement",
    "inc_statement",
    "dec_statement",
    "assignment_statement",
    "short_var_declaration",
    "return_statement",
    "go_statement",
    "defer_statement",
    "if_statement",
    "for_statement",
    "expression_switch_statement",
    "type_switch_statement",
    "select_statement",
    "labeled_statement",
    "fallthrough_statement",
    "break_statement",
    "continue_statement",
    "goto_statement",
    "block",
    "empty_statement",
];

/// The lists whose elements Tree-sitter separates with its terminator (`boundary_cert`).
const GATE_LISTS: &[&str] = &[
    "source_file",
    "statement_list",
    "import_spec_list",
    "const_declaration",
    "var_spec_list",
    "type_declaration",
    "field_declaration_list",
    "interface_type",
];

fn dump_walk(
    file: &ParsedFile,
    node: tree_sitter::Node<'_>,
    nodes: &mut Vec<(String, usize, usize)>,
    terminators: &mut Vec<(usize, String)>,
) {
    let kind = node.kind();
    if node.is_named() && GATE_KINDS.contains(&kind) {
        nodes.push((kind.to_string(), node.start_byte(), node.end_byte()));
    }
    let list = GATE_LISTS.contains(&kind);
    let mut previous: Option<tree_sitter::Node<'_>> = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if list && child.kind() == ";" {
            previous = None;
        } else if list && child.is_named() && child.kind() != "comment" {
            if let Some(element) = previous {
                let text = file.node_text(&element);
                let last = text.chars().last().map(String::from).unwrap_or_default();
                terminators.push((element.end_byte(), last));
            }
            previous = Some(child);
        }
        dump_walk(file, child, nodes, terminators);
    }
}

/// Clean sibling queried at its `q` parameter (the last `_ = q`).
fn sibling_answer(source: &str) -> (bool, bool, GoBindingKind) {
    let file = parse(source);
    let at = source.rfind("_ = q").unwrap() + 4;
    (
        file.tree.root_node().has_error(),
        file.go_boundary_agreed(),
        binding_at(&file, "q", at).kind,
    )
}

/// Error recovery inside one top-level declaration can read through a separator Go inserts,
/// so a file whose tree holds any error is not agreed and answers nothing, the clean
/// declarations next to the damaged one included. Every source compiles with go 1.26.2
/// (the `if`, `for` and `switch` headers take the semicolon Go inserts after `1`; the `var`
/// group ends a spec at the comment holding a newline).
#[test]
fn a_parse_error_anywhere_refuses_the_whole_file() {
    let rows: &[(&str, &str)] = &[
        (
            "if header",
            "func F() {\n\tif q := 1\n\t(q > 0) {}\n}\n",
        ),
        (
            "for header",
            "func F() {\n\tfor q := 1\n\t(q > 0); {\n\t}\n}\n",
        ),
        (
            "expression switch header",
            "func F() {\n\tswitch q := 1\n\t(q) {\n\t}\n}\n",
        ),
        (
            "compact var group beside an if header",
            "func F() {\n\tvar (x = 1; b func() /*\n\t*/ q = T(0))\n\t_, _, _ = x, b, q\n\tif y := 1\n\t(y > 0) {}\n}\n",
        ),
    ];
    let mut failures = Vec::new();
    for (label, decl) in rows {
        let source = format!("{HEADER}{decl}\nfunc Check(q int) {{ _ = q }}\n");
        let (error, agreed, kind) = sibling_answer(&source);
        if !error || agreed || !matches!(kind, GoBindingKind::Unknown(_)) {
            failures.push(format!(
                "{label}: error {error}, agreed {agreed}, sibling answer {kind:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The verdict is computed once per `ParsedFile`; a fresh one recomputes.
#[test]
fn a_fresh_parsed_file_recomputes_the_verdict() {
    let clean = format!("{HEADER}var x = 1\n");
    let form_feed = format!("{HEADER}var x = 1\x0c\nvar y = 2\n");
    assert!(parse(&clean).go_boundary_agreed());
    assert!(!parse(&form_feed).go_boundary_agreed());
    let first = parse(&clean);
    assert!(first.go_boundary_agreed());
    assert!(first.go_boundary_agreed());
}
