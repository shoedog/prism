//! A1 (#1089) review round 2: the writes whose base placement A1 trusts.
//!
//! The base places every def recorded inside a function literal on the owner statement that holds
//! the outermost literal (the creation statement), as if the literal's body ran there. That is the
//! literal's run time when the literal runs in place: it is immediately invoked outside `go`/`defer`
//! (`go_literal_mode::immediately_invoked`, the recall lane's run-site rule for a callee) and is
//! neither in a `select`/`switch` case header (run on entry, placed on the case's line) nor in the
//! right operand of `&&`/`||` (run only when the left one allows). A write in such a literal keeps
//! the base's kill and labels when, in addition, the one owner node it is placed on orders it:
//! - it runs on every run of the creation statement: its statement is a direct statement of the
//!   body of every literal around it, each of those literals runs in place, and no `return`, `goto`
//!   or label of a body precedes it;
//! - it is the only write of its root spelling in the outermost literal (two writes collapsed onto
//!   one node lose their order), and the creation statement spells the root nowhere outside the
//!   literal (`x = func() int { x = 2; .. }()` overwrites the literal's write on the same node);
//! - it lies on an interior line of the outermost literal, so line placement puts it on the
//!   creation statement and not on a statement sharing the literal's first or last line.
//!
//! The reading never takes a child by position: only by field name or by kind.
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// The literal runs where the owner places its defs: immediately invoked outside `go`/`defer`, not
/// in a case header, not in the right operand of a short-circuit operator.
pub(super) fn runs_in_place(literal: Node<'_>) -> bool {
    super::super::go_literal_mode::immediately_invoked(literal)
        && case_header_statement(literal).is_none()
        && !short_circuit_operand(literal)
}

/// The `select` or `switch` statement whose case header holds `literal`.
pub(super) fn case_header_statement(literal: Node<'_>) -> Option<Node<'_>> {
    let mut node = literal;
    while let Some(parent) = node.parent() {
        let header = match parent.kind() {
            "communication_case" => parent.child_by_field_name("communication"),
            "expression_case" => parent.child_by_field_name("value"),
            _ => None,
        };
        if header.is_some_and(|h| {
            h.start_byte() <= literal.start_byte() && literal.end_byte() <= h.end_byte()
        }) {
            if let Some(statement) = parent.parent() {
                return Some(statement);
            }
        }
        if matches!(parent.kind(), "function_declaration" | "method_declaration") {
            break;
        }
        node = parent;
    }
    None
}

/// `literal` lies in the right operand of `&&` or `||` below its nearest statement.
fn short_circuit_operand(literal: Node<'_>) -> bool {
    let mut node = literal;
    while let Some(parent) = node.parent() {
        if super::is_statement(parent.kind()) || parent.kind() == "func_literal" {
            return false;
        }
        if parent.kind() == "binary_expression"
            && parent
                .child_by_field_name("operator")
                .is_some_and(|op| matches!(op.kind(), "&&" | "||"))
            && parent
                .child_by_field_name("right")
                .is_some_and(|right| right.id() == node.id())
        {
            return true;
        }
        node = parent;
    }
    false
}

/// The nearest statement ancestor of `node`, below the owner.
fn statement_of(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    loop {
        let parent = node.parent()?;
        if super::is_statement(parent.kind()) {
            return Some(parent);
        }
        if matches!(parent.kind(), "function_declaration" | "method_declaration") {
            return None;
        }
        node = parent;
    }
}

/// The literal whose body lists `statement` directly.
fn body_owner(statement: Node<'_>) -> Option<Node<'_>> {
    let list = statement
        .parent()
        .filter(|p| p.kind() == "statement_list")?;
    let block = list.parent().filter(|p| p.kind() == "block")?;
    let literal = block.parent().filter(|p| p.kind() == "func_literal")?;
    literal
        .child_by_field_name("body")
        .is_some_and(|b| b.id() == block.id())
        .then_some(literal)
}

/// A `return`, `goto` or labeled statement of `body` (nested literals excluded) starts before
/// `before`.
fn jump_before(body: Node<'_>, before: usize) -> bool {
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        if node.start_byte() >= before {
            continue;
        }
        if matches!(
            node.kind(),
            "return_statement" | "goto_statement" | "labeled_statement"
        ) {
            return true;
        }
        if node.kind() == "func_literal" {
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}

/// The write whose root identifier starts at `byte` runs on every run of the outermost literal's
/// creation statement, every literal around it running in place. Returns that outermost literal.
fn unconditional<'t>(parsed: &'t ParsedFile, byte: usize) -> Option<Node<'t>> {
    let leaf = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(byte, byte)?;
    let mut statement = statement_of(leaf)?;
    loop {
        let literal = body_owner(statement)?;
        let body = literal.child_by_field_name("body")?;
        if !runs_in_place(literal) || jump_before(body, statement.start_byte()) {
            return None;
        }
        let outer = statement_of(literal)?;
        let mut node = outer;
        let nested = loop {
            match node.parent() {
                Some(p) if p.kind() == "func_literal" => break true,
                Some(p) if matches!(p.kind(), "function_declaration" | "method_declaration") => {
                    break false
                }
                Some(p) => node = p,
                None => break false,
            }
        };
        if !nested {
            return Some(literal);
        }
        statement = outer;
    }
}

/// The creation statement of `outermost` spells `name` outside the literal.
fn spelled_outside(parsed: &ParsedFile, outermost: Node<'_>, name: &str) -> bool {
    let statement = super::creation_statement(outermost);
    let mut stack = vec![statement];
    while let Some(node) = stack.pop() {
        if node.id() == outermost.id() {
            continue;
        }
        if node.kind() == "identifier" && parsed.node_text(&node) == name {
            return true;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}

/// One literal write, for the in-place decision: root identifier byte and root spelling.
pub(super) struct Write<'s> {
    pub(super) byte: usize,
    pub(super) base: &'s str,
    /// The outermost literal holding it.
    pub(super) outer: (usize, usize),
}

/// Per write of `writes`, whether its base placement is trusted (the module's three conditions).
/// Two writes at one byte with one root spelling are one write (a recorded def and its syntactic
/// target).
pub(super) fn trusted(parsed: &ParsedFile, writes: &[Write<'_>]) -> Vec<bool> {
    let sites = |w: &Write<'_>| {
        let mut bytes: Vec<usize> = writes
            .iter()
            .filter(|o| o.outer == w.outer && o.base == w.base)
            .map(|o| o.byte)
            .collect();
        bytes.sort_unstable();
        bytes.dedup();
        bytes.len()
    };
    writes
        .iter()
        .map(|w| {
            if sites(w) != 1 {
                return false;
            }
            let Some(outermost) = unconditional(parsed, w.byte) else {
                return false;
            };
            let line = |byte: usize| {
                parsed
                    .tree
                    .root_node()
                    .descendant_for_byte_range(byte, byte)
            };
            let interior = line(w.byte).is_some_and(|n| {
                outermost.start_position().row < n.start_position().row
                    && n.start_position().row < outermost.end_position().row
            });
            interior
                && (outermost.start_byte(), outermost.end_byte()) == w.outer
                && !spelled_outside(parsed, outermost, w.base)
        })
        .collect()
}
