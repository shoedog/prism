//! Full resolution removes call candidates prism classifies as Python property accessors (#1133).
//!
//! `x.prop(a)` reads `x.prop`, which runs the getter with no argument (or takes the value a
//! `cached_property` kept), and then calls what the read gave; a setter runs only for `x.prop = v`, a deleter only for `del x.prop`. The
//! resolver finds these `def`s by class and name like any method, so the last step of every full
//! resolution takes them out of the candidate pool. Rung, kind and confidence are the unfiltered
//! pool's: a method left in it is not promoted, and an emptied pool consults no later rung.
//!
//! A qualifying receiver route (`self`, an annotated formal, a constructed local) can produce a
//! NameOnly `property_access` at the called attribute, pointing to a definition prism classifies as
//! a getter. Rebinding can make that attribution wrong, and a cached value can satisfy the read
//! without running the getter. The record belongs to the innermost indexed function whose body
//! contains the site, once per site and getter: a lambda body uses that enclosing function, and a
//! nested definition's default or decorator is attributed to the enclosing function. A route that
//! only matched the name records nothing (`logger.exception(..)` reads no property). At literal
//! `cls` or through the class-qualified route the pass records only candidates classified as
//! `classproperty`; a metaclass property or a class-side hybrid can execute and go unrecorded.

