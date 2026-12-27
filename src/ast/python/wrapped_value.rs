//! Python tables of `ast::wrapped_value`.

use tree_sitter::Node;

use crate::ast::wrapped_value::{call_below, operands, Site, Tables, ValueFeedRole};
use crate::ast::ParsedFile;

pub(in crate::ast) const TABLES: Tables = Tables {
    site,
    slots,
    chain: Some(("attribute", "object", "attribute")),
    exact: false,
    functions: &["function_definition"],
    classes: &["class_definition"],
    nested_scopes: &[
        "lambda",
        "list_comprehension",
        "set_comprehension",
        "dictionary_comprehension",
        "generator_expression",
    ],
    nested_writes: &["named_expression"],
    line_comment: "#",
};

/// Builtins whose result holds nothing of what the argument holds (by spelling: a redefinition of
/// the name only loses the hop).
const NO_CONTENT: &[&str] = &[
    "len",
    "isinstance",
    "issubclass",
    "hasattr",
    "callable",
    "type",
    "id",
    "hash",
    "bool",
];

fn site<'a>(_: &ParsedFile, node: Node<'a>) -> Option<Site<'a>> {
    if node.kind() != "expression_statement" || node.named_child_count() != 1 {
        return None;
    }
    let assignment = node.named_child(0)?;
    if !matches!(assignment.kind(), "assignment" | "augmented_assignment") {
        return None;
    }
    // `a = b = v` nests the second assignment in `right`, which is no route kind.
    Some(Site {
        statement: node,
        target: assignment.child_by_field_name("left")?,
        value: assignment.child_by_field_name("right")?,
        write: None,
    })
}

fn slots<'a>(file: &ParsedFile, node: Node<'a>) -> Vec<(Node<'a>, Option<ValueFeedRole>)> {
    let operand = |child: Node<'a>| (child, Some(ValueFeedRole::Operand));
    let field = |name| node.child_by_field_name(name).into_iter();
    match node.kind() {
        "parenthesized_expression" | "await" => {
            let inner = operands(node);
            // One expression: a `yield` inside is no route kind of its own.
            if inner.len() == 1 {
                vec![(inner[0], None)]
            } else {
                Vec::new()
            }
        }
        "binary_operator" => field("left").chain(field("right")).map(operand).collect(),
        "boolean_operator" => field("right").map(operand).collect(),
        // Children in source order: the value, the test, the alternative.
        "conditional_expression" => match operands(node)[..] {
            [value, _, alternative] => vec![operand(value), operand(alternative)],
            _ => Vec::new(),
        },
        "concatenated_string" => operands(node).into_iter().map(operand).collect(),
        "string" => operands(node)
            .into_iter()
            .filter(|child| child.kind() == "interpolation")
            .filter_map(|child| child.child_by_field_name("expression"))
            .map(operand)
            .collect(),
        "call" => {
            let bare = node
                .child_by_field_name("function")
                .filter(|callee| callee.kind() == "identifier");
            if bare.is_some_and(|callee| NO_CONTENT.contains(&file.node_text(&callee))) {
                return Vec::new();
            }
            let receiver =
                field("function").filter_map(|callee| call_below(&TABLES, "call", callee));
            field("arguments")
                .filter(|arguments| arguments.kind() == "argument_list")
                .flat_map(operands)
                .flat_map(|argument| match argument.kind() {
                    "keyword_argument" => {
                        argument.child_by_field_name("value").into_iter().collect()
                    }
                    _ => condition_operands(argument),
                })
                .map(|argument| (argument, Some(ValueFeedRole::Argument)))
                .chain(receiver)
                .collect()
        }
        "attribute" => call_below(&TABLES, "call", node).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The operands of a condition on an attribute that is passed to a call, else the argument itself. A
/// query builder makes an object of `Row.id == wanted`, so the call takes in both sides, as it does
/// on one line. `is`, `in`, `and`, `or` and `not` cannot be overloaded that way.
fn condition_operands(argument: Node<'_>) -> Vec<Node<'_>> {
    let operator = |allowed: &[&str]| {
        let mut cursor = argument.walk();
        let mut tokens = argument.children(&mut cursor).filter(|c| !c.is_named());
        tokens.all(|token| allowed.contains(&token.kind()))
    };
    match argument.kind() {
        "comparison_operator" if operator(&["==", "!=", "<", "<=", ">", ">="]) => {
            let compared = operands(argument);
            // In `a <= x.b <= c` the last side may never be looked at.
            if compared.len() != 2 || !compared.iter().any(|side| side.kind() == "attribute") {
                return Vec::new();
            }
            compared
        }
        "parenthesized_expression" => operands(argument),
        "binary_operator" if operator(&["&", "|"]) => operands(argument),
        "unary_operator" if operator(&["~"]) => operands(argument),
        _ => return vec![argument],
    }
    .into_iter()
    .flat_map(condition_operands)
    .collect()
}
