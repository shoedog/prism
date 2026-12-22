//! A1 (#1089) write inventory, source 2: the write targets spelled inside the function literals of a
//! Go owner, read from syntax by one total function.
//!
//! The reading never takes a child by position: only by field name, or as the first named child
//! that is not an extra (a `comment` can be any child, as in `(/* c */ x)++`). It answers for every
//! node kind: a shape it does not classify falls back to a write that is not plain of every
//! identifier inside the target.
use crate::access_path::{AccessPath, ARRAY_FIELD, DEFAULT_K_LIMIT};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// One written path of a target expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) path: AccessPath,
    /// Byte of the identifier that spells the path's root.
    pub(super) root_byte: usize,
    /// The target is the bare identifier itself.
    pub(super) plain: bool,
    /// Read by the fallback (the target's shape is not classified).
    pub(super) fallback: bool,
}

/// A reassigning write target found inside a literal: its expression node.
pub(super) fn reassigning_targets<'t>(literal: Node<'t>, out: &mut Vec<Node<'t>>) {
    let mut stack = vec![literal];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "assignment_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    push_list(left, out);
                }
            }
            "inc_statement" | "dec_statement" => {
                if let Some(operand) = first_named(node) {
                    out.push(operand);
                }
            }
            // `=` range and receive targets reassign; `:=` ones introduce a variable of the
            // literal (Go block scoping), as do `:=`, `var` names and type-switch aliases, which
            // are therefore not listed.
            "range_clause" | "receive_statement" if !defines(node) => {
                if let Some(left) = node.child_by_field_name("left") {
                    push_list(left, out);
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
}

fn defines(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).any(|child| child.kind() == ":=");
    found
}

fn push_list<'t>(left: Node<'t>, out: &mut Vec<Node<'t>>) {
    if left.kind() == "expression_list" {
        let mut cursor = left.walk();
        out.extend(left.named_children(&mut cursor).filter(|c| !c.is_extra()));
    } else if !left.is_extra() {
        out.push(left);
    }
}

/// The first named child that is not an extra.
pub(super) fn first_named(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let found = node.named_children(&mut cursor).find(|c| !c.is_extra());
    found
}

/// Every path one target expression writes. `_` is no write; a target that holds no identifier
/// stores through a computed pointer and yields nothing (the alias exclusion).
pub(super) fn read(parsed: &ParsedFile, target: Node<'_>) -> Vec<Target> {
    if let Some((path, root_byte, plain)) = class(parsed, target) {
        if path.base == "_" {
            return Vec::new();
        }
        return vec![Target {
            path,
            root_byte,
            plain,
            fallback: false,
        }];
    }
    let mut out = Vec::new();
    let mut stack = vec![target];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            let name = parsed.node_text(&node);
            if name != "_" {
                out.push(Target {
                    path: AccessPath::simple(name),
                    root_byte: node.start_byte(),
                    plain: false,
                    fallback: true,
                });
            }
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    out.sort_by_key(|t| t.root_byte);
    out
}

/// The classified reading: `(path, root byte, plain)`, or `None` for the fallback.
fn class(parsed: &ParsedFile, node: Node<'_>) -> Option<(AccessPath, usize, bool)> {
    match node.kind() {
        "identifier" => Some((
            AccessPath::simple(parsed.node_text(&node)),
            node.start_byte(),
            true,
        )),
        "parenthesized_expression" => {
            let (path, byte, _) = class(parsed, first_named(node)?)?;
            Some((path, byte, false))
        }
        "selector_expression" => {
            let (mut path, byte, _) = class(parsed, node.child_by_field_name("operand")?)?;
            let field = node.child_by_field_name("field")?;
            // The producer records a path no deeper than the limit and nothing below an element
            // store (`ts[0].g` is `ts.[]`); the write is recorded at that cut.
            if path.fields.len() < DEFAULT_K_LIMIT && !below_element(&path) {
                path.fields.push(parsed.node_text(&field).to_owned());
            }
            Some((path, byte, false))
        }
        "unary_expression"
            if node
                .child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "*") =>
        {
            let (path, byte, _) = class(parsed, node.child_by_field_name("operand")?)?;
            Some((path, byte, false))
        }
        "index_expression" => {
            let (mut path, byte, _) = class(parsed, node.child_by_field_name("operand")?)?;
            if path.fields.len() < DEFAULT_K_LIMIT && !below_element(&path) {
                path.fields.push(ARRAY_FIELD.to_owned());
            }
            Some((path, byte, false))
        }
        _ => None,
    }
}

fn below_element(path: &AccessPath) -> bool {
    path.fields.iter().any(|f| f == ARRAY_FIELD)
}
