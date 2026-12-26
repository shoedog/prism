//! Initializer identity and the slot proof for a closed single-base chain.

use super::bindings::{ancestors, children, descendants, Suite, Value};
use super::mutations::Changes;
use super::{Module, Universe, INIT};
use crate::call_graph::FunctionId;
use crate::resolution::python::class_slots::{Object, SlotReader};
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Clone)]
pub(super) struct Initializer {
    pub(super) target: FunctionId,
    pub(super) dependencies: BTreeSet<String>,
}

pub(super) fn plain<'a>(
    module: &Module<'a>,
    class: Node<'a>,
    body: Node<'a>,
    slots: &Suite<'a>,
) -> Option<Node<'a>> {
    let init = slots.single(INIT)?;
    let Value::Function(function) = init.value else {
        return None;
    };
    if descendants(body).any(|node| {
        node.kind() == "global_statement"
            && ancestors(node)
                .find(|owner| matches!(owner.kind(), "function_definition" | "class_definition"))
                == Some(class)
            && children(node).any(|name| module.file.node_text(&name) == INIT)
    }) || init.statement != function
        || function.child(0).is_some_and(|n| n.kind() == "async")
        || descendants(function).any(|n| {
            n.kind() == "yield"
                && ancestors(n).find(|a| matches!(a.kind(), "function_definition" | "lambda"))
                    == Some(function)
        })
    {
        return None;
    }
    Some(function)
}

pub(super) fn closed_header(module: &Module<'_>, class: Node<'_>, metaclass: bool) -> bool {
    if module.file.tree.root_node().has_error()
        || children(class).any(|node| node.kind() == "type_parameter")
    {
        return false;
    }
    let Some(bases) = class.child_by_field_name("superclasses") else {
        return !metaclass;
    };
    let mut has_base = false;
    let mut has_meta = false;
    let closed = children(bases).all(|entry| match entry.kind() {
        "identifier" | "attribute" if !has_base => {
            has_base = true;
            true
        }
        "keyword_argument" if !metaclass && !has_meta => {
            has_meta = true;
            entry
                .child_by_field_name("name")
                .is_some_and(|name| module.file.node_text(&name) == "metaclass")
        }
        _ => false,
    });
    closed && (!metaclass || has_base)
}

pub(super) fn inherited(
    universe: &Universe<'_>,
    path: &str,
    name: &str,
    changes: Option<&Changes>,
) -> Option<Initializer> {
    if universe.listing_failed {
        return None;
    }
    let (chain, dependencies) =
        super::classes::method_lineage(universe, path, name, None, changes)?;
    for (path, class) in chain {
        let module = &universe.modules[path];
        let body = class.child_by_field_name("body")?;
        let suite = Suite::read(body, module.file);
        let slot = SlotReader {
            path,
            parsed: module.file,
            name: INIT,
            inherited: &|_| None,
            accessors: Default::default(),
        }
        .read(class);
        if slot.listed || slot.unread_slots || suite.damaged(INIT) {
            return None;
        }
        if slot.objects.is_empty() && slot.maybe_unbound && !suite.names.contains_key(INIT) {
            continue;
        }
        if slot.maybe_unbound || slot.objects.len() != 1 || !slot.objects.contains(&Object::Plain) {
            return None;
        }
        let function = plain(module, class, body, &suite)?;
        return Some(Initializer {
            target: crate::anon_owner::emitted_identity(module.file, &function, path)?,
            dependencies,
        });
    }
    None
}
