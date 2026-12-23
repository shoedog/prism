//! The member tag of the framed walk (slice K1). A subscript store `d["a"] = v` taints the whole
//! container in the graph (`Def(d[]) -> Use(d)`), so every read of the object, in any callee it
//! is handed to, is reached whatever key it names. The tag remembers which top-level literal keys
//! can hold the taint and refuses the hop into a read of other keys only.
//!
//! The tag is a set of literal keys, or none (the whole value; nothing is ever cut without one).
//! It is introduced at a store under a plain string literal, kept only over the closed list of
//! hops on which the node still denotes the same object (the store's edge, a same-name def-use
//! edge, a binding of the bare object to a plain formal), and dropped everywhere else. On the
//! way to a Use every write that can run between the Def and the Use counts: a store of a value
//! that may derive from the object adds its key, and whatever cannot be read off (a dynamic key,
//! a mutator, an alias, a callee that writes or keeps its formal, a nested writer) drops the tag.
//!
//! The hop is cut when every occurrence of the name on the Use's line (its node stands for all of
//! them) is a store target, a read of the keys, or a read under a literal key outside the set
//! that no store of the function may have written since.
//!
//! Contracts: an external callee moves no taint between members of an argument (a note is
//! written once per process when a cut relied on it); a subscript is a storage slot; writes
//! through heap aliases and closures created elsewhere are out of model.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::formals::formals;
use super::member_facts::{
    arguments, binds_locally, facts, stored_key, Event, Fact, Read, Span, KEEPS, PURE,
};
use super::python_binding::{decorators, python_class};
use super::syntax::{call_at, children, owned_by, receiver, selector, span, txt, OwnerId};
use crate::access_path::ARRAY_FIELD;
use crate::ast::ParsedFile;
use crate::call_graph::{FunctionId, ModuleBindingKind};
use crate::cpg::{CodePropertyGraph, CpgNode, SameLineOrderView, VarAccess};
use crate::languages::Language;

/// The literal top-level keys that can hold the taint.
pub(in crate::cpg) type Keys = BTreeSet<String>;

/// What a hop does with the tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::cpg) enum MemberStep {
    /// The Use reads other members only. `external`: the claim relies on an external callee.
    Cut { external: bool },
    /// The tag the target holds (`None`: the whole value).
    Next(Option<Keys>),
}

const WHOLE: MemberStep = MemberStep::Next(None);
/// Calls followed below the one in the function that reads the member.
const CALLEE_DEPTH: usize = 2;
/// A tag over more keys than this is dropped.
const MAX_KEYS: usize = 8;

/// What a callee does with the object bound to one formal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Effect {
    ReadOnly,
    /// Read-only under the external-callee contract.
    External,
    /// It returns the object, so the call's value is an alias of it.
    Returns,
    Writes,
}

/// Facts and verdicts of one walk entry, shared by its roots.
#[derive(Debug, Default)]
pub(in crate::cpg) struct MemberCache {
    facts: BTreeMap<(OwnerId, String), Rc<Vec<Fact>>>,
    steps: BTreeMap<(NodeIndex, NodeIndex, Keys), MemberStep>,
    effects: BTreeMap<(FunctionId, String, usize), Effect>,
    classes: Option<BTreeSet<String>>,
}

struct Var<'a> {
    owner: OwnerId,
    base: &'a str,
    fields: &'a [String],
    access: VarAccess,
    line: usize,
    span: Span,
}

fn variable(node: &CpgNode) -> Option<Var<'_>> {
    let CpgNode::Variable {
        path,
        file,
        function,
        function_start_line,
        line,
        access,
        start_byte,
        end_byte,
        ..
    } = node
    else {
        return None;
    };
    Some(Var {
        owner: (file.clone(), function.clone(), *function_start_line),
        base: &path.base,
        fields: &path.fields,
        access: *access,
        line: *line,
        span: (*start_byte, *end_byte),
    })
}

/// The function a node belongs to; `None` when the file does not decide.
fn function_of<'a>(parsed: &'a ParsedFile, owner: &OwnerId) -> Option<Node<'a>> {
    let mut found = parsed
        .all_functions()
        .into_iter()
        .map(|node| match node.kind() {
            "decorated_definition" => node.child_by_field_name("definition").unwrap_or(node),
            _ => node,
        })
        .filter(|node| owned_by(parsed, Some(*node), owner));
    let first = found.next()?;
    (found.all(|other| other == first) && first.kind() == "function_definition").then_some(first)
}

fn python<'a>(view: &'a dyn SameLineOrderView, file: &str) -> Option<&'a ParsedFile> {
    view.ledger_file(file)
        .filter(|parsed| parsed.language == Language::Python)
}

