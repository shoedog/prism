//! Zero-argument `super()` calls (#1087, #1185): which calls, and what becomes of their targets.
//!
//! `super().m(..)` in a method of the class `K` starts its lookup after `K`, so the calling method
//! and the other methods of the class node `K` are never targets. When the way up from `K` is
//! proved, the method of the base is the only one.

use super::bindings::{ancestors, children, Suite};
use super::class_methods::{builtin_descriptor, identity, ClassMethods};
use super::super_subclasses::Subclasses;
use super::super_targets::{found, Shape};
use super::{source_call, Module, Position, Universe};
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::resolution::{
    DropReason, ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee,
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SuperSite {
    /// The method that runs the call. The functions around a nested class list the call too.
    method: FunctionId,
    /// The byte span of the class node `K` around the method, in the method's file.
    class: (usize, usize),
    /// The method of the base and the leading formals the call binds itself.
    proof: Option<(FunctionId, usize)>,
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

/// What the calling method hands to a plain method as its first formal.
#[derive(Clone, Copy)]
enum Receiver {
    Instance,
    Class,
    Unknown,
}

fn receiver(universe: &Universe<'_>, path: &str, anchor: &Anchor<'_>) -> Receiver {
    let module = &universe.modules[path];
    let decorators: Vec<_> = decorators(module, anchor.method).collect();
    if decorators.contains(&Some("classmethod")) {
        let body = anchor.class.child_by_field_name("body");
        let builtin = body.is_some_and(|body| {
            let suite = Suite::read(body, module.file);
            builtin_descriptor(universe, path, &suite, "classmethod")
        });
        return match builtin && decorators.len() == 1 {
            true => Receiver::Class,
            false => Receiver::Unknown,
        };
    }
    if ["__new__", "__init_subclass__", "__class_getitem__"].contains(&anchor.name) {
        return Receiver::Class;
    }
    // Another decorator can hand the method anything; `self` says that it still gets an instance.
    match decorators.is_empty() || anchor.first == "self" {
        true => Receiver::Instance,
        false => Receiver::Unknown,
    }
}

fn skip(shape: Shape, receiver: Receiver) -> Option<usize> {
    match (shape, receiver) {
        (Shape::Class, _) => Some(1),
        (Shape::Static, _) => Some(0),
        (Shape::Plain, Receiver::Instance) => Some(1),
        (Shape::Plain, Receiver::Class) => Some(0),
        (Shape::Plain, Receiver::Unknown) => None,
    }
}

/// A call in the shape of the rule.
struct Anchor<'a> {
    /// The class `K` whose body holds the calling `def`.
    class: Node<'a>,
    /// The calling `def`, with its decorators.
    method: Node<'a>,
    name: &'a str,
    /// Its first positional parameter.
    first: &'a str,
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
    Some(Anchor {
        class,
        method,
        name,
        first,
    })
}

/// Not in the header of `function`: a default value or an annotation runs outside it.
fn call_is_in_body(function: Node<'_>, call: Node<'_>) -> bool {
    function.child_by_field_name("body").is_some_and(|body| {
        body.start_byte() <= call.start_byte() && call.end_byte() <= body.end_byte()
    })
}

/// A class of the module level, with or without conditions around it.
fn at_module_level(class: Node<'_>) -> bool {
    !ancestors(class).any(|node| {
        matches!(
            node.kind(),
            "function_definition" | "class_definition" | "lambda"
        )
    })
}

/// What one `(K, name)` gives, before the calling method is asked.
struct Proof {
    target: Option<(FunctionId, Shape)>,
    /// The files that can change it.
    dependencies: BTreeSet<String>,
}

pub(super) fn index<'a>(
    universe: &'a Universe<'a>,
    graph: &'a CallGraph,
    for_scope: bool,
    scope_routes: &mut ClassMethods,
) -> SuperCalls {
    let mut index = SuperCalls::default();
    let mut proofs = BTreeMap::new();
    let mut subclasses = None;
    for (caller, sites) in &graph.calls {
        let Some((&path, module)) = universe.modules.get_key_value(caller.file.as_str()) else {
            continue;
        };
        let scope = graph.python_local_names.get(&caller.file);
        let changes = universe.writes.tests.get(&caller.file);
        for site in sites {
            if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
                continue;
            }
            // The text comes from the source: a scoped skeleton has no qualifiers.
            let source = module.file.source.get(site.start_byte..);
            if !source.is_some_and(|source| source.starts_with("super")) {
                continue;
            }
            let Some((call, _)) = source_call(site, module.file) else {
                continue;
            };
            let Some(anchor) = at_call(universe, path, module, call) else {
                continue;
            };
            // An enclosing function can bind `super` as well.
            if !scope.is_some_and(|s| s.looks_up_module(call.start_byte(), "super")) {
                continue;
            }
            let Some(method) =
                crate::anon_owner::emitted_identity(module.file, &anchor.method, path)
            else {
                continue;
            };
            let name = site.callee_name.as_str();
            let proof = proofs
                .entry((path, anchor.class.start_byte(), name, changes.map(|_| path)))
                .or_insert_with(|| {
                    let mut dependencies = BTreeSet::new();
                    let mut target = None;
                    if name != "__class__" && at_module_level(anchor.class) {
                        let found = found(
                            universe,
                            path,
                            anchor.class,
                            name,
                            changes,
                            &mut dependencies,
                        );
                        let subclasses =
                            subclasses.get_or_insert_with(|| Subclasses::new(universe));
                        let way = match &found {
                            Some(found) => found.way.clone(),
                            None => vec![(path, anchor.class.start_byte())],
                        };
                        // Asked without a method as well: an edit to a subclass can prove one.
                        let disagrees = subclasses.may_disagree(&way, name, &mut dependencies);
                        target = found
                            .filter(|_| !disagrees)
                            .map(|found| (found.target, found.shape));
                    }
                    Proof {
                        target,
                        dependencies,
                    }
                });
            let proved = proof.target.as_ref().and_then(|(target, shape)| {
                let skip = skip(*shape, receiver(universe, path, &anchor))?;
                Some((target.clone(), skip))
            });
            if for_scope {
                let target = proved
                    .as_ref()
                    .map_or(&caller.file, |(target, _)| &target.file);
                scope_routes.insert_scope(&caller.file, target, proof.dependencies.iter());
            }
            // A target outside the files of a scoped build stays out.
            let proved = proved.filter(|(target, _)| {
                graph
                    .functions
                    .get(name)
                    .is_some_and(|ids| ids.contains(target))
            });
            index.sites.entry(caller.file.clone()).or_default().insert(
                (site.start_byte, site.end_byte),
                SuperSite {
                    method,
                    class: (anchor.class.start_byte(), anchor.class.end_byte()),
                    proof: proved,
                },
            );
        }
    }
    index
}

