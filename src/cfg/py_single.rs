//! Python functions whose whole body is one CFG node (#1085).
//!
//! The CFG is line-granular: edges join distinct statement lines. A Python
//! function whose statement universe is a single line (`def f(v):\n    return
//! v`) has no edge to build, and reaching definitions refused it
//! (`RdUnavailable::NoCfgEdges`), labelling every DataFlow edge of the owner
//! `NameOnly(CfgIncomplete)`. This module is the Python sibling of `js_single`:
//! it certifies when that edge-free CFG is complete, so the pass may run on it.
//! It adds no CFG edge and no DataFlow edge; only the label of an existing edge
//! can move.
//!
//! Inside one node the solver orders nothing, so the node is complete only when
//! nothing in it can rebind a name before a read, hold a read that never runs,
//! or hold a spelling the producer takes for a read of a name that it does not
//! load. The certificate is POSITIVE (#1105 fold 1, replacing a deny-list of
//! node kinds): an owner is admitted only when all of these hold.
//! - (a) The owner is a plain `function_definition` without parse errors (a
//!   decorated owner gains no `exact`: its formals sit on the decorator line),
//!   and its body is exactly one statement with no `;` (a second statement can
//!   rebind a name or never run: `return; g(v)`). The statement universe is one
//!   line.
//! - (b) The statement is one of [`STATEMENTS`]. An expression statement holds
//!   expressions, or exactly one plain `=` assignment without annotation whose
//!   target is one of [`TARGETS`] (a name the producer records a def for, or a
//!   store into an attribute or a subscript, which binds no name) and whose value
//!   is an expression. The store runs after every read of the statement.
//! - (c) Every node of the statement is one of [`EXPRESSIONS`], and every node
//!   of the signature (parameters, type parameters, return annotation) is one of
//!   [`SIGNATURE`] or [`EXPRESSIONS`].
//! - (d) No spelling that has a value occurrence in the function (a formal, the
//!   assignment target or a read) also has an occurrence that loads nothing the
//!   function binds: the function's own name, a keyword-argument name, an
//!   attribute name after the dot, an annotation, or a parameter default
//!   (evaluated in the enclosing scope). The producer finds a name's uses by
//!   spelling, so such an occurrence would be a use of the formal. Every
//!   identifier is ASCII (Python compares NFKC forms, the producer bytes).
//! - (e) The recorded definitions bind distinct names (as for the JS family: a
//!   node cannot order two definitions of one name it contains).
//!
//! A read inside a short-circuit operand, a conditional-expression arm, a
//! chained comparison or an `assert` message is labelled as in a
//! multi-statement owner: the model is path-insensitive inside an expression.
//! The producer's fallback cap does not ask this certificate
//! (`reaching::preflight::unavailable_before_edges` keeps main's availability),
//! so admission never adds an edge above the cap.
//!
//! Every other language answers `false` here, so its admission is exactly
//! `js_single`'s.
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// (b) The statement kinds a one-node owner may consist of.
const STATEMENTS: &[&str] = &[
    "return_statement",
    "expression_statement",
    "raise_statement",
    "assert_statement",
];

/// (b) Assignment targets: a name, or a store into an attribute or a subscript.
const TARGETS: &[&str] = &["identifier", "attribute", "subscript"];

/// (c) Node kinds allowed under the statement and in the signature.
const EXPRESSIONS: &[&str] = &[
    "identifier",
    "attribute",
    "call",
    "argument_list",
    "keyword_argument",
    "list_splat",
    "dictionary_splat",
    "subscript",
    "slice",
    "string",
    "string_start",
    "string_content",
    "string_end",
    "escape_sequence",
    "escape_interpolation",
    "interpolation",
    "type_conversion",
    "concatenated_string",
    "integer",
    "float",
    "true",
    "false",
    "none",
    "ellipsis",
    "binary_operator",
    "unary_operator",
    "not_operator",
    "boolean_operator",
    "comparison_operator",
    "conditional_expression",
    "parenthesized_expression",
    "tuple",
    "list",
    "set",
    "dictionary",
    "pair",
    "expression_list",
    "await",
    "yield",
    "comment",
    "line_continuation",
];

/// (c) Node kinds allowed in the signature besides [`EXPRESSIONS`].
const SIGNATURE: &[&str] = &[
    "parameters",
    "typed_parameter",
    "default_parameter",
    "typed_default_parameter",
    "list_splat_pattern",
    "dictionary_splat_pattern",
    "keyword_separator",
    "positional_separator",
    "type",
    "generic_type",
    "type_parameter",
    "union_type",
    "member_type",
    "constrained_type",
    "splat_type",
];

/// (a) The one statement of the body: no `;`, extras (comments, line continuations) aside.
fn the_statement<'a>(function: &Node<'a>) -> Option<Node<'a>> {
    let body = function.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let mut statements = Vec::new();
    for child in body.children(&mut cursor) {
        if child.kind() == ";" {
            return None;
        }
        if child.is_named() && !child.is_extra() {
            statements.push(child);
        }
    }
    match statements.as_slice() {
        [statement] => Some(*statement),
        _ => None,
    }
}

/// (b) The statement's kind, and the shape of an expression statement that assigns. Returns the
/// assignment node, if any, which (c) admits in that one position.
fn statement_shape<'a>(
    parsed: &ParsedFile,
    statement: &Node<'a>,
    def_bases: &[&str],
) -> Result<Option<Node<'a>>, ()> {
    if !STATEMENTS.contains(&statement.kind()) {
        return Err(());
    }
    if statement.kind() != "expression_statement" {
        return Ok(None);
    }
    let mut cursor = statement.walk();
    let children: Vec<Node<'a>> = statement
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect();
    let Some(assignment) = children.iter().find(|child| child.kind() == "assignment") else {
        return Ok(None);
    };
    let (Some(left), Some(_value)) = (
        assignment.child_by_field_name("left"),
        assignment.child_by_field_name("right"),
    ) else {
        return Err(());
    };
    let plain = children.len() == 1
        && assignment.child_by_field_name("type").is_none()
        && TARGETS.contains(&left.kind())
        && (left.kind() != "identifier" || def_bases.contains(&parsed.node_text(&left)));
    if plain {
        Ok(Some(*assignment))
    } else {
        Err(())
    }
}

