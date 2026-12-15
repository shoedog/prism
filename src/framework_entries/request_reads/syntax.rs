//! Python `ast` views of tree-sitter-python nodes, as the census reads them: identifiers are
//! NFKC-normalized (Python's tokenizer normalizes them), parentheses are transparent (`ast` has no
//! parenthesized node) and comments and line continuations are not children.
//!
//! Input contract: a census exists for sources tree-sitter-python accepts. The list of forms
//! Python 3.13 rejects that the census refuses anyway (`rejects.rs`) is closed and not complete.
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

pub(super) fn has_token(node: Node<'_>, token: &str) -> bool {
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
    /// A str constant whose value this reader does not decode (`\N{name}`, an escape that names
    /// no Unicode scalar value).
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
        let body = body.replace("\r\n", "\n").replace('\r', "\n");
        if raw {
            value.push_str(&body);
        } else if let Some(decoded) = unescape(&body) {
            value.push_str(&decoded);
        } else {
            proven = false;
        }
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

/// Python's escape sequences in a non-raw `str` literal body. `None` for `\N{name}` (no name
/// database here) and for an escape that names no Unicode scalar value (a lone surrogate).
pub(super) fn unescape(body: &str) -> Option<String> {
    let mut chars = body.chars().peekable();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        // A body never ends in a lone backslash (it would escape the quote).
        let escaped = chars.next().unwrap_or('\\');
        let simple = match escaped {
            '\n' => Some(None),
            '\\' | '\'' | '"' => Some(Some(escaped)),
            'a' => Some(Some('\x07')),
            'b' => Some(Some('\x08')),
            'f' => Some(Some('\x0c')),
            'n' => Some(Some('\n')),
            'r' => Some(Some('\r')),
            't' => Some(Some('\t')),
            'v' => Some(Some('\x0b')),
            _ => None,
        };
        if let Some(simple) = simple {
            out.extend(simple);
            continue;
        }
        let code = match escaped {
            'x' | 'u' | 'U' => {
                let length = match escaped {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let digits: String = chars.by_ref().take(length).collect();
                u32::from_str_radix(&digits, 16)
                    .ok()
                    .filter(|_| digits.len() == length)?
            }
            '0'..='7' => {
                let mut digits = escaped.to_string();
                while digits.len() < 3 && chars.peek().is_some_and(|c| matches!(c, '0'..='7')) {
                    digits.extend(chars.next());
                }
                u32::from_str_radix(&digits, 8).ok()?
            }
            'N' => return None,
            // An unknown escape keeps its backslash.
            other => {
                out.push('\\');
                out.push(other);
                continue;
            }
        };
        out.push(char::from_u32(code)?);
    }
    Some(out)
}

/// The name of `except E as name` / `except* E as name`.
pub(super) fn except_alias(handler: Node<'_>) -> Option<Node<'_>> {
    let value = match handler.kind() {
        "except_clause" => field(handler, "value"),
        _ => children(handler).first().copied(),
    };
    value.and_then(as_target)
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