/// The tag after the admitted hop `from -> to` out of a state that holds `held`, or the cut.
/// `descent`: the hop is an argument binding; every other crossing is the caller's to drop.
pub(in crate::cpg) fn member_step(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cache: &mut MemberCache,
    held: Option<&Keys>,
    (from, to): (NodeIndex, NodeIndex),
    descent: bool,
) -> MemberStep {
    let (Some(source), Some(target)) = (variable(cpg.node(from)), variable(cpg.node(to))) else {
        return WHOLE;
    };
    if descent {
        return match held {
            Some(keys) if source.access == VarAccess::Use && target.access == VarAccess::Def => {
                let bound = binds_bare_object(cpg, view, (from, to), &source, &target);
                MemberStep::Next(bound.then(|| keys.clone()))
            }
            _ => WHOLE,
        };
    }
    let object = source.access == VarAccess::Def
        && target.access == VarAccess::Use
        && source.owner == target.owner
        && source.base == target.base
        && target.fields.is_empty();
    if !object {
        return WHOLE;
    }
    let Some(parsed) = python(view, &source.owner.0) else {
        return WHOLE;
    };
    let keys = match source.fields {
        [] => held.cloned(),
        // One `[]` per subscript of the store; the tag names the first.
        fields if fields.iter().all(|f| f == ARRAY_FIELD) => {
            stored_key(parsed, source.span, source.base).map(|key| Keys::from([key]))
        }
        _ => None,
    };
    let Some(keys) = keys else {
        return WHOLE;
    };
    let key = (from, to, keys);
    if let Some(step) = cache.steps.get(&key) {
        return step.clone();
    }
    let step = arrive(cpg, view, cache, parsed, &source, &target, key.2.clone());
    cache.steps.insert(key, step.clone());
    step
}

/// Whether the binding `from -> to` hands over the object `from` names, unwrapped: a bare
/// argument of the call binds exactly the formal `to`.
fn binds_bare_object(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    (from, to): (NodeIndex, NodeIndex),
    source: &Var<'_>,
    target: &Var<'_>,
) -> bool {
    let bound = || {
        let site = cpg.binding_site(from, to).ok()?;
        let caller = python(view, &source.owner.0)?;
        let call = call_at(caller, (site.start_byte, site.end_byte))?;
        let callee = python(view, &target.owner.0)?;
        let function = function_of(callee, &target.owner)?;
        let skip = implicit_formals(caller, call, callee, function)?;
        arguments(call)
            .into_iter()
            .filter(|arg| {
                let value = match arg.kind() {
                    "keyword_argument" => arg.child_by_field_name("value"),
                    _ => Some(*arg),
                };
                value.is_some_and(|value| {
                    value.kind() == "identifier" && txt(caller, Some(value)) == Some(source.base)
                })
            })
            .any(|arg| {
                bound_formal(caller, call, span(arg), callee, function, skip).as_deref()
                    == Some(target.base)
            })
            .then_some(())
    };
    source.fields.is_empty() && target.fields.is_empty() && bound().is_some()
}

fn facts_of(
    cache: &mut MemberCache,
    parsed: &ParsedFile,
    owner: &OwnerId,
    name: &str,
) -> Option<Rc<Vec<Fact>>> {
    let key = (owner.clone(), name.to_owned());
    if let Some(found) = cache.facts.get(&key) {
        return Some(found.clone());
    }
    let function = function_of(parsed, owner)?;
    let found = Rc::new(facts(parsed, function, name));
    cache.facts.insert(key, found.clone());
    Some(found)
}

/// Entering the Use `target` from the Def `source` with the taint under `keys`.
fn arrive(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cache: &mut MemberCache,
    parsed: &ParsedFile,
    source: &Var<'_>,
    target: &Var<'_>,
    mut keys: Keys,
) -> MemberStep {
    let Some(all) = facts_of(cache, parsed, &target.owner, target.base) else {
        return WHOLE;
    };
    let here: Vec<&Fact> = all
        .iter()
        .filter(|fact| fact.line == target.line && fact.read != Read::Bind)
        .collect();
    if here.is_empty() {
        return WHOLE;
    }
    let def = source.span.0;
    let mut external = false;
    for fact in all.iter() {
        if !here.iter().any(|read| fact.may_precede(read)) {
            continue;
        }
        // An alias counts whenever it was taken; everything else must run after the Def.
        let any_time = matches!(fact.event, Event::Escape | Event::MemberAlias(_));
        if !any_time && !fact.may_follow(def) {
            continue;
        }
        match &fact.event {
            Event::None | Event::Returned | Event::Store { dep: false, .. } => {}
            Event::Store { key: Some(key), .. }
            | Event::Member(Some(key))
            | Event::MemberAlias(Some(key)) => {
                keys.insert(key.clone());
            }
            Event::Store { key: None, .. }
            | Event::Member(None)
            | Event::MemberAlias(None)
            | Event::Rebound
            | Event::Escape => return WHOLE,
            Event::Call { site, arg } => {
                let effect = call_effect(cpg, view, cache, parsed, &target.owner, *site, *arg, 0);
                match effect {
                    Effect::ReadOnly => {}
                    Effect::External => external = true,
                    Effect::Returns | Effect::Writes => return WHOLE,
                }
            }
        }
    }
    if keys.len() > MAX_KEYS {
        return WHOLE;
    }
    // A store under the read's own key, whatever it holds, or under a dynamic one.
    let stored = |read: &Fact, wanted: Option<&str>| {
        all.iter().any(|fact| match &fact.event {
            Event::Store { key, .. } => {
                (key.is_none() || (wanted.is_some() && key.as_deref() == wanted))
                    && fact.may_follow(def)
                    && fact.may_precede(read)
            }
            _ => false,
        })
    };
    let other = here.iter().all(|read| match &read.read {
        Read::Target => true,
        Read::Labels => !stored(read, None),
        Read::Key(Some(key)) => !keys.contains(key) && !stored(read, Some(key)),
        Read::Key(None) | Read::Whole | Read::Bind => false,
    });
    if other {
        MemberStep::Cut { external }
    } else {
        MemberStep::Next(Some(keys))
    }
}

