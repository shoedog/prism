//! How a Python call's arguments bind a method's formals (a port of the offline classifier's
//! `python_receiver`, `builtin_descriptor`, `decorators`, `python_class` and `scope_names`):
//! the implicit receiver offset of an instance method, the built-in `classmethod` and
//! `staticmethod` descriptors, and the refusal of every other decorator.
//!
//! A call through an instance (`self.run(t)`, `Runner().run(t)`) binds actual 0 to formal 1 of
//! a plain method; through the class (`Runner.run(self_, t)`) it binds actual 0 to formal 0; a
//! built-in `classmethod` offsets by one and a `staticmethod` by none, whatever the receiver.
//! Signature equality, `__wrapped__` and `functools.wraps` prove no forwarding, so any other
//! decorator (stacked or shadowed built-ins included) refuses.

use tree_sitter::Node;

use super::formals::{formals, Formal};
use super::slot::Reject;
use super::syntax::{
    ancestors, binding_leaves, children, covers, field, lhs_rhs, owner, receiver, span, txt,
    unwrap_wrappers, writes, CONDITIONALS, FUNCTIONS,
};
use crate::ast::ParsedFile;

#[path = "python_scope_names.rs"]
pub(in crate::cpg) mod keyword_names;
use keyword_names::ScopeNames;

/// What the call binds the first formal to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    /// A function, or a method reached through its class: no implicit argument.
    Plain(&'static str),
    /// A bound instance method or a classmethod: the receiver takes formal 0.
    Offset(&'static str),
}

pub(super) fn decorators(function: Node<'_>) -> Vec<Node<'_>> {
    function
        .parent()
        .filter(|parent| parent.kind() == "decorated_definition")
        .map(|parent| {
            children(parent)
                .into_iter()
                .filter(|node| node.kind() == "decorator")
                .collect()
        })
        .unwrap_or_default()
}

pub(in crate::cpg) fn python_class(function: Node<'_>) -> Option<Node<'_>> {
    let mut parent = function.parent()?;
    if parent.kind() == "decorated_definition" {
        parent = parent.parent()?;
    }
    let class = parent.parent().filter(|_| parent.kind() == "block")?;
    (class.kind() == "class_definition").then_some(class)
}

/// The nodes under `scope` that bind `name` before `cutoff`: assignment targets, function and
/// class definitions, imports (a wildcard import counts for every name). Nested functions and
/// classes are named but not entered.
fn scope_names<'a>(
    parsed: &ParsedFile,
    scope: Node<'a>,
    name: &str,
    cutoff: usize,
) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut stack = vec![scope];
    while let Some(node) = stack.pop() {
        let nested = FUNCTIONS.contains(&node.kind()) || node.kind() == "class_definition";
        if node == scope || !nested {
            stack.extend(children(node).into_iter().rev());
        }
        if node.start_byte() >= cutoff {
            continue;
        }
        let bound = binding_leaves(lhs_rhs(node).0)
            .into_iter()
            .any(|leaf| txt(parsed, Some(leaf)) == Some(name));
        let named = nested && txt(parsed, keyword_names::definition_name(node)) == Some(name);
        let imported = matches!(node.kind(), "import_statement" | "import_from_statement") && {
            let parts = children(node);
            parts.iter().any(|part| part.kind() == "wildcard_import")
                || parts.iter().any(|part| {
                    part.kind() != "wildcard_import"
                        && txt(
                            parsed,
                            Some(field(Some(*part), &["alias"]).unwrap_or(*part)),
                        ) == Some(name)
                })
        };
        if bound || named || imported {
            found.push(node);
        }
    }
    found
}

/// The built-in descriptor decorating `function`: `Ok(None)` undecorated, `Ok(Some(name))` a
/// sole `@classmethod` / `@staticmethod` that nothing in the class body, the module or an
/// enclosing function rebinds; `Err` any other decoration (non-built-in, stacked, shadowed, or
/// on something that is not a method).
fn builtin_descriptor<'a>(
    parsed: &'a ParsedFile,
    function: Node<'_>,
) -> Result<Option<&'a str>, Reject> {
    let decorated = decorators(function);
    let Some(first) = decorated.first() else {
        return Ok(None);
    };
    let other = Reject::Refused("non_builtin_decorator");
    let name = match (decorated.len(), children(*first).as_slice()) {
        (1, [only]) if only.kind() == "identifier" => parsed.node_text(only),
        _ => return Err(other),
    };
    let Some(class) =
        python_class(function).filter(|_| matches!(name, "classmethod" | "staticmethod"))
    else {
        return Err(other);
    };
    let cutoff = first.start_byte();
    let enclosing = owner(class.parent());
    let rebound = [
        field(Some(class), &["body"]),
        Some(parsed.tree.root_node()),
        enclosing,
    ]
    .into_iter()
    .flatten()
    .any(|scope| !scope_names(parsed, scope, name, cutoff).is_empty())
        || enclosing.is_some_and(|enclosing| {
            formals(enclosing)
                .unwrap_or_default()
                .iter()
                .any(|formal| txt(parsed, formal.binding) == Some(name))
        });
    if rebound {
        return Err(other);
    }
    Ok(Some(match name {
        "classmethod" => "classmethod",
        _ => "staticmethod",
    }))
}

