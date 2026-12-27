//! Wrapped assignments: the reads of a value that sit on another line than the one name the value
//! is given to (stmt-span S2-min, issue #1093; Python, Go, JavaScript, TypeScript and TSX).
//!
//! The forward walkers join a read to the definitions on its own line, so in
//! `t = wrap(<newline> src <newline>)` the read of `src` reaches nothing. This module certifies,
//! from the syntax alone, that such a read feeds the target. The certificate is positive and
//! closed: a statement kind, target shape, route kind or leaf that is not listed gives nothing,
//! and then only the line rule applies. It never says that a read does NOT feed a name.
//!
//! What must hold (the language modules list the node kinds):
//! - the statement is an assignment or a declaration with exactly one value and exactly one target,
//!   and the target is an identifier or an attribute (selector) chain on an identifier, on one line;
//! - it lies in a function body (a class body refuses), holds no parse error and no nested write
//!   (Python `:=`), and shares none of its lines with another statement;
//! - every node from the value down to the read is a listed kind entered through a slot that yields
//!   its value: transparent (parentheses, `await`, a Go type assertion), an operand (arithmetic,
//!   string building, a conditional's arm, the right side of `and`/`or`), a call's argument, or a
//!   call that a chain goes on from (`q.filter(src)` in `q.filter(src).first()`);
//! - JavaScript and TypeScript list less: the target and the read are names, and the routes are
//!   parentheses, `await` and the arguments of a call of a name or a chain of names;
//! - the read is an identifier or a whole chain (`req.body` certifies the path `req.body`, never
//!   its base `req`), on one line, another one than the target's;
//! - its base name does not also occur, on the same line, inside a nested scope of the value
//!   (lambda, comprehension, function literal), since the graph keeps one node per path and line;
//!   nor does the target's base name on the target's line.
//!
//! Refused with everything else: chained and multiple targets, collections and composite literals,
//! comprehensions, function literals, named receivers and callees, star and spread arguments, subscripts,
//! comparisons (but for a Python condition passed to a call, `q.where(Row.id == src)`),
//! conditional tests, the left side of `and`/`or`.

use std::collections::BTreeSet;

use tree_sitter::Node;

use super::ParsedFile;
use crate::access_path::AccessPath;
use crate::languages::Language;

/// What the value is, seen from the read: the first construct below the value's root that is not
/// transparent.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum ValueFeedRole {
    /// The value is the read itself.
    Copy,
    /// An operand of an operator or of a string being built, or an arm of a conditional.
    Operand,
    /// An argument of a call.
    Argument,
}

/// One certified read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WrappedRead {
    pub path: AccessPath,
    pub line: usize,
    pub role: ValueFeedRole,
    /// The bytes of the read, for a language whose tables are `exact`. Last: it orders last.
    pub span: Option<(usize, usize)>,
}

/// One statement with at least one certified read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrappedValue {
    pub target: AccessPath,
    pub target_line: usize,
    /// Sorted, without duplicates.
    pub reads: Vec<WrappedRead>,
    /// The bytes of the target, for a language whose tables are `exact`.
    pub target_span: Option<(usize, usize)>,
}

/// An assignment or a declaration of the listed kinds with one target and one value.
pub(super) struct Site<'a> {
    /// The node whose lines must hold nothing else.
    pub statement: Node<'a>,
    pub target: Node<'a>,
    pub value: Node<'a>,
    /// The statement's own assignment, where its kind is one of the nested writes.
    pub write: Option<Node<'a>>,
}

/// The syntax tables of one language.
pub(super) struct Tables {
    /// The site a node is, if it is a listed statement.
    pub site: for<'a> fn(&ParsedFile, Node<'a>) -> Option<Site<'a>>,
    /// The children of a route node whose value the node yields or takes in, with the role the node
    /// gives (`None`: transparent). Any other node gives none.
    pub slots: for<'a> fn(&ParsedFile, Node<'a>) -> Vec<(Node<'a>, Option<ValueFeedRole>)>,
    /// Attribute (selector) node: its kind, object field and name field. `None`: a target and a
    /// read are identifiers only.
    pub chain: Option<(&'static str, &'static str, &'static str)>,
    /// Whether the edges join the nodes with exactly the certified bytes, and not every node of the
    /// path on the line.
    pub exact: bool,
    pub functions: &'static [&'static str],
    pub classes: &'static [&'static str],
    /// Scopes nested in an expression.
    pub nested_scopes: &'static [&'static str],
    /// Expressions that write a name.
    pub nested_writes: &'static [&'static str],
    pub line_comment: &'static str,
}

/// The named children of `node`, comments left out.
pub(super) fn operands(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

/// The call that a chain of attributes (selectors) goes on from: `q.filter(x)` for
/// `q.filter(x).rows.first`. `None` where the chain starts at a name or at anything else.
pub(super) fn call_below<'a>(
    tables: &Tables,
    call: &str,
    node: Node<'a>,
) -> Option<(Node<'a>, Option<ValueFeedRole>)> {
    let (chain, object, _) = tables.chain?;
    let mut at = node;
    while at.kind() == chain {
        at = at.child_by_field_name(object)?;
        loop {
            at = match at.kind() {
                "type_assertion_expression" => at.child_by_field_name("operand")?,
                "parenthesized_expression" | "await" => match operands(at)[..] {
                    [inner] => inner,
                    _ => return None,
                },
                _ => break,
            };
        }
    }
    (node.kind() == chain && at.kind() == call).then_some((at, Some(ValueFeedRole::Argument)))
}

