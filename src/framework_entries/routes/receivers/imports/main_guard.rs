//! The main-guard terminal idiom, the one block-local import shape the terminal exemption
//! admits beside main's direct module and function-body imports:
//!
//! ```python
//! if __name__ == "__main__":
//!     import uvicorn            # or `import uvicorn as x`, `from uvicorn import run [as x]`
//!     uvicorn.run(app, ...)     # or `x.run(...)`, `run(...)`, `x(...)`
//! ```
//!
//! The guard is a module statement whose test is exactly `__name__ == "__main__"`: either
//! operand order, one plain single- or double-quoted string and nothing else among the test's
//! tokens (a backslash line continuation inside it refuses). Its block holds only those imports
//! and one expression statement, the handoff: a call of a name one of them bound earlier, with
//! no lambda, comprehension, walrus, `await` or `yield` in it. Between the import and the
//! call's lookup only external `uvicorn` imports run, so no in-repo code can rebind the name or
//! patch the member. The module must hold no `global` statement naming an imported name, nor
//! one naming a class-private spelling `__x` when an imported name starts with `_` and ends
//! with `__x`, in whatever scope the statement stands (a module-level function included). The
//! caller also requires the module to hold no wildcard import, the name's census and the
//! member-chain write scan.
use super::{attribute, children, normalized, private_name, ParsedFile};
use crate::framework_entries::routes::python::walk;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// `import uvicorn [as x]`: the call reads `x.run`.
    Module,
    /// `from uvicorn import run [as x]`: the call reads `x`.
    Run,
}

/// True when `binding` is an import of the idiom's guard block and `read` is the callee root
/// of that block's one call statement, with every other statement of the block an idiom import.
pub(super) fn main_guard_idiom(file: &ParsedFile, binding: Node<'_>, read: Node<'_>) -> bool {
    let Some(block) = binding.parent().filter(|block| main_guard(file, *block)) else {
        return false;
    };
    let Some(statement) = call_statement(read).filter(|s| s.parent() == Some(block)) else {
        return false;
    };
    let imported: BTreeSet<String> = children(block)
        .into_iter()
        .filter_map(|child| import_form(file, child).map(|(name, _)| name))
        .collect();
    if block
        .parent()
        .and_then(|guard| guard.parent())
        .is_some_and(|module| global_names(file, module, &imported))
    {
        return false;
    }
    let mut bound = BTreeMap::new();
    let mut called = false;
    for child in children(block) {
        if let Some((name, kind)) = import_form(file, child) {
            bound.insert(name, kind);
        } else if child == statement && terminal_call(file, child, &bound) {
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
/// with no deferred or suspending form in it.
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
    named && !deferred(call)
}

/// A lambda, comprehension, walrus, `await` or `yield` anywhere in the handoff call.
fn deferred(call: Node<'_>) -> bool {
    walk(call).into_iter().any(|node| {
        matches!(
            node.kind(),
            "lambda"
                | "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression"
                | "named_expression"
                | "await"
                | "yield"
        )
    })
}

/// A `global` statement anywhere in the module naming an imported name, or a class-private
/// spelling `__x` when an imported name starts with `_` and ends with `__x` (it can mangle to
/// `_C__x`), whatever scope the statement stands in: conservative, since the census does not
/// classify every binding construct under `global` (a starred `with` target).
fn global_names(file: &ParsedFile, module: Node<'_>, imported: &BTreeSet<String>) -> bool {
    walk(module)
        .into_iter()
        .filter(|node| node.kind() == "global_statement")
        .flat_map(children)
        .any(|name| {
            let name = normalized(file.node_text(&name));
            imported.contains(name.as_ref())
                || (private_name(&name)
                    && imported
                        .iter()
                        .any(|bound| bound.starts_with('_') && bound.ends_with(name.as_ref())))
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
