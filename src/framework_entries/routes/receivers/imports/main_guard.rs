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
//! no lambda, comprehension, walrus, `await` or `yield` in it. Its first positional argument
//! is the application's plain name and every other argument is one of the closed shapes of
//! [`Arguments`], so no argument runs in-repo code before Uvicorn receives the app. Between the
//! import and the call's lookup only external `uvicorn` imports run, so no in-repo code can
//! rebind the name or patch the member. The module must hold no `global` statement naming an imported name, nor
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

/// What the handoff's arguments need proved beyond their syntax, which the caller decides
/// with the binding census. Every argument but the first is one of:
///
/// - a literal: a number, a string without interpolation, `True`, `False`, `None`;
/// - a plain name other than the application's and the block's imported names, or an
///   attribute chain of plain names rooted at such a name (`settings.port`);
/// - an environment read `os.getenv(<literal>[, <literal>])`, `os.environ.get(<literal>[,
///   <literal>])` or `os.environ[<literal>]`, each optionally wrapped once in `int(..)`,
///   `str(..)` or `float(..)` with that read as its one argument.
///
/// `*args`, `**kwargs` and every other expression refuse.
#[derive(Default)]
pub(super) struct Arguments<'t> {
    /// Per environment read: the expression that must be the `os` module's member (`os.getenv`
    /// or `os.environ`), that member's name, and the member chain no write may touch.
    pub(super) environment: Vec<(Node<'t>, &'static str, Node<'t>)>,
    /// The `int`, `str` and `float` wrapper names, which must keep their builtin meaning.
    pub(super) wrappers: Vec<Node<'t>>,
}

/// The handoff's arguments when `binding` is an import of the idiom's guard block and `read`
/// is the callee root of that block's one call statement, with every other statement of the
/// block an idiom import and the call's arguments of the closed shapes.
pub(super) fn main_guard_idiom<'t>(
    file: &ParsedFile,
    binding: Node<'t>,
    read: Node<'t>,
) -> Option<Arguments<'t>> {
    let block = binding.parent().filter(|block| main_guard(file, *block))?;
    let statement = call_statement(read).filter(|s| s.parent() == Some(block))?;
    let mut bound = BTreeMap::new();
    let mut called = None;
    for child in children(block) {
        if let Some((name, kind)) = import_form(file, child) {
            bound.insert(name, kind);
        } else if child == statement && terminal_call(file, child, &bound) {
            called = Some(child);
        } else {
            return None;
        }
    }
    import_form(file, binding)?;
    let call = children(called?).into_iter().next()?;
    let names: BTreeSet<String> = bound.keys().cloned().collect();
    let arguments = handoff_arguments(file, call, &names)?;
    let mut directed = names;
    directed.extend(
        arguments
            .wrappers
            .iter()
            .map(|wrapper| normalized(file.node_text(wrapper)).into_owned()),
    );
    let module = block.parent().and_then(|guard| guard.parent())?;
    (!global_names(file, module, &directed)).then_some(arguments)
}

/// The closed argument shapes of [`Arguments`], with `names` the block's imported names.
fn handoff_arguments<'t>(
    file: &ParsedFile,
    call: Node<'t>,
    names: &BTreeSet<String>,
) -> Option<Arguments<'t>> {
    let list = call
        .child_by_field_name("arguments")
        .filter(|list| list.kind() == "argument_list" && !list.has_error())?;
    let arguments = children(list);
    let (app, rest) = arguments.split_first()?;
    if app.kind() != "identifier" {
        return None;
    }
    let mut excluded = names.clone();
    excluded.insert(normalized(file.node_text(app)).into_owned());
    let mut needs = Arguments::default();
    for argument in rest {
        let value = if argument.kind() == "keyword_argument" {
            argument.child_by_field_name("value")?
        } else {
            *argument
        };
        if !(literal(value) || plain_chain(file, value, &excluded)) {
            wrapped_environment(file, value, &mut needs)?;
        }
    }
    Some(needs)
}

/// A number, a string without interpolation, `True`, `False` or `None`.
fn literal(node: Node<'_>) -> bool {
    match node.kind() {
        "integer" | "float" | "true" | "false" | "none" => true,
        "string" => !walk(node)
            .into_iter()
            .any(|part| part.kind() == "interpolation"),
        _ => false,
    }
}

/// A plain name outside `excluded`, or an attribute chain of plain names rooted at one.
fn plain_chain(file: &ParsedFile, node: Node<'_>, excluded: &BTreeSet<String>) -> bool {
    match node.kind() {
        "identifier" => !excluded.contains(normalized(file.node_text(&node)).as_ref()),
        "attribute" => attribute(node).is_some_and(|(object, member)| {
            member.kind() == "identifier" && plain_chain(file, object, excluded)
        }),
        _ => false,
    }
}

/// An environment read, optionally wrapped once in `int`, `str` or `float`.
fn wrapped_environment<'t>(
    file: &ParsedFile,
    node: Node<'t>,
    needs: &mut Arguments<'t>,
) -> Option<()> {
    if let Some(callee) = node.child_by_field_name("function").filter(|callee| {
        callee.kind() == "identifier"
            && matches!(
                normalized(file.node_text(callee)).as_ref(),
                "int" | "str" | "float"
            )
    }) {
        let [read] = call_arguments(node)?[..] else {
            return None;
        };
        needs.wrappers.push(callee);
        return environment(file, read, needs);
    }
    environment(file, node, needs)
}

/// `os.getenv(<literal>[, <literal>])`, `os.environ.get(<literal>[, <literal>])` or
/// `os.environ[<literal>]`, spelled with a plain `os`.
fn environment<'t>(file: &ParsedFile, node: Node<'t>, needs: &mut Arguments<'t>) -> Option<()> {
    let text = |node: Node<'_>| normalized(file.node_text(&node)).into_owned();
    // `os.<member>` with a plain `os`: the attribute node.
    let member = |node: Node<'t>, name: &str| {
        attribute(node).is_some_and(|(object, member)| {
            object.kind() == "identifier" && text(object) == "os" && text(member) == name
        })
    };
    match node.kind() {
        "call" => {
            let callee = node.child_by_field_name("function")?;
            let arguments = call_arguments(node)?;
            if !(1..=2).contains(&arguments.len())
                || !arguments.iter().all(|argument| literal(*argument))
            {
                return None;
            }
            if callee.kind() == "attribute" && member(callee, "getenv") {
                needs.environment.push((callee, "getenv", callee));
                return Some(());
            }
            let (object, get) = attribute(callee).filter(|_| callee.kind() == "attribute")?;
            (object.kind() == "attribute" && member(object, "environ") && text(get) == "get")
                .then(|| needs.environment.push((object, "environ", callee)))
        }
        "subscript" => {
            let value = node.child_by_field_name("value")?;
            let keys: Vec<_> = node
                .children_by_field_name("subscript", &mut node.walk())
                .collect();
            let [key] = keys[..] else {
                return None;
            };
            (value.kind() == "attribute" && member(value, "environ") && literal(key))
                .then(|| needs.environment.push((value, "environ", value)))
        }
        _ => None,
    }
}

/// A call's argument nodes, or `None` for a damaged or generator argument list.
fn call_arguments(call: Node<'_>) -> Option<Vec<Node<'_>>> {
    call.child_by_field_name("arguments")
        .filter(|list| list.kind() == "argument_list" && !list.has_error())
        .map(children)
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
