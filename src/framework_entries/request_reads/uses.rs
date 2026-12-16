//! The occurrences of a parameter's name inside its handler, as the pilot script's `_HPReads`
//! selects them (lane 6 port, S2; Refs #845): a `Name` in a Load context, in the handler's own
//! scope, whose name has no other binder anywhere in the handler (`bindings_in(fn) == [fn]`),
//! and that the script's block walk reaches.
//!
//! Every identifier token of the handler is classified once by its parent: an attribute or
//! keyword name is not a `Name`, a load is, and a binder or any position this module does not
//! know withholds the name entirely (a positive list, fail closed: a token it cannot place
//! never becomes a read, and never lets a rebinding go unseen).
use super::syntax::{children, field, identifier};
use crate::ast::ParsedFile;
use std::collections::BTreeMap;
use tree_sitter::Node;

/// What an identifier token is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A `Name` in a Load context.
    Load,
    /// Not a `Name`: an attribute name or a keyword argument name.
    Ignore,
    /// A binder, or a position this reader does not place.
    Unknown,
}

/// Every identifier token of one handler statement, by (NFKC) name.
pub(super) struct Tokens<'t> {
    by_name: BTreeMap<String, Vec<(Node<'t>, Role)>>,
}

impl<'t> Tokens<'t> {
    pub fn new(file: &ParsedFile, statement: Node<'t>) -> Self {
        let mut by_name: BTreeMap<String, Vec<(Node<'t>, Role)>> = BTreeMap::new();
        super::syntax::preorder(statement, |node| {
            if node.kind() == "identifier" {
                let role = role(node);
                by_name
                    .entry(identifier(file, node))
                    .or_default()
                    .push((node, role));
            }
            true
        });
        Self { by_name }
    }

    /// The loads of `name` that can be reads: in the body of `def`, outside every nested scope.
    /// Empty when anything else binds or may bind the name in the handler, so the formal `own`
    /// is its only binder.
    pub fn loads(&self, name: &str, own: Node<'t>, def: Node<'t>) -> Vec<Node<'t>> {
        let (Some(tokens), Some(body)) = (self.by_name.get(name), field(def, "body")) else {
            return Vec::new();
        };
        let handler_name = field(def, "name").map(|n| n.id());
        let mut uses = Vec::new();
        for &(node, role) in tokens {
            if node.id() == own.id() || Some(node.id()) == handler_name {
                continue;
            }
            match role {
                Role::Ignore => {}
                Role::Unknown => return Vec::new(),
                Role::Load => {
                    let inside = body.start_byte() <= node.start_byte()
                        && node.end_byte() <= body.end_byte();
                    if inside && !nested(node, def) {
                        uses.push(node);
                    }
                }
            }
        }
        uses
    }
}

fn role(node: Node<'_>) -> Role {
    let Some(parent) = node.parent() else {
        return Role::Unknown;
    };
    let is = |name: &str| field(parent, name).is_some_and(|child| child.id() == node.id());
    match parent.kind() {
        "attribute" if is("attribute") => return Role::Ignore,
        "keyword_argument" if is("name") => return Role::Ignore,
        "keyword_pattern"
            if children(parent)
                .first()
                .is_some_and(|name| name.id() == node.id()) =>
        {
            return Role::Ignore
        }
        _ => {}
    }
    if is_target(node) {
        return Role::Unknown;
    }
    let load = match parent.kind() {
        "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => is("right"),
        "call" => is("function"),
        "attribute" => is("object"),
        "default_parameter"
        | "typed_default_parameter"
        | "named_expression"
        | "keyword_argument" => is("value"),
        "lambda" | "list_comprehension" | "set_comprehension" | "generator_expression" => {
            is("body")
        }
        "if_statement" | "elif_clause" | "while_statement" => is("condition"),
        "match_statement" => is("subject"),
        "interpolation" | "format_expression" => is("expression"),
        "with_item" => is("value"),
        // `with x as y`, `except E as y`: the value; in a `case` the identifier is the alias
        "as_pattern" => {
            field(parent, "alias").is_some()
                && children(parent)
                    .first()
                    .is_some_and(|v| v.id() == node.id())
        }
        "argument_list"
        | "as_pattern"
        | "assert_statement"
        | "await"
        | "binary_operator"
        | "boolean_operator"
        | "comparison_operator"
        | "conditional_expression"
        | "decorator"
        | "dictionary_splat"
        | "expression_list"
        | "expression_statement"
        | "if_clause"
        | "list"
        | "list_splat"
        | "not_operator"
        | "pair"
        | "parenthesized_expression"
        | "raise_statement"
        | "return_statement"
        | "set"
        | "slice"
        | "subscript"
        | "tuple"
        | "type"
        | "unary_operator"
        | "yield" => true,
        _ => false,
    };
    if load {
        Role::Load
    } else {
        Role::Unknown
    }
}

