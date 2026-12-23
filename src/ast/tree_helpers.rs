//! Generic tree-sitter helpers shared by core analyses and the algorithms.
//!
//! Moved verbatim out of `algorithms/taint.rs` (#702) so core modules do not
//! import the review layer.

use super::ParsedFile;
use crate::languages::Language;
use tree_sitter::{Node, TreeCursor};

/// `pub` since #734 PR 1a (was `pub(crate)`, P9): used by `framework_entries` and by
/// prism-review's taint (`algorithms/taint/`) for the same parenthesized-expression
/// unwrapping.
pub fn unwrap_parenthesized(mut node: Node<'_>) -> Node<'_> {
    loop {
        if node.kind() != "parenthesized_expression" {
            return node;
        }
        node = match node.named_child(0) {
            Some(child) => child,
            None => return node,
        };
    }
}

fn call_arguments<'a>(call: &Node<'a>) -> Option<Node<'a>> {
    call.child_by_field_name("arguments").or_else(|| {
        let mut cursor = call.walk();
        let found = call
            .named_children(&mut cursor)
            .find(|child| child.kind() == "arguments");
        found
    })
}

/// The named child at `arg_idx` of the argument list. A comment counts as one (the sink checks'
/// reading, pinned by `s1-js-long-continuation`); see [`call_value_arg_node`].
pub fn call_arg_node<'a>(call: &Node<'a>, arg_idx: usize) -> Option<Node<'a>> {
    let arguments = call_arguments(call)?;
    let mut cursor = arguments.walk();
    let arg = arguments.named_children(&mut cursor).nth(arg_idx);
    arg
}

/// The argument at `arg_idx`; a comment is none. The sanitizer and guard checks read this.
pub fn call_value_arg_node<'a>(call: &Node<'a>, arg_idx: usize) -> Option<Node<'a>> {
    let arguments = call_arguments(call)?;
    let mut cursor = arguments.walk();
    let mut values = arguments
        .named_children(&mut cursor)
        .filter(|arg| !arg.is_extra());
    values.nth(arg_idx)
}

/// Compute the textual call path for a call expression. For `r.URL.Query()`,
/// returns `Some("r.URL.Query")`; for Python `request.args.get()`, returns
/// `Some("request.args.get")`.
pub fn call_path_text(parsed: &ParsedFile, call_node: &Node<'_>) -> Option<String> {
    let func = parsed.call_function_node(call_node)?;
    Some(parsed.node_text(&func).to_string())
}

pub fn call_path_matches(parsed: &ParsedFile, actual: &str, expected: &str) -> bool {
    actual == expected
        || (parsed.language == Language::Python
            && !expected.contains('.')
            && actual
                .rsplit('.')
                .next()
                .is_some_and(|tail| tail == expected))
        || (is_js_ts_language(parsed.language)
            && !expected.contains('.')
            && actual
                .rsplit('.')
                .next()
                .is_some_and(|tail| tail == expected))
}

pub fn is_js_ts_language(language: Language) -> bool {
    matches!(
        language,
        Language::JavaScript | Language::TypeScript | Language::Tsx
    )
}

/// Walk `root` collecting every call node for the file's language.
pub fn collect_calls<'a>(parsed: &ParsedFile, node: Node<'a>, out: &mut Vec<Node<'a>>) {
    if parsed.language.is_call_node(node.kind()) {
        out.push(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_calls(parsed, child, out);
    }
}

/// The calls [`collect_calls`] finds in the whole file whose rows include `line`, in its order.
/// A node's rows include those of its children, so nothing below a node off the line is visited.
pub fn collect_calls_on_line<'a>(parsed: &'a ParsedFile, line: usize, out: &mut Vec<Node<'a>>) {
    fn walk<'a>(
        parsed: &ParsedFile,
        cursor: &mut TreeCursor<'a>,
        row: usize,
        out: &mut Vec<Node<'a>>,
    ) {
        let node = cursor.node();
        if row < node.start_position().row || row > node.end_position().row {
            return;
        }
        if parsed.language.is_call_node(node.kind()) {
            out.push(node);
        }
        if cursor.goto_first_child() {
            loop {
                walk(parsed, cursor, row, out);
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
            cursor.goto_parent();
        }
    }
    walk(parsed, &mut parsed.tree.walk(), line.saturating_sub(1), out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_on_a_line_are_the_file_calls_that_span_it() {
        for (path, language, source) in [
            ("a.py", Language::Python, "@d(\n    e(1),\n)\ndef f(a):\n    return g(\n        h(a), i(\n            a,\n        ))\n\n\nj(); k(l())\n"),
            ("a.tsx", Language::Tsx, "const f = (a) => (\n  <B c={d(a)}>\n    {e(\n      a)}\n  </B>\n);\ng(() => { h();\n  i(); }, j());\n"),
            ("a.go", Language::Go, "package a\n\nfunc f() {\n\tg(func() {\n\t\th().\n\t\t\ti()\n\t}, j())\n}\n"),
        ] {
            let parsed = ParsedFile::parse(path, source, language).unwrap();
            let mut all = Vec::new();
            collect_calls(&parsed, parsed.tree.root_node(), &mut all);
            assert!(all.len() > 3, "{path}");
            for line in 1..=source.lines().count() + 1 {
                let mut got = Vec::new();
                collect_calls_on_line(&parsed, line, &mut got);
                let on_line = |c: &&Node<'_>| {
                    (c.start_position().row + 1..=c.end_position().row + 1).contains(&line)
                };
                let want: Vec<_> = all.iter().filter(on_line).copied().collect();
                assert_eq!(got, want, "{path}:{line}");
            }
        }
    }
}