/// What the call at `site` may do to the object passed as `arg`: the worst effect over the
/// functions the call resolves to and every function of the repository with the called name.
#[allow(clippy::too_many_arguments)]
fn call_effect(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cache: &mut MemberCache,
    parsed: &ParsedFile,
    caller: &OwnerId,
    site: Span,
    arg: Span,
    depth: usize,
) -> Effect {
    let effect = callee_effect(cpg, view, cache, parsed, caller, site, arg, depth);
    if effect != Some(Effect::Returns) {
        return effect.unwrap_or(Effect::Writes);
    }
    // A returned object is an alias only when the call's value is used.
    let discarded = call_at(parsed, site)
        .and_then(|call| call.parent())
        .is_some_and(|parent| parent.kind() == "expression_statement");
    if discarded {
        Effect::ReadOnly
    } else {
        Effect::Returns
    }
}

/// [`call_effect`] without the use of the result; `None` when the call is not understood.
#[allow(clippy::too_many_arguments)]
fn callee_effect(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cache: &mut MemberCache,
    parsed: &ParsedFile,
    caller: &OwnerId,
    site: Span,
    arg: Span,
    depth: usize,
) -> Option<Effect> {
    let graph = &cpg.call_graph;
    let call = call_at(parsed, site)?;
    let callee = call.child_by_field_name("function")?;
    let spelled = txt(parsed, selector(call))?;
    let mut name = spelled.to_owned();
    match callee.kind() {
        "identifier" => {
            if binds_locally(parsed, function_of(parsed, caller)?, spelled) {
                return None;
            }
            // `from m import fill as g`, or a module-level value of unknown content.
            let imported = graph
                .import_bindings
                .get(&parsed.path)
                .into_iter()
                .flatten()
                .find(|binding| binding.local == spelled);
            if let Some(member) = imported.and_then(|binding| binding.member.clone()) {
                name = member;
            }
            let bound = graph
                .module_bindings
                .get(&parsed.path)
                .and_then(|names| names.get(spelled));
            if matches!(
                bound,
                Some(ModuleBindingKind::Assignment | ModuleBindingKind::Other)
            ) {
                return None;
            }
        }
        "attribute" if !KEEPS.contains(&spelled) => {}
        _ => return None,
    }
    let mut targets: BTreeSet<FunctionId> = graph
        .functions
        .get(&name)
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let first = FunctionId {
        file: caller.0.clone(),
        name: caller.1.clone(),
        start_line: caller.2,
        end_line: 0,
    };
    let caller_sites =
        graph.calls.range(first..).next().filter(|(id, _)| {
            (&id.file, &id.name, id.start_line) == (&caller.0, &caller.1, caller.2)
        });
    for call_site in caller_sites.into_iter().flat_map(|(_, sites)| sites) {
        if (call_site.start_byte, call_site.end_byte) == site {
            let resolved = graph.resolve_call_site_full(call_site);
            targets.extend(resolved.resolved.iter().map(|entry| entry.target.clone()));
        }
    }
    let class = {
        let classes = cache.classes.get_or_insert_with(|| {
            let clean = graph.clean_class_spans.keys().map(|(_, name)| name.clone());
            clean.chain(graph.method_owners.values().cloned()).collect()
        });
        classes.contains(&name)
    };
    if class {
        // A constructor without a definition here (a data class) keeps its arguments.
        let init = graph.methods.get(&(name.clone(), "__init__".to_owned()))?;
        targets.extend(init.iter().cloned());
    }
    targets.retain(|target| {
        view.ledger_file(&target.file)
            .is_none_or(|parsed| parsed.language == Language::Python)
    });
    if targets.is_empty() {
        let builtin = callee.kind() == "identifier" && PURE.contains(&spelled);
        return Some(if builtin {
            Effect::ReadOnly
        } else {
            Effect::External
        });
    }
    if depth >= CALLEE_DEPTH {
        return None;
    }
    let mut worst = Effect::ReadOnly;
    for target in targets {
        let file = python(view, &target.file)?;
        let id = (target.file.clone(), target.name.clone(), target.start_line);
        let function = function_of(file, &id)?;
        let skip = implicit_formals(parsed, call, file, function)?;
        let formal = bound_formal(parsed, call, arg, file, function, skip)?;
        worst = worst.max(formal_effect(
            cpg, view, cache, file, &target, &id, &formal, depth,
        ));
        if worst == Effect::Writes {
            break;
        }
    }
    Some(worst)
}

