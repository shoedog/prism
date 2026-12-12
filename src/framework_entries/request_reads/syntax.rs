//! Python `ast` views of tree-sitter-python nodes, as the census reads them: identifiers are
//! NFKC-normalized (Python's tokenizer normalizes them), parentheses are transparent (`ast` has no
//! parenthesized node) and comments and line continuations are not children.
use crate::ast::ParsedFile;
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

pub(super) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !matches!(child.kind(), "comment" | "line_continuation"))
        .collect()
}

pub(super) fn field<'tree>(node: Node<'tree>, name: &str) -> Option<Node<'tree>> {
    node.child_by_field_name(name)
}

/// An identifier as Python spells it after NFKC normalization.
pub(super) fn identifier(file: &ParsedFile, node: Node<'_>) -> String {
    let text = file.node_text(&node);
    if text.is_ascii() {
        text.to_owned()
    } else {
        text.nfkc().collect()
    }
}

/// `(x)` is `x` in `ast`; a one-element `(x)` target pattern without a comma is too.
pub(super) fn ungroup(mut node: Node<'_>) -> Node<'_> {
    loop {
        let grouping = match node.kind() {
            "parenthesized_expression" => true,
            "tuple_pattern" => !has_token(node, ","),
            _ => false,
        };
        match children(node).as_slice() {
            [only] if grouping => node = *only,
            _ => return node,
        }
    }
}

fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|child| !child.is_named() && child.kind() == token);
    found
}

/// The script's `dotted(node)[0]`: a Name or an Attribute chain rooted at a Name.
pub(super) fn dotted(file: &ParsedFile, node: Node<'_>) -> Option<String> {
    let mut parts = Vec::new();
    let mut node = ungroup(node);
    while node.kind() == "attribute" {
        parts.push(identifier(file, field(node, "attribute")?));
        node = ungroup(field(node, "object")?);
    }
    if node.kind() != "identifier" {
        return None;
    }
    parts.push(identifier(file, node));
    parts.reverse();
    Some(parts.join("."))
}

/// The script's `_bind_names`: Name, Tuple/List elements and Starred values, nothing else.
pub(super) fn bind_names(file: &ParsedFile, node: Node<'_>, out: &mut Vec<String>) {
    match node.kind() {
        "identifier" => out.push(identifier(file, node)),
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "expression_list"
        | "tuple"
        | "list"
        | "parenthesized_expression"
        | "list_splat_pattern"
        | "list_splat" => {
            for child in children(node) {
                bind_names(file, child, out);
            }
        }
        _ => {}
    }
}

/// The target of `with value as target`, the alias of `except E as name`.
pub(super) fn as_target(node: Node<'_>) -> Option<Node<'_>> {
    let pattern = ungroup(node);
    if pattern.kind() != "as_pattern" {
        return None;
    }
    let target = field(pattern, "alias")?;
    children(target).first().copied()
}

/// Whether an `attribute`/`subscript` node is an assignment, loop, `with` or `del` target
/// (`ast` context Store or Del).
pub(super) fn is_store(node: Node<'_>) -> bool {
    let mut child = node;
    while let Some(parent) = child.parent() {
        match parent.kind() {
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "expression_list"
            | "tuple"
            | "list"
            | "list_splat"
            | "parenthesized_expression" => {
                child = parent;
            }
            "as_pattern_target" | "delete_statement" => return true,
            "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => {
                return field(parent, "left").is_some_and(|left| left.id() == child.id());
            }
            _ => return false,
        }
    }
    // Unreachable: every attribute and subscript has a `module` ancestor, which returns above.
    false
}

/// The value of a `str` constant (`ast.Constant` whose value is a `str`).
pub(super) enum StrConstant {
    Value(String),
    /// A str constant whose value this reader does not decode (escape sequences).
    Unproven,
    NotStr,
}