/// The named descendants of `node`, `node` excluded.
fn named_descendants<'a>(node: &Node<'a>) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![*node];
    while let Some(next) = stack.pop() {
        let mut cursor = next.walk();
        for child in next.named_children(&mut cursor) {
            out.push(child);
            stack.push(child);
        }
    }
    out
}

/// (c) Every node of the statement is an expression kind (the admitted assignment aside), and every
/// node of the signature a signature or expression kind.
fn closed_kinds(function: &Node<'_>, statement: &Node<'_>, assignment: Option<Node<'_>>) -> bool {
    let assignment = assignment.map(|node| node.id());
    let statement_closed = named_descendants(statement)
        .iter()
        .all(|node| Some(node.id()) == assignment || EXPRESSIONS.contains(&node.kind()));
    let name = function.child_by_field_name("name").map(|node| node.id());
    let body = function.child_by_field_name("body").map(|node| node.id());
    let mut cursor = function.walk();
    let signature_closed = function.named_children(&mut cursor).all(|child| {
        Some(child.id()) == name
            || Some(child.id()) == body
            || child.is_extra()
            || std::iter::once(child)
                .chain(named_descendants(&child))
                .all(|node| SIGNATURE.contains(&node.kind()) || EXPRESSIONS.contains(&node.kind()))
    });
    statement_closed && signature_closed
}

/// (d) Whether an identifier occurrence is a value occurrence (a formal, the assignment target or a
/// read the producer records as a use), as opposed to an occurrence that loads nothing the function
/// binds.
fn is_value_occurrence(ident: &Node<'_>, function: &Node<'_>) -> bool {
    let mut child = *ident;
    while let Some(parent) = child.parent() {
        if parent.id() == function.id() {
            break;
        }
        match parent.kind() {
            "type" => return false,
            "parameters" => return is_formal(ident, &child),
            _ => child = parent,
        }
    }
    let parent = match ident.parent() {
        Some(parent) if parent.id() != function.id() => parent,
        // The function's own name.
        _ => return false,
    };
    let is_field = |field: &str| {
        parent
            .child_by_field_name(field)
            .is_some_and(|node| node.id() == ident.id())
    };
    match parent.kind() {
        "keyword_argument" => !is_field("name"),
        "attribute" => !is_field("attribute"),
        _ => true,
    }
}

/// (d) Whether `ident`, under the parameter `param` (a child of `parameters`; annotations are already
/// excluded), is the name the parameter declares rather than a default evaluated outside.
fn is_formal(ident: &Node<'_>, param: &Node<'_>) -> bool {
    match param.kind() {
        "identifier" => param.id() == ident.id(),
        "typed_parameter" | "list_splat_pattern" | "dictionary_splat_pattern" => true,
        // `default_parameter` and `typed_default_parameter` declare their `name` only; any other
        // parameter shape declares nothing the certificate knows.
        _ => param
            .child_by_field_name("name")
            .is_some_and(|name| name.id() == ident.id()),
    }
}

/// (d) No spelling with a value occurrence also has a non-value occurrence; every identifier is ASCII.
fn spellings_are_reads(parsed: &ParsedFile, function: &Node<'_>) -> bool {
    let mut roles: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    for node in named_descendants(function) {
        if node.kind() != "identifier" {
            continue;
        }
        let text = parsed.node_text(&node);
        if !text.is_ascii() {
            return false;
        }
        let entry = roles.entry(text).or_default();
        if is_value_occurrence(&node, function) {
            entry.0 = true;
        } else {
            entry.1 = true;
        }
    }
    roles.values().all(|(value, other)| !(*value && *other))
}

/// Whether a Python owner with no CFG edge has a complete, edge-free CFG (see the module doc).
pub(crate) fn single_node_cfg_is_complete(
    parsed: &ParsedFile,
    owner: &Node<'_>,
    statement_lines: usize,
    def_bases: &[&str],
) -> bool {
    if parsed.language != Language::Python
        || statement_lines != 1
        || owner.kind() != "function_definition"
        || owner
            .parent()
            .is_some_and(|parent| parent.kind() == "decorated_definition")
        || owner.has_error()
    {
        return false;
    }
    let Some(statement) = the_statement(owner) else {
        return false;
    };
    let Ok(assignment) = statement_shape(parsed, &statement, def_bases) else {
        return false;
    };
    if !closed_kinds(owner, &statement, assignment) || !spellings_are_reads(parsed, owner) {
        return false;
    }
    let mut seen = BTreeSet::new();
    def_bases.iter().all(|base| seen.insert(*base))
}

/// The one-node admission the reaching-definitions solver asks: the JS family's certificate
/// (`js_single`, unchanged) or, for Python, this module's.
pub(crate) fn one_node_cfg_is_complete(
    parsed: &ParsedFile,
    owner: &Node<'_>,
    statement_lines: usize,
    def_bases: &[&str],
) -> bool {
    if parsed.language == Language::Python {
        single_node_cfg_is_complete(parsed, owner, statement_lines, def_bases)
    } else {
        super::js_single::single_node_cfg_is_complete(parsed, statement_lines, def_bases)
    }
}

#[cfg(test)]
#[path = "py_single_tests.rs"]
mod tests;
