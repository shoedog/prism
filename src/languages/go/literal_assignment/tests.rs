use super::*;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::path::Path;

fn enclosing_literal(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        if parent.kind() == "func_literal" {
            return true;
        }
        node = parent;
    }
    false
}

fn with_parentheses(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        node = parent;
    }
    node
}

// The pre-index target lookup, with the assignment syntax decoder shared.
fn target(node: Node<'_>) -> Option<(usize, Option<Range<usize>>)> {
    let written = with_parentheses(node);
    let parent = written.parent()?;
    let statement = if parent.kind() == "expression_list" {
        parent.parent()?
    } else {
        parent
    };
    let assignment = Assignment::from_node(statement)?;
    if !enclosing_literal(statement) {
        return None;
    }
    let slot = assignment.targets.iter().position(|n| *n == written)?;
    Some((
        statement.end_byte(),
        assignment.value_for_slot(slot).map(|n| n.byte_range()),
    ))
}

fn indexed_receiver(node: Node<'_>) -> bool {
    let operand = with_parentheses(node);
    operand.parent().is_some_and(|selector| {
        selector.kind() == "selector_expression"
            && selector.child_by_field_name("operand") == Some(operand)
            && target(selector).is_some()
    })
}

fn compare_spans(parsed: &ParsedFile, ranges: impl IntoIterator<Item = Range<usize>>) {
    let root = parsed.tree.root_node();
    let index = parsed.go_literal_assignments();
    for range in ranges {
        let found = root
            .descendant_for_byte_range(range.start, range.end)
            .unwrap();
        assert_eq!(
            index.contains(range.start, range.end),
            enclosing_literal(found),
            "{}: enclosing literal at {range:?}",
            parsed.path,
        );
        let expected = (found.byte_range() == range)
            .then(|| target(found))
            .flatten();
        let write = index.write_at(root, range.start, range.end);
        assert_eq!(
            write.map(|w| (w.statement_end, w.rhs.clone())),
            expected,
            "{}: write at {range:?}",
            parsed.path,
        );
    }
}

fn compare(path: &str, source: &str) -> ParsedFile {
    let parsed = ParsedFile::parse(path, source, Language::Go).unwrap();
    let mut nodes = vec![parsed.tree.root_node()];
    while let Some(node) = nodes.pop() {
        assert_eq!(
            parsed.go_literal_assignments().is_target(node),
            target(node).is_some(),
            "{path}: write target {node:?}",
        );
        if node.kind() == "index_expression" {
            assert_eq!(
                parsed.go_literal_assignments().is_indexed_receiver(node),
                indexed_receiver(node),
                "{path}: indexed receiver {node:?}",
            );
        }
        if node.start_byte() < node.end_byte() {
            compare_spans(&parsed, [node.byte_range()]);
        }
        nodes.extend(node.children(&mut node.walk()));
    }
    parsed
}

fn compare_fixtures(dir: &Path) -> usize {
    let mut files = 0;
    for entry in dir.read_dir().unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            files += compare_fixtures(&entry.path());
        } else if entry.file_type().unwrap().is_file()
            && entry.path().extension().is_some_and(|ext| ext == "go")
        {
            let source = std::fs::read_to_string(entry.path()).unwrap();
            compare(entry.path().to_str().unwrap(), &source);
            files += 1;
        }
    }
    files
}

#[test]
fn cursor_index_agrees_with_parent_walk_on_go_fixtures() {
    let files = compare_fixtures(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"));
    assert!(files > 0);
    println!("compared {files} Go fixture files");
}

#[test]
fn nested_parenthesized_targets_and_literal_boundaries() {
    let source = "package p
func f(x []T, i int, v int) {
    x[i].y = v
    func() {
        ((x[i]).y) = v
        x[i].y += v
        var a, b = 0, v
        a, b = v
        a, b = 0, 1, v
        var c int
        func() { (x[i].y) = c }()
        x[i].y = a + b
    }()
    x[i].y = v
}
";
    let parsed = compare("boundaries.go", source);
    assert!(!parsed.tree.root_node().has_error());
    // Exercise spans crossing child and literal boundaries as well as spans
    // contained by an individual child with no exact AST node at those bytes.
    let start = source.find("func()").unwrap();
    let end = source.rfind("x[i].y = v").unwrap();
    compare_spans(
        &parsed,
        (start..end).flat_map(|a| (a + 1..=end).map(move |b| a..b)),
    );
}

#[test]
fn recovered_assignment_keeps_the_same_target_decision() {
    let parsed = compare(
        "recovery.go",
        "package p\nfunc f() { func() { x = +; x = 2 }() }",
    );
    assert!(parsed.tree.root_node().has_error());
}

#[test]
fn assignment_call_slots_refuse_mismatched_arity_and_unrecorded_destinations() {
    for (statement, expected) in [
        ("a, b = id(x), id(y)", Some("a")),
        ("a = id(x), id(y)", None),
        ("a = id(x)", Some("a")),
        ("1 = id(x)", None),
    ] {
        let source = format!("package p\nfunc f() {{ func() {{ {statement} }}() }}");
        let parsed = ParsedFile::parse("slots.go", &source, Language::Go).unwrap();
        assert!(!parsed.tree.root_node().has_error(), "{statement}");
        let call = source.find("id(x)").unwrap();
        let actual = parsed
            .assignment_for_exact_call(call, call + "id(x)".len())
            .map(|assignment| {
                assignment
                    .lvalues
                    .into_iter()
                    .map(|lhs| lhs.path.base)
                    .collect::<Vec<_>>()
            });
        assert_eq!(
            actual,
            expected.map(|name| vec![name.to_owned()]),
            "{statement}"
        );
    }
}