use crate::ast::ParsedFile;
use crate::call_graph::{
    CallGraph, CallSite, FunctionId, PropertyAccessRecord, PropertyAccessSite,
};
use crate::languages::Language;
use crate::resolution::{DropReason, ResolutionKind, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Accessor {
    /// Runs when the attribute of an instance is read.
    Getter,
    /// A `classproperty`: runs when the attribute is read through an instance or the class.
    ClassGetter,
    /// A setter, a deleter or the SQL side of a hybrid property: no read or call runs it.
    Write,
}

pub(crate) type Accessors = BTreeMap<FunctionId, Accessor>;

/// The last segment of a decorator that turns the `def` of `name` into a property-like
/// descriptor. A closed list of the spellings that occur in measured code; any other decorator,
/// one defined in the repository included, leaves an ordinary method. `called` is the configured
/// form `@cached_property(ttl=60)`. `@x.getter` and its siblings are methods of a property only
/// when `x` ends in the name they decorate: `@registry.getter def load` registers a function.
fn accessor_of(decorator: &str, called: bool, name: &str) -> Option<Accessor> {
    let (owner, last) = match decorator.rsplit_once('.') {
        Some((owner, last)) => (Some(owner.trim()), last.trim()),
        None => (None, decorator),
    };
    let method_of_property =
        !called && owner.is_some_and(|owner| owner.rsplit('.').next().map(str::trim) == Some(name));
    match last {
        "classproperty" => Some(Accessor::ClassGetter),
        "property" | "cached_property" | "cache_readonly" | "abstractproperty"
        | "hybrid_property" => Some(Accessor::Getter),
        "getter" if method_of_property => Some(Accessor::Getter),
        "setter" | "deleter" | "expression" | "comparator" | "update_expression"
            if method_of_property =>
        {
            Some(Accessor::Write)
        }
        _ => None,
    }
}

/// The role of a `def` as `all_functions()` returns it: any decorator of the stack decides.
fn accessor_role(parsed: &ParsedFile, function: &Node<'_>, name: &str) -> Option<Accessor> {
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

fn function_id(path: &str, parsed: &ParsedFile, function: &Node<'_>) -> Option<FunctionId> {
    let name = parsed.language.function_name(function)?;
    let (start_line, end_line) = parsed.node_line_range(function);
    Some(FunctionId {
        file: path.to_string(),
        name: parsed.node_text(&name).to_string(),
        start_line,
        end_line,
    })
}

/// The `x.attr` that the call at `site` calls.
fn called_attribute<'a>(parsed: &'a ParsedFile, site: &CallSite) -> Option<Node<'a>> {
    let root = parsed.tree.root_node();
    let mut node = root.descendant_for_byte_range(site.start_byte, site.end_byte)?;
    while node.kind() != "call" {
        node = node.parent()?;
    }
    let attribute = node.child_by_field_name("function")?;
    (attribute.kind() == "attribute").then_some(attribute)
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

    /// Index the accessors of every class and record the getter reads at call positions. Runs
    /// inside `apply_python_property_accesses`, whose clear and rebuild rules it shares.
    pub(crate) fn apply_python_called_accessors(&mut self, files: &BTreeMap<String, ParsedFile>) {
        let python = files.iter().filter(|(_, p)| p.language == Language::Python);
        for (path, parsed) in python {
            for function in parsed.all_functions() {
                let Some(id) = function_id(path, parsed, &function) else {
                    continue;
                };
                let Some(role) = accessor_role(parsed, &function, &id.name) else {
                    continue;
                };
                if self.method_owners.contains_key(&id) {
                    self.python_accessors.insert(id, role);
                }
            }
        }
        let reads = self.python_getter_reads_at_calls(files);
        self.property_accesses.extend(reads);
    }

    /// The getters that run as a read at a call `x.attr(..)`, one record set per attribute. A
    /// call in a nested function is a site of every function around it; its owner is the
    /// innermost one that runs it, as for a plain read.
    fn python_getter_reads_at_calls(
        &self,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PropertyAccessRecord> {
        let names: BTreeSet<&str> = self
            .python_accessors
            .keys()
            .map(|id| id.name.as_str())
            .collect();
        let mut called: BTreeMap<(&str, usize, usize), BTreeMap<&FunctionId, &CallSite>> =
            BTreeMap::new();
        for site in self.calls.values().flatten() {
            if names.contains(site.callee_name.as_str()) {
                called
                    .entry((&site.caller.file, site.start_byte, site.end_byte))
                    .or_default()
                    .insert(&site.caller, site);
            }
        }
        let mut reads = Vec::new();
        for ((path, _, _), sites) in called {
            let parsed = files
                .get(path)
                .filter(|parsed| parsed.language == Language::Python);
            let (Some(parsed), Some(site)) = (parsed, sites.values().next()) else {
                continue;
            };
            let Some(attribute) = called_attribute(parsed, site) else {
                continue;
            };
            let Some((enclosing, getters)) = self.python_getters_run_at(parsed, attribute, &sites)
            else {
                continue;
            };
            reads.extend(getters.into_iter().map(|getter| PropertyAccessRecord {
                enclosing: enclosing.clone(),
                accessor: getter.clone(),
                kind: crate::call_graph::PropertyAccessKind::Read,
                confidence: crate::resolution::ResolutionConfidence::NameOnly,
                site: PropertyAccessSite {
                    file: path.to_string(),
                    line: attribute.start_position().row + 1,
                    start_byte: attribute.start_byte(),
                    end_byte: attribute.end_byte(),
                },
            }));
        }
        reads
    }

    /// The innermost function that runs `attribute` and the getters its receiver has. An outer
    /// function lends its evidence as long as no scope in between binds the receiver's name.
    fn python_getters_run_at<'a>(
        &'a self,
        parsed: &ParsedFile,
        attribute: Node<'_>,
        sites: &BTreeMap<&FunctionId, &CallSite>,
    ) -> Option<(FunctionId, Vec<&'a FunctionId>)> {
        let receiver = attribute
            .child_by_field_name("object")
            .filter(|object| object.kind() == "identifier")
            .map(|object| parsed.node_text(&object));
        let mut owner = None;
        for scope in parsed.python_running_scopes(attribute) {
            if scope.kind() != "lambda" {
                let id = function_id(&parsed.path, parsed, &scope)?;
                let instance =
                    receiver != Some("self") || parsed.python_is_self_instance_method(&scope);
                let getters = sites
                    .get(&id)
                    .filter(|_| instance)
                    .map(|site| self.python_getters_of_known_receiver(site, receiver));
                let owner = owner.get_or_insert(id);
                if let Some(getters) = getters.filter(|getters| !getters.is_empty()) {
                    return Some((owner.clone(), getters));
                }
            }
            if parsed.python_scope_binds(scope, receiver?, attribute) {
                return None;
            }
        }
        None
    }

    fn python_getters_of_known_receiver(
        &self,
        site: &CallSite,
        receiver: Option<&str>,
    ) -> Vec<&FunctionId> {
        let candidates = self
            .resolve_call_site_candidates(site)
            .retain_family(&site.caller.file);
        let runs = |kind, accessor| match (kind, accessor) {
            (_, Accessor::Write) => false,
            (
                ResolutionKind::SelfReceiver
                | ResolutionKind::TypedParam
                | ResolutionKind::ConstructorLocal,
                Accessor::Getter,
            ) => receiver != Some("cls"),
            (
                ResolutionKind::SelfReceiver
                | ResolutionKind::TypedParam
                | ResolutionKind::ConstructorLocal
                | ResolutionKind::QualifierOwner,
                Accessor::ClassGetter,
            ) => true,
            _ => false,
        };
        candidates
            .resolved
            .iter()
            .filter(|callee| {
                self.python_accessors
                    .get(callee.target)
                    .is_some_and(|accessor| runs(callee.kind, *accessor))
            })
            .map(|callee| callee.target)
            .collect()
    }
}