/// Whether the identifier is bound by its position: an assignment, loop or comprehension
/// target, a `with` or `except` alias, a `del` operand, a walrus name or a `type` alias name.
fn is_target(node: Node<'_>) -> bool {
    let mut child = node;
    while let Some(parent) = child.parent() {
        let is = |name: &str| field(parent, name).is_some_and(|c| c.id() == child.id());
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
                return is("left")
            }
            "named_expression" => return is("name"),
            "type" => {
                return parent.parent().is_some_and(|alias| {
                    alias.kind() == "type_alias_statement"
                        && field(alias, "left").is_some_and(|left| left.id() == parent.id())
                })
            }
            _ => return false,
        }
    }
    false
}

/// Inside a function, class, lambda or comprehension nested in `def` (the script's `SCOPES`;
/// a decorator belongs to the definition it decorates).
fn nested(node: Node<'_>, def: Node<'_>) -> bool {
    let mut current = node;
    while let Some(parent) = current.parent() {
        if parent.id() == def.id() {
            return false;
        }
        if matches!(
            parent.kind(),
            "function_definition"
                | "class_definition"
                | "decorated_definition"
                | "lambda"
                | "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression"
        ) {
            return true;
        }
        current = parent;
    }
    false
}

/// Whether the script's block walk (`_HPReads.visit`) reaches `top`: statements after a
/// `return`, `raise`, `break` or `continue` in a list the walk cuts (the handler body, `if`,
/// `elif`, `else` of `if`, `for` and `while`, loop bodies) are not visited, and neither is an
/// annotation, nor anything of an annotated assignment without a value.
pub(super) fn visited(top: Node<'_>, def: Node<'_>) -> bool {
    let mut node = top;
    while let Some(parent) = node.parent() {
        if parent.id() == def.id() {
            break;
        }
        match parent.kind() {
            "assignment" if field(parent, "type").is_some() => {
                let annotation = field(parent, "type").is_some_and(|t| t.id() == node.id());
                if annotation || field(parent, "right").is_none() {
                    return false;
                }
            }
            "block" if cut_list(parent) => {
                let mut earlier = node.prev_sibling();
                while let Some(statement) = earlier {
                    if matches!(
                        statement.kind(),
                        "return_statement"
                            | "raise_statement"
                            | "break_statement"
                            | "continue_statement"
                    ) {
                        return false;
                    }
                    earlier = statement.prev_sibling();
                }
            }
            _ => {}
        }
        node = parent;
    }
    true
}

/// The statement lists `_HPReads.block` walks (it stops after a terminal statement).
fn cut_list(block: Node<'_>) -> bool {
    let Some(parent) = block.parent() else {
        return false;
    };
    match parent.kind() {
        "function_definition"
        | "if_statement"
        | "elif_clause"
        | "for_statement"
        | "while_statement" => true,
        "else_clause" => parent.parent().is_some_and(|owner| {
            matches!(
                owner.kind(),
                "if_statement" | "for_statement" | "while_statement"
            )
        }),
        _ => false,
    }
}

/// Whether `statement` holds a type-parameter list anywhere (S2 fold 1, E2): the `[..]` of a
/// `def` (sync or async) or `class`, or of a `type` alias name. A subscripted annotation
/// (`list[int]`) is the same `generic_type` node in the grammar and is no type-parameter list.
pub(super) fn type_parameters(statement: Node<'_>) -> bool {
    let mut found = false;
    super::syntax::preorder(statement, |node| {
        found = found
            || match node.kind() {
                "function_definition" | "class_definition" => {
                    field(node, "type_parameters").is_some()
                }
                "type_alias_statement" => field(node, "left")
                    .is_some_and(|left| children(left).iter().any(|c| c.kind() == "generic_type")),
                _ => false,
            };
        !found
    });
    found
}