#[derive(PartialEq, Eq)]
enum Mode {
    Instance,
    Class,
}

/// Is the call's receiver an instance of the method's class, or the class itself? `None` when
/// that cannot be proved.
fn receiver_mode(
    caller_parsed: &ParsedFile,
    call: Node<'_>,
    target: &ParsedFile,
    class: Node<'_>,
) -> Option<Mode> {
    let recv = unwrap_wrappers(receiver(call))?;
    let caller = owner(Some(call))?;
    let class_name = txt(target, field(Some(class), &["name"]))?;
    let name = txt(caller_parsed, Some(recv))?;
    let same_file = caller_parsed.path == target.path;
    let same_class = same_file && python_class(caller) == Some(class);
    let ident = recv.kind() == "identifier";
    let local = if ident {
        writes(caller_parsed, caller, name, recv.start_byte())
    } else {
        Vec::new()
    };
    let first_formal_is = |name: &str| {
        formals(caller)
            .and_then(|slots| slots.first().copied())
            .is_some_and(|first| txt(caller_parsed, first.binding) == Some(name))
    };
    if same_class && local.is_empty() && decorators(caller).is_empty() && first_formal_is(name) {
        return Some(Mode::Instance);
    }
    let is_call = super::syntax::is_call(recv);
    let value = if is_call {
        Some(recv)
    } else if !ident {
        return None;
    } else if let Some((_, value, write)) = local.last() {
        let conditional = ancestors(Some(*write)).any(|node| {
            node != caller && CONDITIONALS.contains(&node.kind()) && covers(caller, span(node))
        });
        if conditional {
            return None;
        }
        *value
    } else {
        let typed = formals(caller).unwrap_or_default().iter().any(|formal| {
            txt(caller_parsed, formal.binding) == Some(name)
                && txt(caller_parsed, formal.type_node) == Some(class_name)
        });
        if same_file && typed {
            return Some(Mode::Instance);
        }
        Some(recv)
    };
    let value = unwrap_wrappers(value);
    let constructor = match value {
        Some(value) if super::syntax::is_call(value) => {
            unwrap_wrappers(field(Some(value), &["function", "constructor", "type"]))
        }
        other => other,
    }?;
    if !same_file
        || !receiver_names_class(target, class, constructor, None)
        || !writes(caller_parsed, caller, class_name, constructor.start_byte()).is_empty()
    {
        return None;
    }
    Some(if value.is_some_and(super::syntax::is_call) {
        Mode::Instance
    } else {
        Mode::Class
    })
}

pub(in crate::cpg) fn receiver_names_class<'tree>(
    parsed: &ParsedFile,
    class: Node<'tree>,
    receiver: Node<'tree>,
    names: Option<&ScopeNames<'tree>>,
) -> bool {
    let Some(class_name) = txt(parsed, field(Some(class), &["name"])) else {
        return false;
    };
    let spelling = parsed.node_text(&receiver);
    if let Some(names) = names {
        return keyword_names::identifier(spelling) == keyword_names::identifier(class_name)
            && names
                .scope_names(keyword_names::lexical_scope(class), spelling)
                .filter(|node| node.start_byte() < receiver.start_byte())
                .eq([class]);
    }
    if spelling != class_name {
        return false;
    }
    let mut top = class;
    while let Some(parent) = top
        .parent()
        .filter(|p| owner(Some(*p)) == owner(Some(class)))
    {
        top = parent;
    }
    scope_names(parsed, top, class_name, receiver.start_byte()) == [class]
}