pub(super) fn str_constant(file: &ParsedFile, node: Node<'_>) -> StrConstant {
    let node = ungroup(node);
    let parts = match node.kind() {
        "string" => vec![node],
        "concatenated_string" => children(node),
        _ => return StrConstant::NotStr,
    };
    let mut value = String::new();
    let mut proven = true;
    for part in parts {
        let Some((raw, body)) = str_body(file, part) else {
            return StrConstant::NotStr;
        };
        proven &= raw || !body.contains('\\');
        value.push_str(&body.replace("\r\n", "\n").replace('\r', "\n"));
    }
    if proven {
        StrConstant::Value(value)
    } else {
        StrConstant::Unproven
    }
}

/// `(raw, body)` of one `str` literal: not bytes, not an f-string (an f-string is no constant
/// even without a replacement field), and a quoted body the grammar guarantees.
fn str_body<'a>(file: &'a ParsedFile, part: Node<'_>) -> Option<(bool, &'a str)> {
    let text = file.node_text(&part);
    let quote = text.find(['\'', '"']).filter(|_| part.kind() == "string")?;
    let prefix = text[..quote].to_ascii_lowercase();
    if prefix.contains(['b', 'f', 't']) {
        return None;
    }
    let rest = &text[quote..];
    let triple = rest.starts_with("'''") || rest.starts_with("\"\"\"");
    let delimiter = &rest[..if triple { 3 } else { 1 }];
    let body = rest.strip_prefix(delimiter)?.strip_suffix(delimiter)?;
    Some((prefix.contains('r'), body))
}

/// The name of `except E as name` / `except* E as name`.
pub(super) fn except_alias(handler: Node<'_>) -> Option<Node<'_>> {
    let value = match handler.kind() {
        "except_clause" => field(handler, "value"),
        _ => children(handler).first().copied(),
    };
    value.and_then(as_target)
}

/// Forms tree-sitter-python accepts without an ERROR node that Python 3.13's parser rejects (the
/// script's `SyntaxError`), as observed on the oracle corpus: an unparenthesized `except A, B:`
/// (Python 2's `except E, e`, PEP 758 in 3.14), a block without a statement, and a statement
/// that starts a line at another indentation than its block's (`unexpected indent`); and an
/// `except E as a.b:` target that is not a name.
pub(super) fn python_rejects(file: &ParsedFile, root: Node<'_>) -> bool {
    let mut rejected = false;
    preorder(root, |node| {
        if !rejected {
            rejected = match node.kind() {
                "except_clause" | "except_group_clause" => {
                    has_token(node, ",")
                        || except_alias(node).is_some_and(|alias| alias.kind() != "identifier")
                }
                "block" => children(node).is_empty() || misindented(file, node, None),
                "module" => misindented(file, node, Some(0)),
                _ => false,
            };
        }
        !rejected
    });
    rejected
}

/// A pre-order walk without recursion (deep expression trees); `visit` says whether to enter
/// the node's children.
pub(super) fn preorder<'tree>(root: Node<'tree>, mut visit: impl FnMut(Node<'tree>) -> bool) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if visit(node) {
            stack.extend(children(node).into_iter().rev());
        }
    }
}

fn misindented(file: &ParsedFile, block: Node<'_>, expected: Option<usize>) -> bool {
    let source = file.source.as_bytes();
    let mut indent = expected;
    for statement in children(block) {
        let start = statement.start_byte();
        let line_start = source[..start]
            .iter()
            .rposition(|&b| b == b'\n' || b == b'\r')
            .map_or(0, |i| i + 1);
        let prefix = &source[line_start..start];
        let prefix = match line_start {
            0 => prefix.strip_prefix("\u{feff}".as_bytes()).unwrap_or(prefix),
            _ => prefix,
        };
        if !prefix.iter().all(|b| matches!(b, b' ' | b'\t' | b'\x0c')) {
            continue;
        }
        match indent {
            Some(column) if column != prefix.len() => return true,
            _ => indent = Some(prefix.len()),
        }
    }
    false
}
