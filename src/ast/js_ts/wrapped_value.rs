//! JavaScript, TypeScript and TSX tables of `ast::wrapped_value`.
//!
//! Narrower than Python and Go: the only routes are parentheses, `await` and the arguments of an
//! ordinary call, the target and the read are names, and the tables are `exact`: an edge joins the
//! nodes with exactly the certified bytes, since one line can hold several nodes of a name here
//! (`g(x, ...x)`).

use tree_sitter::Node;

use crate::ast::wrapped_value::{operands, Site, Tables, ValueFeedRole};
use crate::ast::ParsedFile;

pub(in crate::ast) const TABLES: Tables = Tables {
    site,
    slots,
    chain: None,
    exact: true,
    functions: &[
        "function_declaration",
        "function_expression",
        "arrow_function",
        "method_definition",
        "generator_function_declaration",
        "generator_function",
    ],
    classes: &["class_body"],
    // `method_definition`: a method of an object literal is a function expression too.
    nested_scopes: &[
        "arrow_function",
        "function_expression",
        "generator_function",
        "method_definition",
        "class",
    ],
    nested_writes: &[
        "assignment_expression",
        "augmented_assignment_expression",
        "update_expression",
    ],
    line_comment: "//",
};

/// The one named child of `node`, line comments at its end left out: without a `;` the grammar ends
/// a statement after the comment that follows it. Any other comment in the statement is a child
/// that refuses it.
fn only_child<'a>(file: &ParsedFile, node: Node<'a>) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    let mut children = node.named_children(&mut cursor);
    let only = children.next()?;
    let mut cursor = node.walk();
    let last = node.children(&mut cursor).last()?;
    let line_comment =
        |child: &Node<'_>| child.kind() == "comment" && file.node_text(child).starts_with("//");
    let mut rest = children.peekable();
    let none = rest.peek().is_none();
    (none || (line_comment(&last) && rest.all(|child| line_comment(&child)))).then_some(only)
}

fn site<'a>(file: &ParsedFile, node: Node<'a>) -> Option<Site<'a>> {
    let child = only_child(file, node)?;
    let (target, value, write) = match (node.kind(), child.kind()) {
        ("lexical_declaration" | "variable_declaration", "variable_declarator") => (
            child.child_by_field_name("name")?,
            child.child_by_field_name("value")?,
            None,
        ),
        ("expression_statement", "assignment_expression") => (
            child.child_by_field_name("left")?,
            child.child_by_field_name("right")?,
            Some(child),
        ),
        _ => return None,
    };
    (target.kind() == "identifier").then_some(Site {
        statement: node,
        target,
        value,
        write,
    })
}

fn slots<'a>(_: &ParsedFile, node: Node<'a>) -> Vec<(Node<'a>, Option<ValueFeedRole>)> {
    let field = |name| node.child_by_field_name(name);
    match node.kind() {
        "parenthesized_expression" | "await_expression" => match operands(node)[..] {
            [inner] => vec![(inner, None)],
            _ => Vec::new(),
        },
        "call_expression" => {
            // A template as `arguments` is a tag, not a call of a list.
            let arguments = field("arguments").filter(|list| list.kind() == "arguments");
            let ordinary = !optional(node) && field("function").is_some_and(plain_callee);
            arguments
                .filter(|_| ordinary)
                .into_iter()
                .flat_map(operands)
                .map(|argument| (argument, Some(ValueFeedRole::Argument)))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Whether the node has an optional link of its own. The TypeScript grammar marks an optional call
/// with a bare `?.` token, the JavaScript grammar with an `optional_chain` node.
fn optional(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor);
    children.any(|child| matches!(child.kind(), "?." | "optional_chain"))
}

/// A name, or a chain of plain property names on a name, `this` or `super`, with no optional link.
fn plain_callee(callee: Node<'_>) -> bool {
    let mut at = callee;
    while at.kind() == "member_expression" {
        let plain = at
            .child_by_field_name("property")
            .is_some_and(|property| property.kind() == "property_identifier");
        match at.child_by_field_name("object") {
            Some(object) if plain && !optional(at) => at = object,
            _ => return false,
        }
    }
    matches!(at.kind(), "identifier" | "this" | "super")
}

#[cfg(test)]
#[path = "wrapped_value_tests.rs"]
mod wrapped_value_tests;