/// How many formals of `function` the call binds implicitly: `obj.m(p)` and `C(p)` bind the first
/// formal of a method. `None` for `C.m(obj, p)`, which may bind none.
fn implicit_formals(
    caller: &ParsedFile,
    call: Node<'_>,
    parsed: &ParsedFile,
    function: Node<'_>,
) -> Option<usize> {
    let is_static = decorators(function)
        .iter()
        .any(|node| txt(parsed, children(*node).first().copied()) == Some("staticmethod"));
    if python_class(function).is_none() || is_static {
        return Some(0);
    }
    let through_class = receiver(call)
        .and_then(|node| txt(caller, Some(node)))
        .and_then(|text| text.rsplit('.').next())
        .is_some_and(|last| last.starts_with(|c: char| c.is_uppercase()));
    (!through_class).then_some(1)
}

/// The formal of `function` the argument `arg` of `call` binds; `None` when unknown.
fn bound_formal(
    caller: &ParsedFile,
    call: Node<'_>,
    arg: Span,
    parsed: &ParsedFile,
    function: Node<'_>,
    skip: usize,
) -> Option<String> {
    let slots = formals(function)?;
    let named = |name: &str| {
        slots
            .iter()
            .find(|f| !f.rest && txt(parsed, f.binding) == Some(name))
            .map(|_| name.to_owned())
    };
    for (index, node) in arguments(call).into_iter().enumerate() {
        match node.kind() {
            "list_splat" | "dictionary_splat" => return None,
            "keyword_argument" if span(node) == arg => {
                return named(txt(caller, node.child_by_field_name("name"))?);
            }
            _ if span(node) == arg => {
                let slot = slots.get(index + skip)?;
                let before = &slots[..=index + skip];
                let positional = before.iter().all(|f| !f.rest && !f.keyword_only);
                return txt(parsed, slot.binding)
                    .filter(|_| positional)
                    .map(str::to_owned);
            }
            _ => {}
        }
    }
    None
}

/// What `target` does with the object bound to its formal `name`, whatever the order.
#[allow(clippy::too_many_arguments)]
fn formal_effect(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cache: &mut MemberCache,
    parsed: &ParsedFile,
    target: &FunctionId,
    id: &OwnerId,
    name: &str,
    depth: usize,
) -> Effect {
    let key = (target.clone(), name.to_owned(), depth);
    if let Some(effect) = cache.effects.get(&key) {
        return *effect;
    }
    let mut worst = Effect::ReadOnly;
    match facts_of(cache, parsed, id, name) {
        None => worst = Effect::Writes,
        Some(all) => {
            for fact in all.iter() {
                worst = worst.max(match &fact.event {
                    Event::None => Effect::ReadOnly,
                    Event::Returned => Effect::Returns,
                    // Reads after a rebinding are not reads of the caller's object.
                    Event::Rebound => Effect::ReadOnly,
                    Event::Store { .. }
                    | Event::Member(_)
                    | Event::MemberAlias(_)
                    | Event::Escape => Effect::Writes,
                    Event::Call { site, arg } => {
                        call_effect(cpg, view, cache, parsed, id, *site, *arg, depth + 1)
                    }
                });
                if worst == Effect::Writes {
                    break;
                }
            }
        }
    }
    cache.effects.insert(key, worst);
    worst
}

/// The line written once per process when a cut relied on the external-callee contract.
pub(in crate::cpg) const EXTERNAL_NOTE: &str = "prism: a keyed read was cut from a taint walk \
    after its container was passed to a function outside the repository (assumed not to move \
    taint between keys)";

pub(in crate::cpg) fn note_external() {
    static WRITTEN: AtomicBool = AtomicBool::new(false);
    if !WRITTEN.swap(true, Ordering::Relaxed) {
        super::tripwire::write_best_effort(&mut std::io::stderr().lock(), EXTERNAL_NOTE);
    }
}