fn on_one_line(node: Node<'_>) -> bool {
    node.start_position().row == node.end_position().row
}

fn line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

fn bytes(node: Node<'_>) -> (usize, usize) {
    (node.start_byte(), node.end_byte())
}

impl ParsedFile {
    /// The certified reads of every wrapped assignment, in source order. Empty for a language
    /// without tables.
    pub(crate) fn wrapped_values(&self) -> Vec<WrappedValue> {
        let tables = match self.language {
            Language::Python => &super::python::wrapped_value::TABLES,
            Language::Go => &super::go::wrapped_value::TABLES,
            Language::JavaScript | Language::TypeScript | Language::Tsx => {
                &super::js_ts::wrapped_value::TABLES
            }
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        // A node on one line holds no statement on several.
        let mut stack = vec![(self.tree.root_node(), false)];
        while let Some((node, in_function)) = stack.pop() {
            if on_one_line(node) {
                continue;
            }
            if in_function {
                out.extend(self.wrapped_value(tables, node));
            }
            let in_function = if tables.functions.contains(&node.kind()) {
                true
            } else {
                in_function && !tables.classes.contains(&node.kind())
            };
            let mut cursor = node.walk();
            let children: Vec<_> = node.named_children(&mut cursor).collect();
            stack.extend(children.into_iter().rev().map(|child| (child, in_function)));
        }
        out
    }

    fn wrapped_value(&self, tables: &Tables, node: Node<'_>) -> Option<WrappedValue> {
        let site = (tables.site)(self, node)?;
        let target = self.value_chain(tables, site.target)?;
        if site.statement.has_error() || !self.owns_its_lines(tables, site.statement) {
            return None;
        }
        let target_line = line(site.target);
        let mut reads = BTreeSet::new();
        let mut stack = vec![(site.value, None)];
        while let Some((node, role)) = stack.pop() {
            if let Some(path) = self.value_chain(tables, node) {
                if line(node) != target_line {
                    reads.insert(WrappedRead {
                        path,
                        line: line(node),
                        role: role.unwrap_or(ValueFeedRole::Copy),
                        span: tables.exact.then(|| bytes(node)),
                    });
                }
                continue;
            }
            let slots = (tables.slots)(self, node);
            stack.extend(slots.into_iter().map(|(slot, step)| (slot, role.or(step))));
        }
        if reads.is_empty() {
            return None;
        }
        let nested = self.nested_occurrences(tables, site.statement, site.write)?;
        let clear = |base: &str, line| !nested.contains(&(line, base));
        reads.retain(|read| clear(&read.path.base, read.line));
        (!reads.is_empty() && clear(&target.base, target_line)).then(|| WrappedValue {
            target,
            target_line,
            reads: reads.into_iter().collect(),
            target_span: tables.exact.then(|| bytes(site.target)),
        })
    }

    /// The path of an identifier or, where the tables admit one, of a chain of names on an
    /// identifier, all on one line.
    fn value_chain(&self, tables: &Tables, node: Node<'_>) -> Option<AccessPath> {
        let mut fields = Vec::new();
        let mut at = node;
        if let Some((kind, object, name)) = tables.chain {
            while at.kind() == kind {
                fields.push(self.node_text(&at.child_by_field_name(name)?).to_string());
                at = at.child_by_field_name(object)?;
            }
        }
        fields.reverse();
        (at.kind() == "identifier" && on_one_line(node))
            .then(|| AccessPath::with_fields(self.node_text(&at), fields))
    }

    /// Nothing but blanks before the statement on its first line, and nothing but blanks or a line
    /// comment after it on its last.
    fn owns_its_lines(&self, tables: &Tables, statement: Node<'_>) -> bool {
        let source = self.source.as_bytes();
        let blank = |byte: &u8| matches!(byte, b' ' | b'\t');
        let before = source[..statement.start_byte()].iter().rev();
        let first = before.take_while(|byte| **byte != b'\n').all(|b| blank(b));
        let after = &source[statement.end_byte()..];
        let after = after.split(|byte| *byte == b'\n').next().unwrap_or(after);
        let after = after.strip_suffix(b"\r").unwrap_or(after);
        let start = after.iter().position(|byte| !blank(byte));
        let rest = start.map_or(&[][..], |start| &after[start..]);
        first && (rest.is_empty() || rest.starts_with(tables.line_comment.as_bytes()))
    }

    /// The names inside the nested scopes of `statement`, by line; `None` when an expression in it,
    /// other than its own assignment `write`, writes a name.
    fn nested_occurrences<'a>(
        &'a self,
        tables: &Tables,
        statement: Node<'_>,
        write: Option<Node<'_>>,
    ) -> Option<BTreeSet<(usize, &'a str)>> {
        let mut out = BTreeSet::new();
        let mut stack = vec![(statement, false)];
        while let Some((node, nested)) = stack.pop() {
            if tables.nested_writes.contains(&node.kind()) && write != Some(node) {
                return None;
            }
            let nested = nested || tables.nested_scopes.contains(&node.kind());
            // `{a}` reads `a` too (JavaScript and TypeScript).
            if nested && matches!(node.kind(), "identifier" | "shorthand_property_identifier") {
                out.insert((line(node), self.node_text(&node)));
            }
            let mut cursor = node.walk();
            stack.extend(
                node.named_children(&mut cursor)
                    .map(|child| (child, nested)),
            );
        }
        Some(out)
    }
}

#[cfg(test)]
#[path = "wrapped_value_tests.rs"]
mod wrapped_value_tests;
