//! Python code that does not run where it stands (Refs #1126): a generator expression runs when it is
//! consumed, the value of a `type` alias when `A.__value__` is first read.
use super::hidden_readers::is_member_or_keyword;
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// Builtins that exhaust or drop their first argument before they return, and hand out at most its
/// elements.
const CONSUMERS: [&str; 11] = [
    "all",
    "any",
    "dict",
    "frozenset",
    "list",
    "max",
    "min",
    "set",
    "sorted",
    "sum",
    "tuple",
];

/// Whether the `generator_expression` `node` has run, or never will, once its statement is done: it is
/// the first argument of a listed builtin, whose name the file uses only as a callee. An expression
/// around the call can still be deferred.
pub(crate) fn runs_on_the_spot(parsed: &ParsedFile, node: Node<'_>) -> bool {
    let consumer = || {
        let mut arguments = node.parent()?;
        if arguments.kind() == "argument_list" {
            let mut cursor = arguments.walk();
            let first = arguments
                .named_children(&mut cursor)
                .find(|child| child.kind() != "comment");
            if first != Some(node) {
                return None;
            }
            arguments = arguments.parent()?;
        }
        let function = arguments
            .child_by_field_name("function")
            .filter(|function| arguments.kind() == "call" && function.kind() == "identifier")?;
        let name = parsed.node_text(&function);
        CONSUMERS.contains(&name).then_some(name)
    };
    consumer().is_some_and(|name| only_called(parsed, name))
}

/// Whether nothing in the file can bind `name`: each occurrence is a callee, the member of an attribute
/// or the name of a keyword argument, and there is no star import. Fails closed: a read of the name as
/// a value (`map(any, xs)`) and a non-ASCII identifier (NFKC) count as bindings.
fn only_called(parsed: &ParsedFile, name: &str) -> bool {
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "wildcard_import" => return false,
            "identifier" => {
                let text = parsed.node_text(&node);
                let callee = || {
                    node.parent().is_some_and(|parent| {
                        parent.kind() == "call"
                            && parent.child_by_field_name("function") == Some(node)
                    })
                };
                if !text.is_ascii() || (text == name && !callee() && !is_member_or_keyword(node)) {
                    return false;
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    true
}

/// The name a `type_alias_statement` binds. `type(x).a = v` and `type[x] = v` parse as this statement
/// too: they bind no name and run where they stand.
pub(crate) fn type_alias_name(statement: Node<'_>) -> Option<Node<'_>> {
    let mut name = statement.child_by_field_name("left")?;
    while name.kind() != "identifier" {
        if !matches!(name.kind(), "type" | "generic_type" | "subscript") {
            return None;
        }
        name = name.named_child(0)?;
    }
    Some(name)
}
