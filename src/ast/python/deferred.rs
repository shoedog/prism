//! Python code that does not run where it stands (Refs #1126): a generator expression runs when it is
//! consumed, the value of a `type` alias when `A.__value__` is first read.
use super::hidden_readers::is_member_or_keyword;
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// Builtins that exhaust or drop their first argument before they return, and hand out at most its
/// elements; `max` and `min` only when it is the one positional argument, for they return one of several.
/// Replacing one at run time (`builtins.any = ..`, `globals()["any"] = ..`, `exec`) is out of model.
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
/// the first argument of a listed builtin, whose name nothing in the file can bind. An expression
/// around the call can still be deferred.
pub(crate) fn runs_on_the_spot(parsed: &ParsedFile, node: Node<'_>) -> bool {
    let consumer = || {
        let mut arguments = node.parent()?;
        let mut alone = true;
        if arguments.kind() == "argument_list" {
            let mut cursor = arguments.walk();
            let mut given = arguments
                .named_children(&mut cursor)
                .filter(|child| !child.is_extra());
            if given.next() != Some(node) {
                return None;
            }
            alone = given.all(|c| matches!(c.kind(), "keyword_argument" | "dictionary_splat"));
            arguments = arguments.parent()?;
        }
        let function = arguments
            .child_by_field_name("function")
            .filter(|function| arguments.kind() == "call" && function.kind() == "identifier")?;
        let name = parsed.node_text(&function);
        let compares = matches!(name, "max" | "min") && !alone;
        (CONSUMERS.contains(&name) && !compares).then_some(name)
    };
    consumer().is_some_and(|name| only_read(parsed, name))
}

/// Whether nothing in the file can bind `name`: each occurrence is a listed read (`is_read`), the member
/// of an attribute or the name of a keyword argument, and there is no star import. Fails closed: any
/// other position and a non-ASCII identifier (NFKC) count as bindings.
fn only_read(parsed: &ParsedFile, name: &str) -> bool {
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "wildcard_import" => return false,
            "identifier" => {
                let text = parsed.node_text(&node);
                if !text.is_ascii()
                    || (text == name && !is_read(node) && !is_member_or_keyword(node))
                {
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

/// Whether the identifier `node` is a callee, an argument, an operand, the object of a subscript, or a
/// name in the annotation of a parameter, a result or a variable (`frozenset[str]`), but no type
/// parameter or alias.
fn is_read(node: Node<'_>) -> bool {
    let is =
        |parent: Node<'_>, field: &str, child| parent.child_by_field_name(field) == Some(child);
    let mut top = node;
    while let Some(parent) = top.parent() {
        match parent.kind() {
            "type" | "generic_type" | "type_parameter" | "union_type" => top = parent,
            "argument_list" | "binary_operator" => return true,
            "call" => return is(parent, "function", top),
            "subscript" => return is(parent, "value", top),
            _ => return is(parent, "type", top) || is(parent, "return_type", top),
        }
    }
    false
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
