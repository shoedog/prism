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
//! imports, expression-statement calls of a name one of them bound earlier (the handoff is the
//! first of them), and expression-statement calls of any other callee that mention neither an
//! imported name nor any name the handoff's arguments read (the application's included). No
//! call holds a lambda, comprehension, walrus, `await` or `yield`. Code an other call runs can
//! rebind the imported name only through a `global` statement naming it (refused here), or patch
//! the member through a spelled chain the member-chain write scan sees; any other route is
//! runtime mutation, out of model. The caller also requires the module to hold no wildcard
//! import.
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
/// of that block's first call statement of an imported name, with every statement of the
/// block in the idiom.
pub(super) fn main_guard_idiom(file: &ParsedFile, binding: Node<'_>, read: Node<'_>) -> bool {
    let Some(block) = binding.parent().filter(|block| main_guard(file, *block)) else {
        return false;
    };
    let Some(statement) = call_statement(read).filter(|s| s.parent() == Some(block)) else {
        return false;
    };
    // Every name the block imports and every name the handoff's arguments read.
    let mut guarded: BTreeSet<String> = children(block)
        .into_iter()
        .filter_map(|child| import_form(file, child).map(|(name, _)| name))
        .collect();
    if block
        .parent()
        .and_then(|guard| guard.parent())
        .is_some_and(|module| global_names(file, module, &guarded))
    {
        return false;
    }
    guarded.extend(names(file, call_arguments(statement)));
    let mut bound = BTreeMap::new();
    let mut called = false;
    for child in children(block) {
        if let Some((name, kind)) = import_form(file, child) {
            bound.insert(name, kind);
        } else if terminal_call(file, child, &bound) && (called || child == statement) {
            called = true;
        } else if !other_call(file, child, &guarded) {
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

/// An expression statement calling a callee that, like its arguments, mentions none of the
/// `guarded` names and holds no deferred or suspending form.
fn other_call(file: &ParsedFile, statement: Node<'_>, guarded: &BTreeSet<String>) -> bool {
    let [call] = children(statement)[..] else {
        return false;
    };
    statement.kind() == "expression_statement"
        && call.kind() == "call"
        && !deferred(call)
        && names(file, Some(call)).is_disjoint(guarded)
}

/// A lambda, comprehension, walrus, `await` or `yield` anywhere in a call.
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
/// spelling (`__x`) that can mangle to one (`_C__x`): code an other call runs can rebind the
/// name through a binding construct the census does not classify (a starred `with` target).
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

/// The identifier spellings under `node`.
fn names(file: &ParsedFile, node: Option<Node<'_>>) -> BTreeSet<String> {
    node.map(walk)
        .unwrap_or_default()
        .into_iter()
        .filter(|node| node.kind() == "identifier")
        .map(|node| normalized(file.node_text(&node)).into_owned())
        .collect()
}

/// The argument list of an expression statement's call.
fn call_arguments(statement: Node<'_>) -> Option<Node<'_>> {
    children(statement)
        .first()?
        .child_by_field_name("arguments")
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