impl CallGraph {
    /// The last Python step of a full resolution: the method of the base is the only candidate,
    /// or else the own class goes from them.
    pub(crate) fn admit_python_super_call<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let Some(call) = self.python_constructors.super_calls.get(site) else {
            return outcome;
        };
        // A function around a nested class lists the call and does not run it.
        if let Some((target, _)) = call.proof.as_ref().filter(|_| site.caller == call.method) {
            return ResolutionOutcome::hit(vec![ResolvedCallee {
                target,
                confidence: ResolutionConfidence::Exact,
                kind: ResolutionKind::PythonSuperCall,
            }]);
        }
        // __class__ refers to the super object's own type, and an unproved __new__ may have
        // been replaced during class creation.
        if matches!(site.callee_name.as_str(), "__class__" | "__new__") {
            return ResolutionOutcome::dropped_with_telemetry(
                DropReason::UnknownName,
                outcome.telemetry,
            );
        }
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
        site: &CallSite,
        target: &FunctionId,
    ) -> Option<usize> {
        let call = self.python_constructors.super_calls.get(site)?;
        let (proved, skip) = call.proof.as_ref()?;
        (site.caller == call.method && proved == target).then_some(*skip)
    }

    pub(crate) fn python_super_offset_at(
        &self,
        caller: &(String, String, usize),
        span: Position,
        target: &(String, String, usize),
    ) -> Option<usize> {
        let call = self
            .python_constructors
            .super_calls
            .sites
            .get(&caller.0)?
            .get(&span)?;
        let (proved, skip) = call.proof.as_ref()?;
        (identity(&call.method, caller) && identity(proved, target)).then_some(*skip)
    }
}
