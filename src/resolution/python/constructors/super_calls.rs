//! Zero-argument `super()` calls (#1087, #1185): which calls, and what becomes of their targets.
//!
//! `super().m(..)` in a method of the class `K` starts its lookup after `K`, so the calling method
//! and the other methods of the class node `K` are never targets.

use super::bindings::{ancestors, children, Suite};
use super::{source_call, Module, Position, Universe};
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::resolution::{DropReason, ResolutionOutcome};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SuperSite {
    /// The method that runs the call. The functions around a nested class list the call too.
    method: FunctionId,
    /// The byte span of the class node `K` around the method, in the method's file.
    class: (usize, usize),
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct SuperCalls {
    sites: BTreeMap<String, BTreeMap<Position, SuperSite>>,
}

impl SuperCalls {
    fn get(&self, site: &CallSite) -> Option<&SuperSite> {
        if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
            return None;
        }
        self.sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
    }
}

/// A call in the shape of the rule.
struct Anchor<'a> {
    /// The class `K` whose body holds the calling `def`.
    class: Node<'a>,
    /// The calling `def`, with its decorators.
    method: Node<'a>,
}

/// The called object's source is `super()`: a call of the name `super` without arguments.
fn is_bare_super(module: &Module<'_>, object: Node<'_>) -> bool {
    object.kind() == "call"
        && object.child_by_field_name("function").is_some_and(|name| {
            name.kind() == "identifier" && module.file.node_text(&name) == "super"
        })
        && object
            .child_by_field_name("arguments")
            .is_some_and(|args| args.kind() == "argument_list" && children(args).next().is_none())
}

/// The name of the first positional parameter, which zero-argument `super()` reads.
fn first_positional<'a>(module: &Module<'a>, function: Node<'a>) -> Option<&'a str> {
    let parameters = function.child_by_field_name("parameters")?;
    let first = children(parameters).next()?;
    let name = match first.kind() {
        "identifier" => first,
        "default_parameter" | "typed_default_parameter" => first.child_by_field_name("name")?,
        "typed_parameter" => first.named_child(0)?,
        _ => return None,
    };
    (name.kind() == "identifier").then(|| module.file.node_text(&name))
}

/// The names of the decorators of `method` that are plain identifiers, `None` for any other.
fn decorators<'a>(
    module: &Module<'a>,
    method: Node<'a>,
) -> impl Iterator<Item = Option<&'a str>> + 'a {
    let file = module.file;
    children(method)
        .filter(|node| node.kind() == "decorator")
        .map(move |decorator| {
            children(decorator)
                .next()
                .filter(|name| name.kind() == "identifier")
                .map(|name| file.node_text(&name))
        })
}

/// Which call: the innermost function around it is a `def` standing directly in a class body, its
/// first positional parameter is what `super()` reads, and neither the class body nor the module
/// binds `super`.
fn at_call<'a>(
    universe: &Universe<'a>,
    path: &str,
    module: &Module<'a>,
    call: Node<'a>,
) -> Option<Anchor<'a>> {
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "attribute" || !is_bare_super(module, callee.child_by_field_name("object")?)
    {
        return None;
    }
    let function = ancestors(call).find(|node| {
        matches!(
            node.kind(),
            "function_definition"
                | "lambda"
                | "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression"
        )
    })?;
    if function.kind() != "function_definition"
        || !call_is_in_body(function, call)
        || module.globals.contains("super")
        || module.suite.names.contains_key("super")
        || module.suite.damaged("super")
        || universe.writes.import_rebound(path, "super")
    {
        return None;
    }
    let method = function
        .parent()
        .filter(|parent| parent.kind() == "decorated_definition")
        .unwrap_or(function);
    let body = method.parent().filter(|parent| parent.kind() == "block")?;
    let class = body
        .parent()
        .filter(|parent| parent.kind() == "class_definition" && !parent.has_error())?;
    let first = first_positional(module, function)?;
    let name = module
        .file
        .node_text(&function.child_by_field_name("name")?);
    if name != "__new__" && decorators(module, method).any(|d| d == Some("staticmethod")) {
        return None;
    }
    let locals = Suite::read(function.child_by_field_name("body")?, module.file);
    let parameters = function.child_by_field_name("parameters")?;
    let shadowed = children(parameters)
        .skip(1)
        .any(|parameter| module.file.node_text(&parameter).trim_start_matches('*') == "super");
    let slots = Suite::read(class.child_by_field_name("body")?, module.file);
    if shadowed
        || [first, "super"]
            .iter()
            .any(|name| locals.names.contains_key(name) || locals.damaged(name))
        || slots.names.contains_key("super")
        || slots.damaged("super")
    {
        return None;
    }
    Some(Anchor { class, method })
}

/// Not in the header of `function`: a default value or an annotation runs outside it.
fn call_is_in_body(function: Node<'_>, call: Node<'_>) -> bool {
    function.child_by_field_name("body").is_some_and(|body| {
        body.start_byte() <= call.start_byte() && call.end_byte() <= body.end_byte()
    })
}

pub(super) fn index<'a>(universe: &'a Universe<'a>, graph: &CallGraph) -> SuperCalls {
    let mut index = SuperCalls::default();
    for (caller, sites) in &graph.calls {
        let Some(module) = universe.modules.get(caller.file.as_str()) else {
            continue;
        };
        let scope = graph.python_local_names.get(&caller.file);
        for site in sites {
            if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
                continue;
            }
            // The text comes from the source: a scoped skeleton has no qualifiers.
            let Some((call, expression)) = source_call(site, module.file) else {
                continue;
            };
            if !expression.starts_with("super") {
                continue;
            }
            let Some(anchor) = at_call(universe, &caller.file, module, call) else {
                continue;
            };
            // An enclosing function can bind `super` as well.
            if !scope.is_some_and(|s| s.looks_up_module(call.start_byte(), "super")) {
                continue;
            }
            let Some(method) =
                crate::anon_owner::emitted_identity(module.file, &anchor.method, &caller.file)
            else {
                continue;
            };
            index.sites.entry(caller.file.clone()).or_default().insert(
                (site.start_byte, site.end_byte),
                SuperSite {
                    method,
                    class: (anchor.class.start_byte(), anchor.class.end_byte()),
                },
            );
        }
    }
    index
}

impl CallGraph {
    /// The last Python step of a full resolution: the own class goes from the candidates.
    pub(crate) fn admit_python_super_call<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let Some(call) = self.python_constructors.super_calls.get(site) else {
            return outcome;
        };
        if outcome.resolved.is_empty() {
            return outcome;
        }
        outcome.resolved.retain(|callee| {
            let target = callee.target;
            let own_class = target.file == call.method.file
                && self.method_class_span.get(target) == Some(&call.class)
                && !self.method_class_span_ambiguous.contains(target);
            target != &call.method && !own_class
        });
        if outcome.resolved.is_empty() {
            outcome.drop = Some(DropReason::UnknownName);
        }
        outcome
    }

    pub(crate) fn python_super_offset(
        &self,
        _site: &CallSite,
        _target: &FunctionId,
    ) -> Option<usize> {
        None
    }
}
