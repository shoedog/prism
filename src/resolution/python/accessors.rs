//! Python property accessors are never the target of a call (#1133).
//!
//! `x.prop(a)` reads `x.prop`, which runs the getter with no argument, and then calls what the
//! getter returned; a setter runs only for `x.prop = v`, a deleter only for `del x.prop`. The
//! resolver finds these `def`s by class and name like any method, so the last step of every full
//! resolution takes them out of the candidate pool. Rung, kind and confidence are the unfiltered
//! pool's: a method left in it is not promoted, and an emptied pool consults no later rung. The
//! getters taken out are kept as `property_access` records at the called attribute.

use crate::ast::ParsedFile;
use crate::call_graph::{
    CallGraph, CallSite, FunctionId, PropertyAccessRecord, PropertyAccessSite,
};
use crate::languages::Language;
use crate::resolution::{DropReason, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Accessor {
    /// Runs when the attribute is read.
    Getter,
    /// A setter or a deleter: no read or call runs it.
    Write,
}

pub(crate) type Accessors = BTreeMap<FunctionId, Accessor>;

/// The last segment of a decorator that turns the `def` into a property-like descriptor. A
/// closed list of the spellings that occur in measured code; any other decorator, one defined in
/// the repository included, leaves an ordinary method. `called` is the configured form
/// `@cached_property(ttl=60)`; a called `@registry.getter("name")` registers a function.
fn accessor_of(decorator: &str, called: bool) -> Option<Accessor> {
    let (owner, last) = match decorator.rsplit_once('.') {
        Some((owner, last)) => (Some(owner), last.trim()),
        None => (None, decorator),
    };
    let method_of_property = owner.is_some() && !called;
    match last {
        "property" | "cached_property" | "cache_readonly" | "classproperty"
        | "abstractproperty" | "hybrid_property" => Some(Accessor::Getter),
        "getter" if method_of_property => Some(Accessor::Getter),
        "setter" | "deleter" if method_of_property => Some(Accessor::Write),
        _ => None,
    }
}

/// The role of a `def` as `all_functions()` returns it: any decorator of the stack decides.
fn accessor_role(parsed: &ParsedFile, function: &Node<'_>) -> Option<Accessor> {
    if function.kind() != "decorated_definition" {
        return None;
    }
    let mut cursor = function.walk();
    let role = function
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "decorator")
        .filter_map(|decorator| decorator.named_child(0))
        .find_map(|expression| match expression.kind() {
            "identifier" | "attribute" => accessor_of(parsed.node_text(&expression), false),
            "call" => expression
                .child_by_field_name("function")
                .and_then(|factory| accessor_of(parsed.node_text(&factory), true)),
            _ => None,
        });
    role
}

/// The `x.attr` that the call at `site` calls.
fn called_attribute(parsed: &ParsedFile, site: &CallSite) -> Option<PropertyAccessSite> {
    let root = parsed.tree.root_node();
    let mut node = root.descendant_for_byte_range(site.start_byte, site.end_byte)?;
    while node.kind() != "call" {
        node = node.parent()?;
    }
    let attribute = node.child_by_field_name("function")?;
    (attribute.kind() == "attribute").then(|| PropertyAccessSite {
        file: site.caller.file.clone(),
        line: attribute.start_position().row + 1,
        start_byte: attribute.start_byte(),
        end_byte: attribute.end_byte(),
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

    /// Index the accessors of every class and record the getter reads at call positions. Runs
    /// inside `apply_python_property_accesses`, whose clear and rebuild rules it shares.
    pub(crate) fn apply_python_called_accessors(&mut self, files: &BTreeMap<String, ParsedFile>) {
        let python = files.iter().filter(|(_, p)| p.language == Language::Python);
        for (path, parsed) in python {
            for function in parsed.all_functions() {
                let Some(role) = accessor_role(parsed, &function) else {
                    continue;
                };
                let Some(name) = parsed.language.function_name(&function) else {
                    continue;
                };
                let (start_line, end_line) = parsed.node_line_range(&function);
                let id = FunctionId {
                    file: path.clone(),
                    name: parsed.node_text(&name).to_string(),
                    start_line,
                    end_line,
                };
                if self.method_owners.contains_key(&id) {
                    self.python_accessors.insert(id, role);
                }
            }
        }
        let reads = self.python_getter_reads_at_calls(files);
        self.property_accesses.extend(reads);
    }

    /// The getters that resolution finds at a call `x.attr(..)` and refuses as its target: they
    /// run there as a read. Taken from the resolver's own candidates, so a call position gets no
    /// wider name fan-out than a call already had.
    fn python_getter_reads_at_calls(
        &self,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<PropertyAccessRecord> {
        let names: BTreeSet<&str> = self
            .python_accessors
            .keys()
            .map(|id| id.name.as_str())
            .collect();
        let mut reads = Vec::new();
        for site in self.calls.values().flatten() {
            if !names.contains(site.callee_name.as_str()) {
                continue;
            }
            let Some(parsed) = files
                .get(&site.caller.file)
                .filter(|parsed| parsed.language == Language::Python)
            else {
                continue;
            };
            let candidates = self
                .resolve_call_site_candidates(site)
                .retain_family(&site.caller.file);
            let mut getters = candidates
                .resolved
                .iter()
                .filter(|callee| {
                    self.python_accessors.get(callee.target) == Some(&Accessor::Getter)
                })
                .peekable();
            if getters.peek().is_none() {
                continue;
            }
            let Some(attribute) = called_attribute(parsed, site) else {
                continue;
            };
            reads.extend(getters.map(|callee| PropertyAccessRecord {
                enclosing: site.caller.clone(),
                getter: callee.target.clone(),
                site: attribute.clone(),
            }));
        }
        reads
    }
}
