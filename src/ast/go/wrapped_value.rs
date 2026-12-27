//! Go tables of `ast::wrapped_value`.

use tree_sitter::Node;

use crate::ast::wrapped_value::{call_below, operands, Site, Tables, ValueFeedRole};
use crate::ast::ParsedFile;

pub(in crate::ast) const TABLES: Tables = Tables {
    site,
    slots,
    chain: Some(("selector_expression", "operand", "field")),
    exact: false,
    functions: &["function_declaration", "method_declaration"],
    classes: &[],
    nested_scopes: &["func_literal"],
    nested_writes: &[],
    line_comment: "//",
};

/// Builtins whose result holds nothing of what the argument holds, or that take a type (by
/// spelling: a redefinition of the name only loses the hop).
const NO_CONTENT: &[&str] = &["len", "cap", "make", "new", "copy"];

/// Operators whose result is computed from both operands' values (not a truth value).
const ARITHMETIC: &[&str] = &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "&^"];

fn site<'a>(file: &ParsedFile, node: Node<'a>) -> Option<Site<'a>> {
    let only = |list: Option<Node<'a>>| match operands(list?)[..] {
        [only] => Some(only),
        _ => None,
    };
    let (target, value) = match node.kind() {
        "short_var_declaration" | "assignment_statement" => (
            only(node.child_by_field_name("left"))?,
            only(node.child_by_field_name("right"))?,
        ),
        // `var t = v` or `var t T = v`; a parenthesized group is another shape.
        "var_declaration" => {
            let spec = only(Some(node)).filter(|spec| spec.kind() == "var_spec")?;
            let mut cursor = spec.walk();
            let names: Vec<_> = spec.children_by_field_name("name", &mut cursor).collect();
            let [name] = names[..] else {
                return None;
            };
            (name, only(spec.child_by_field_name("value"))?)
        }
        _ => return None,
    };
    // Tree-sitter can read a Go statement on past a line break that ends it.
    let admitted = file.node_text(&target) != "_" && file.go_boundary_agreed();
    admitted.then_some(Site {
        statement: node,
        target,
        value,
        write: None,
    })
}

fn slots<'a>(file: &ParsedFile, node: Node<'a>) -> Vec<(Node<'a>, Option<ValueFeedRole>)> {
    let field = |name| node.child_by_field_name(name);
    match node.kind() {
        "parenthesized_expression" => match operands(node)[..] {
            [inner] => vec![(inner, None)],
            _ => Vec::new(),
        },
        "type_assertion_expression" => field("operand").map(|x| (x, None)).into_iter().collect(),
        "binary_expression"
            if field("operator").is_some_and(|op| ARITHMETIC.contains(&op.kind())) =>
        {
            [field("left"), field("right")]
                .into_iter()
                .flatten()
                .map(|side| (side, Some(ValueFeedRole::Operand)))
                .collect()
        }
        "call_expression" => {
            let no_content = field("function").is_some_and(|callee| match callee.kind() {
                "identifier" => NO_CONTENT.contains(&file.node_text(&callee)),
                "selector_expression" => callee
                    .child_by_field_name("operand")
                    .is_some_and(|package| file.node_text(&package) == "unsafe"),
                _ => false,
            });
            field("arguments")
                .filter(|list| !no_content && list.kind() == "argument_list")
                .into_iter()
                .flat_map(operands)
                .map(|argument| (argument, Some(ValueFeedRole::Argument)))
                .chain(field("function").and_then(|f| call_below(&TABLES, "call_expression", f)))
                .collect()
        }
        "selector_expression" => call_below(&TABLES, "call_expression", node)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}
