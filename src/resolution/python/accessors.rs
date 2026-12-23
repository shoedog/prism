//! Full resolution removes call candidates prism classifies as Python property accessors (#1133).
//!
//! `x.prop(a)` reads `x.prop`, which runs the getter with no argument (or takes the value a
//! `cached_property` kept), and then calls what the read gave; a setter runs only for `x.prop = v`, a deleter only for `del x.prop`. The
//! resolver finds these `def`s by class and name like any method, so the last step of every full
//! resolution takes them out of the candidate pool. Rung, kind and confidence are the unfiltered
//! pool's: a method left in it is not promoted, and an emptied pool consults no later rung.
//!
//! The read at the called attribute is recorded by [`super::attribute_access`].

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId};
use crate::languages::Language;
use crate::resolution::{DropReason, ResolutionOutcome};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Accessor {
    /// Runs when the attribute of an instance is read.
    Getter,
    /// A `classproperty`: runs when the attribute is read through an instance or the class.
    ClassGetter,
    /// Runs for `x.attr = v`.
    Setter,
    /// Runs for `del x.attr`.
    Deleter,
    /// The SQL side of a hybrid property: no read or write of an instance runs it.
    Sql,
}

pub(crate) type Accessors = BTreeMap<FunctionId, Accessor>;

/// The accessor decorator of a `def`.
pub(super) struct AccessorDecorator {
    pub(super) accessor: Accessor,
    /// The property that `@x.setter` or `@Base.x.setter` copies, as written.
    pub(super) property: Option<String>,
}

/// The last segment of a decorator that turns the `def` of `name` into a property-like
/// descriptor. A closed list of the spellings that occur in measured code; any other decorator,
/// one defined in the repository included, leaves an ordinary method. `called` is the configured
/// form `@cached_property(ttl=60)`. `@x.getter` and its siblings are methods of a property only
/// when `x` ends in the name they decorate: `@registry.getter def load` registers a function.
fn accessor_of(decorator: &str, called: bool, name: &str) -> Option<AccessorDecorator> {
    let (owner, last) = match decorator.rsplit_once('.') {
        Some((owner, last)) => (Some(owner.trim()), last.trim()),
        None => (None, decorator),
    };
    let method_of_property =
        !called && owner.is_some_and(|owner| owner.rsplit('.').next().map(str::trim) == Some(name));
    let (accessor, copies) = match last {
        "classproperty" => (Accessor::ClassGetter, false),
        "property" | "cached_property" | "cache_readonly" | "abstractproperty"
        | "hybrid_property" => (Accessor::Getter, false),
        _ if !method_of_property => return None,
        "getter" => (Accessor::Getter, true),
        "setter" => (Accessor::Setter, true),
        "deleter" => (Accessor::Deleter, true),
        "expression" | "comparator" | "update_expression" => (Accessor::Sql, true),
        _ => return None,
    };
    Some(AccessorDecorator {
        accessor,
        property: owner.filter(|_| copies).map(str::to_string),
    })
}

/// The role of a `def` as `all_functions()` returns it: any decorator of the stack decides.
pub(super) fn accessor_decorator(
    parsed: &ParsedFile,
    function: &Node<'_>,
    name: &str,
) -> Option<AccessorDecorator> {
    if function.kind() != "decorated_definition" {
        return None;
    }
    let mut cursor = function.walk();
    let role = function
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "decorator")
        .filter_map(|decorator| decorator.named_child(0))
        .find_map(|mut expression| {
            while expression.kind() == "parenthesized_expression" {
                expression = expression.named_child(0)?;
            }
            match expression.kind() {
                "identifier" | "attribute" => {
                    accessor_of(parsed.node_text(&expression), false, name)
                }
                "call" => expression
                    .child_by_field_name("function")
                    .and_then(|factory| accessor_of(parsed.node_text(&factory), true, name)),
                _ => None,
            }
        });
    role
}

pub(super) fn function_id(
    path: &str,
    parsed: &ParsedFile,
    function: &Node<'_>,
) -> Option<FunctionId> {
    let name = parsed.language.function_name(function)?;
    let (start_line, end_line) = parsed.node_line_range(function);
    Some(FunctionId {
        file: path.to_string(),
        name: parsed.node_text(&name).to_string(),
        start_line,
        end_line,
    })
}

impl CallGraph {
    pub(crate) fn refuse_python_accessors<'a>(
        &self,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if self.python_accessors.is_empty() || outcome.resolved.is_empty() {
            return outcome;
        }
        outcome
            .resolved
            .retain(|callee| !self.python_accessors.contains_key(callee.target));
        if outcome.resolved.is_empty() {
            outcome.drop = Some(DropReason::PythonAccessor);
        }
        outcome
    }

    /// Index the accessors of every class. Runs inside `apply_python_property_accesses`, whose
    /// clear and rebuild rules it shares.
    pub(crate) fn index_python_accessors(&mut self, files: &BTreeMap<String, ParsedFile>) {
        let python = files.iter().filter(|(_, p)| p.language == Language::Python);
        for (path, parsed) in python {
            for function in parsed.all_functions() {
                let Some(id) = function_id(path, parsed, &function) else {
                    continue;
                };
                let Some(decorator) = accessor_decorator(parsed, &function, &id.name) else {
                    continue;
                };
                if self.method_owners.contains_key(&id) {
                    self.python_accessors.insert(id, decorator.accessor);
                }
            }
        }
    }
}
