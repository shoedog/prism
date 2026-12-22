//! The main-guard terminal idiom, the one block-local import shape the terminal exemption
//! admits beside main's direct module and function-body imports:
//!
//! ```python
//! if __name__ == "__main__":
//!     import uvicorn            # or `import uvicorn as x`, `from uvicorn import run [as x]`
//!     uvicorn.run(app, ...)     # or `x.run(...)`, `run(...)`, `x(...)`
//! ```
//!
//! The guard is a module statement whose test is exactly `__name__ == "__main__"` (either
//! operand order, one plain single- or double-quoted string). Its block holds only those
//! imports and expression-statement calls of a name one of them bound earlier, no argument
//! holds a lambda, comprehension or walrus, and the certified call is the block's first call:
//! between the import and the call's lookup only external `uvicorn` imports run, so no
//! in-repo code can rebind the name or patch the member. The caller still requires the
//! module to hold no wildcard import, the name's census and the member-chain write scan.
use super::{attribute, children, normalized, ParsedFile};
use crate::framework_entries::routes::python::walk;
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// `import uvicorn [as x]`: the call reads `x.run`.
    Module,
    /// `from uvicorn import run [as x]`: the call reads `x`.
    Run,
}

/// True when `binding` is an import of the idiom's guard block and `read` is the callee root
/// of that block's first call statement, with every statement of the block in the idiom.
pub(super) fn main_guard_idiom(file: &ParsedFile, binding: Node<'_>, read: Node<'_>) -> bool {
    let Some(block) = binding.parent().filter(|block| main_guard(file, *block)) else {
        return false;
    };
    let Some(statement) = call_statement(read).filter(|s| s.parent() == Some(block)) else {
        return false;
    };
    let mut bound = BTreeMap::new();
    let mut called = false;
    for child in children(block) {
        if let Some((name, kind)) = import_form(file, child) {
            bound.insert(name, kind);
        } else if terminal_call(file, child, &bound) && (called || child == statement) {
            called = true;
        } else {
            return false;
        }
    }
    called && import_form(file, binding).is_some()
}

/// A wildcard import anywhere in the module (`from x import *`).
pub(super) fn module_wildcard(nodes: &[Node<'_>]) -> bool {
    nodes.iter().any(|node| node.kind() == "wildcard_import")
}

/// The consequence block of a module-level `if __name__ == "__main__":`.
fn main_guard(file: &ParsedFile, block: Node<'_>) -> bool {
    block.kind() == "block"
        && block.parent().is_some_and(|guard| {
            guard.kind() == "if_statement"
                && guard.child_by_field_name("consequence") == Some(block)
                && guard
                    .parent()
                    .is_some_and(|module| module.kind() == "module")
                && guard
                    .child_by_field_name("condition")
                    .is_some_and(|test| main_test(file, test))
        })
}

fn main_test(file: &ParsedFile, test: Node<'_>) -> bool {
    let parts: Vec<_> = (0..test.child_count())
        .filter_map(|index| test.child(index))
        .collect();
    let [left, operator, right] = parts[..] else {
        return false;
    };
    let name = |node: Node<'_>| node.kind() == "identifier" && file.node_text(&node) == "__name__";
    let main = |node: Node<'_>| {
        node.kind() == "string" && matches!(file.node_text(&node), "'__main__'" | "\"__main__\"")
    };
    test.kind() == "comparison_operator"
        && operator.kind() == "=="
        && ((name(left) && main(right)) || (main(left) && name(right)))
}

/// The name an idiom import binds and what it binds it to.
fn import_form(file: &ParsedFile, statement: Node<'_>) -> Option<(String, Bound)> {
    let text = |node: Node<'_>| normalized(file.node_text(&node)).into_owned();
    // `x` or `x as y` with `x` spelled `expected`: the bound name.
    let single = |names: Vec<Node<'_>>, expected: &str| -> Option<String> {
        let [name] = names[..] else {
            return None;
        };
        let (imported, alias) = if name.kind() == "aliased_import" {
            (
                name.child_by_field_name("name")?,
                name.child_by_field_name("alias")?,
            )
        } else {
            (name, name)
        };
        (imported.kind() == "dotted_name" && text(imported) == expected).then(|| text(alias))
    };
    match statement.kind() {
        "import_statement" => single(children(statement), "uvicorn").map(|n| (n, Bound::Module)),
        "import_from_statement" => {
            let module = statement.child_by_field_name("module_name")?;
            if module.kind() != "dotted_name" || text(module) != "uvicorn" {
                return None;
            }
            let names = statement
                .children_by_field_name("name", &mut statement.walk())
                .collect();
            single(names, "run").map(|n| (n, Bound::Run))
        }
        _ => None,
    }
}

/// An expression statement calling a bound name (`x.run(..)` of a module, `x(..)` of `run`)
/// with no lambda, comprehension or walrus in its arguments.
fn terminal_call(file: &ParsedFile, statement: Node<'_>, bound: &BTreeMap<String, Bound>) -> bool {
    let text = |node: Node<'_>| normalized(file.node_text(&node)).into_owned();
    let [call] = children(statement)[..] else {
        return false;
    };
    if statement.kind() != "expression_statement" || call.kind() != "call" {
        return false;
    }
    let callee = call.child_by_field_name("function");
    let named = match callee.map(|callee| (callee.kind(), callee)) {
        Some(("identifier", callee)) => bound.get(&text(callee)) == Some(&Bound::Run),
        Some(("attribute", callee)) => attribute(callee).is_some_and(|(object, member)| {
            object.kind() == "identifier"
                && bound.get(&text(object)) == Some(&Bound::Module)
                && text(member) == "run"
        }),
        _ => false,
    };
    named
        && call
            .child_by_field_name("arguments")
            .is_some_and(|arguments| {
                !walk(arguments).into_iter().any(|node| {
                    matches!(
                        node.kind(),
                        "lambda"
                            | "list_comprehension"
                            | "set_comprehension"
                            | "dictionary_comprehension"
                            | "generator_expression"
                            | "named_expression"
                    )
                })
            })
}

/// The expression statement whose call's callee is `read` or `read.<member>`.
fn call_statement(read: Node<'_>) -> Option<Node<'_>> {
    let callee = read
        .parent()
        .filter(|parent| {
            parent.kind() == "attribute" && parent.child_by_field_name("object") == Some(read)
        })
        .unwrap_or(read);
    let call = callee.parent().filter(|call| {
        call.kind() == "call" && call.child_by_field_name("function") == Some(callee)
    })?;
    call.parent()
        .filter(|statement| statement.kind() == "expression_statement")
}