/// How the call binds formal 0 of the Python function, or why that is unproved.
pub(super) fn binding(
    caller: &ParsedFile,
    call: Node<'_>,
    target: &ParsedFile,
    function: Node<'_>,
    formals: &[Formal<'_>],
) -> Result<Binding, Reject> {
    binding_with_descriptor(
        caller,
        call,
        target,
        function,
        formals,
        builtin_descriptor(target, function)?,
    )
}

fn binding_with_descriptor(
    caller: &ParsedFile,
    call: Node<'_>,
    target: &ParsedFile,
    function: Node<'_>,
    formals: &[Formal<'_>],
    descriptor: Option<&str>,
) -> Result<Binding, Reject> {
    let Some(class) = python_class(function) else {
        let explicit_self = formals
            .first()
            .is_some_and(|first| matches!(txt(target, first.binding), Some("self" | "cls")));
        return Ok(Binding::Plain(if explicit_self {
            "python_function_explicit_self"
        } else {
            "plain_positional"
        }));
    };
    let unproved = Reject::Refused("unproved_receiver_descriptor");
    let binding = match descriptor {
        // Bound by the descriptor, whatever the receiver is (any resolved member call).
        Some("staticmethod") => {
            receiver(call).ok_or(unproved)?;
            Binding::Plain("python_staticmethod")
        }
        Some(_) => {
            receiver(call).ok_or(unproved)?;
            Binding::Offset("python_classmethod_offset")
        }
        // `C(x)` into `__init__(self, ..)`: no receiver expression, the instance is created by
        // the call (L-iv-ctor: no proved descriptor, so `Unknown`, not a refusal).
        None if receiver(call).is_none()
            && txt(target, field(Some(function), &["name"])) == Some("__init__") =>
        {
            return Err(Reject::Unknown("python_constructor_call"));
        }
        None => match receiver_mode(caller, call, target, class).ok_or(unproved)? {
            Mode::Class => Binding::Plain("python_function_explicit_self"),
            Mode::Instance => Binding::Offset("python_instance_offset"),
        },
    };
    let positional_first = formals.first().is_some_and(|first| {
        first.binding.is_some_and(|b| b.kind() == "identifier")
            && !first.rest
            && !first.keyword_only
    });
    if matches!(binding, Binding::Offset(_)) && !positional_first {
        return Err(Reject::Refused("implicit_first_formal_not_positional"));
    }
    Ok(binding)
}

/// Use the positional receiver proof and the positional producer's receiver convention.
pub(in crate::cpg) fn keyword_receiver(
    caller: &ParsedFile,
    call: Node<'_>,
    target: &ParsedFile,
    function: Node<'_>,
) -> Option<usize> {
    KeywordReceiver::read(target, function, None)?.offset(caller, call, target, function)
}

/// Target-side descriptor and signature proof shared by all calls into one target.
pub(in crate::cpg) struct KeywordReceiver<'tree> {
    formals: Vec<Formal<'tree>>,
    descriptor: Option<&'static str>,
    strips_first: bool,
}

impl<'tree> KeywordReceiver<'tree> {
    pub(in crate::cpg) fn read(
        target: &ParsedFile,
        function: Node<'tree>,
        names: Option<&ScopeNames<'_>>,
    ) -> Option<Self> {
        let formals = formals(function)?;
        let descriptor = builtin_descriptor(target, function)
            .ok()?
            .map(|name| match name {
                "staticmethod" => "staticmethod",
                _ => "classmethod",
            });
        if let (Some(name), Some(names)) = (descriptor, names) {
            let class = python_class(function)?;
            let cutoff = decorators(function).first()?.start_byte();
            let enclosing = keyword_names::lexical_scope(class);
            let scopes = [class, enclosing, target.tree.root_node()];
            if scopes
                .into_iter()
                .any(|scope| names.before(scope, name, cutoff))
            {
                return None;
            }
        }
        let strips_first = python_class(function).is_some()
            && formals
                .first()
                .is_some_and(|first| matches!(txt(target, first.binding), Some("self" | "cls")));
        Some(Self {
            formals,
            descriptor,
            strips_first,
        })
    }

    pub(in crate::cpg) fn offset(
        &self,
        caller: &ParsedFile,
        call: Node<'_>,
        target: &ParsedFile,
        function: Node<'_>,
    ) -> Option<usize> {
        let implicit = matches!(
            binding_with_descriptor(
                caller,
                call,
                target,
                function,
                &self.formals,
                self.descriptor
            )
            .ok()?,
            Binding::Offset(_)
        );
        (implicit == self.strips_first).then_some(usize::from(implicit))
    }

    pub(in crate::cpg) fn binds_receiver(&self, parsed: &ParsedFile, name: &str) -> bool {
        self.descriptor != Some("staticmethod")
            && self.formals.first().is_some_and(|first| {
                !first.rest
                    && !first.keyword_only
                    && txt(parsed, first.binding).is_some_and(|binding| {
                        keyword_names::identifier(binding) == keyword_names::identifier(name)
                    })
            })
    }
}
