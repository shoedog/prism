//! The walk of a certified owner in evaluation order: every store and read of a name, the node that runs
//! it and the binding it denotes (Refs #1092, slice J1a).
use super::{Binding, Own, Read, Store};
use crate::ast::{JsBindingCache, ParsedFile, Walk};
use crate::cfg::js_owner::{JsGraph, ENTRY};
use crate::data_flow::js_occurrence_is_reference;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

mod abrupt;

/// What the scan knows about one binding.
pub(super) struct Facts<'a> {
    pub(super) name: String,
    pub(super) scope: Node<'a>,
    /// First byte of each use and store of the owner's own code.
    pub(super) uses: Vec<usize>,
    pub(super) nested_store: bool,
    pub(super) stores: Vec<usize>,
}

/// What is left to do, in evaluation order.
#[derive(Clone, Copy)]
enum Step<'a> {
    Visit(Node<'a>),
    /// A binding target: an identifier or a pattern.
    Target(Node<'a>),
    Store(Node<'a>, bool),
    Read(Node<'a>),
}

#[derive(Clone, Copy)]
struct Task<'a> {
    step: Step<'a>,
    /// In a nested function or class member.
    nested: bool,
    /// In the owner's formals.
    formal: bool,
    /// Binding a leaf of a formal pattern, outside its computed expressions.
    formal_target: bool,
}

pub(super) struct Scan<'a, 'g> {
    pub(super) parsed: &'a ParsedFile,
    pub(super) owner: Node<'a>,
    graph: &'g JsGraph,
    /// Every name something under the owner declares; no other name can be local.
    declared: BTreeSet<String>,
    pub(super) cache: JsBindingCache<'a>,
    ids: BTreeMap<(usize, String), usize>,
    pub(super) bindings: Vec<Facts<'a>>,
    pub(super) stores: Vec<Own>,
    pub(super) reads: BTreeMap<(String, usize), Vec<Read>>,
    pub(super) formal_reads: BTreeSet<(usize, usize)>,
    pub(super) unresolved_stores: BTreeSet<String>,
    abrupt: Option<&'static str>,
    /// (node, binding) of the stores that have run.
    stored: BTreeSet<(usize, usize)>,
    /// Names of functions declared in a block of the owner's own code.
    pub(super) block_functions: BTreeSet<String>,
    /// How often each name is bound in the formals.
    pub(super) formals: BTreeMap<String, usize>,
    pub(super) names_arguments: bool,
}

impl<'a, 'g> Scan<'a, 'g> {
    pub(super) fn new(parsed: &'a ParsedFile, owner: Node<'a>, graph: &'g JsGraph) -> Self {
        Scan {
            parsed,
            owner,
            graph,
            declared: declared_names(parsed, owner),
            cache: JsBindingCache::for_arg_follow(),
            ids: BTreeMap::new(),
            bindings: Vec::new(),
            stores: Vec::new(),
            reads: BTreeMap::new(),
            formal_reads: BTreeSet::new(),
            unresolved_stores: BTreeSet::new(),
            abrupt: None,
            stored: BTreeSet::new(),
            block_functions: BTreeSet::new(),
            formals: BTreeMap::new(),
            names_arguments: false,
        }
    }

    pub(super) fn run(&mut self) -> Result<(), &'static str> {
        let task = |step, formal| Task {
            step,
            nested: false,
            formal,
            formal_target: formal,
        };
        // Last in, first out: the formals are bound before the body runs.
        let mut pending = Vec::new();
        if let Some(body) = self.owner.child_by_field_name("body") {
            pending.push(task(Step::Visit(body), false));
        }
        let formals = self.owner.child_by_field_name("parameters");
        if let Some(formals) = formals {
            pending.push(task(Step::Visit(formals), true));
        }
        if let Some(formal) = self.owner.child_by_field_name("parameter") {
            pending.push(task(Step::Target(formal), true));
        }
        while let Some(task) = pending.pop() {
            let mut next = Vec::new();
            let mut inner = task;
            match task.step {
                Step::Visit(node) => self.visit(node, &mut inner, &mut next),
                Step::Target(node) => self.target(node, task, &mut next),
                Step::Store(node, logical) => self.store(node, logical, task),
                Step::Read(node) => self.read(node, task),
            }
            if let Some(reason) = self.abrupt {
                return Err(reason);
            }
            pending.extend(next.into_iter().rev().map(|step| Task {
                step,
                formal_target: inner.formal_target
                    && !(matches!(task.step, Step::Target(_)) && matches!(step, Step::Visit(_))),
                ..inner
            }));
        }
        Ok(())
    }

    /// The steps of `node`, in evaluation order; `task` is what they inherit.
    fn visit(&mut self, node: Node<'a>, task: &mut Task<'a>, next: &mut Vec<Step<'a>>) {
        let parsed = self.parsed;
        let kind = node.kind();
        if node.is_extra() || parsed.language.is_erased_type_boundary(node) {
            return;
        }
        if !task.nested {
            self.abrupt = self.abrupt_expression(node);
        }
        if is_name(kind) {
            if !is_declaration_name(node) {
                next.push(Step::Read(node));
            }
            return;
        }
        let field = |name| node.child_by_field_name(name);
        let nested_function = node.id() != self.owner.id()
            && (parsed
                .language
                .callable_boundary_node_types()
                .contains(&kind)
                || kind == "class_body");
        if nested_function {
            if !task.nested
                && matches!(
                    kind,
                    "function_declaration" | "generator_function_declaration"
                )
                && node.parent().and_then(|block| block.parent()) != Some(self.owner)
            {
                if let Some(name) = field("name") {
                    self.block_functions
                        .insert(parsed.node_text(&name).to_owned());
                }
            }
            task.nested = true;
            if kind == "arrow_function" && field("parameter").is_some() {
                next.extend(field("body").map(Step::Visit));
                return;
            }
        }
        match kind {
            "formal_parameters" => {
                for child in named(node) {
                    next.push(Step::Target(child));
                }
            }
            "variable_declarator" => {
                let Some(name) = field("name") else {
                    return;
                };
                let lexical = node
                    .parent()
                    .is_some_and(|d| d.kind() == "lexical_declaration");
                if let Some(value) = field("value") {
                    next.extend([Step::Visit(value), Step::Target(name)]);
                } else if lexical {
                    next.push(Step::Target(name));
                }
            }
            "for_in_statement" => {
                next.extend(field("value").map(Step::Visit));
                next.extend(field("right").map(Step::Visit));
                next.extend(field("left").map(Step::Target));
                next.extend(field("body").map(Step::Visit));
            }
            "catch_clause" => {
                next.extend(field("parameter").map(Step::Target));
                next.extend(field("body").map(Step::Visit));
            }
            "assignment_expression" | "augmented_assignment_expression" => {
                let (Some(left), Some(right)) = (field("left"), field("right")) else {
                    return;
                };
                let target = unwrap(left);
                let compound = kind == "augmented_assignment_expression";
                if is_name(target.kind()) {
                    let logical = compound
                        && field("operator")
                            .is_some_and(|o| matches!(parsed.node_text(&o), "&&=" | "||=" | "??="))
                        && is_the_statement(node);
                    next.extend(compound.then_some(Step::Read(target)));
                    next.extend([Step::Visit(right), Step::Store(target, logical)]);
                } else if matches!(target.kind(), "array_pattern" | "object_pattern") {
                    next.extend([Step::Visit(right), Step::Target(target)]);
                } else {
                    next.extend([Step::Visit(left), Step::Visit(right)]);
                }
            }
            "update_expression" => {
                let Some(argument) = field("argument") else {
                    return;
                };
                let target = unwrap(argument);
                if is_name(target.kind()) {
                    next.extend([Step::Read(target), Step::Store(target, false)]);
                } else {
                    next.push(Step::Visit(argument));
                }
            }
            "jsx_closing_element" => {}
            "jsx_opening_element" | "jsx_self_closing_element" => {
                // `<div>` names an element of the page, not a binding.
                let tag = field("name").filter(|tag| {
                    tag.kind() == "identifier"
                        && parsed
                            .node_text(tag)
                            .starts_with(|c: char| c.is_ascii_lowercase())
                });
                next.extend(
                    named(node)
                        .into_iter()
                        .filter(|&child| Some(child) != tag)
                        .map(Step::Visit),
                );
            }
            _ => next.extend(named(node).into_iter().map(Step::Visit)),
        }
    }

    fn target(&mut self, node: Node<'a>, task: Task<'a>, next: &mut Vec<Step<'a>>) {
        let field = |name| node.child_by_field_name(name);
        match node.kind() {
            kind if is_name(kind) => next.push(Step::Store(node, false)),
            "array_pattern" | "object_pattern" | "rest_pattern" => {
                next.extend(named(node).into_iter().map(Step::Target));
            }
            "pair_pattern" => {
                let key = field("key").filter(|key| key.kind() == "computed_property_name");
                next.extend(key.map(Step::Visit));
                next.extend(field("value").map(Step::Target));
            }
            "assignment_pattern" | "object_assignment_pattern" => {
                let left = field("left");
                let right = field("right").map(Step::Visit);
                if left.is_some_and(|n| {
                    matches!(
                        unwrap(n).kind(),
                        "member_expression" | "subscript_expression"
                    )
                }) {
                    // Evaluate the reference before the default; the member write has no local def.
                    next.extend(left.map(Step::Target));
                    next.extend(right);
                } else {
                    next.extend(right);
                    next.extend(left.map(Step::Target));
                }
            }
            "required_parameter" | "optional_parameter" => {
                if task.nested {
                    next.extend(
                        named(node)
                            .into_iter()
                            .filter(|n| n.kind() == "decorator")
                            .map(Step::Visit),
                    );
                }
                next.extend(field("value").map(Step::Visit));
                next.extend(field("pattern").map(Step::Target));
            }
            "parenthesized_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression"
            | "type_assertion" => next.push(Step::Target(unwrap(node))),
            "this" => {}
            _ => next.push(Step::Visit(node)),
        }
    }

    /// The binding that `name` at `node` denotes.
    fn resolve(&mut self, node: Node<'a>, name: &str) -> Binding {
        if !self.declared.contains(name) {
            return Binding::Outer;
        }
        match self.parsed.js_ts_binding_walk(node, name, &mut self.cache) {
            Walk::Found(scope, None) => {
                // The formals' own environment is the function's.
                let formals = self.owner.child_by_field_name("parameters");
                let scope = if Some(scope) == formals {
                    self.owner
                } else {
                    scope
                };
                let owner = self.owner.id();
                if std::iter::successors(Some(scope), Node::parent).any(|n| n.id() == owner) {
                    Binding::Local(self.binding(scope, name))
                } else {
                    Binding::Outer
                }
            }
            Walk::Unbound => Binding::Outer,
            Walk::Found(..) | Walk::Unchecked(_) => Binding::Unresolved,
        }
    }

    fn binding(&mut self, scope: Node<'a>, name: &str) -> usize {
        let key = (scope.id(), name.to_owned());
        *self.ids.entry(key).or_insert_with(|| {
            self.bindings.push(Facts {
                name: name.to_owned(),
                scope,
                uses: Vec::new(),
                nested_store: false,
                stores: Vec::new(),
            });
            self.bindings.len() - 1
        })
    }

    /// The node of the owner's own code at `node`; `None` in a nested function or class member.
    fn place(&self, node: Node<'_>, task: Task<'_>) -> Option<usize> {
        if task.nested {
            None
        } else if task.formal {
            Some(ENTRY)
        } else {
            self.graph.node_at(node.start_byte())
        }
    }

    fn read(&mut self, node: Node<'a>, task: Task<'a>) {
        let parsed = self.parsed;
        if !js_occurrence_is_reference(parsed, node, self.owner) {
            return;
        }
        let name = parsed.node_text(&node);
        if name == "arguments" {
            self.names_arguments = true;
        }
        let binding = self.resolve(node, name);
        let place = self.place(node, task);
        let mut behind = false;
        if let (Binding::Local(binding), Some(place)) = (binding, place) {
            behind = self.stored.contains(&(place, binding));
            self.bindings[binding].uses.push(node.start_byte());
            if !behind && self.tdz_read(binding, node) {
                self.abrupt = Some("tdz_read");
            }
            if task.formal {
                self.formal_reads.insert((binding, line(node)));
            }
        }
        // A read in the formals is none of the body's.
        if task.formal && !task.nested {
            return;
        }
        let key = (name.to_owned(), line(node));
        self.reads.entry(key).or_default().push(Read {
            node: place,
            binding,
            behind,
        });
    }

    fn store(&mut self, node: Node<'a>, logical: bool, task: Task<'a>) {
        let parsed = self.parsed;
        if !js_occurrence_is_reference(parsed, node, self.owner) {
            return;
        }
        let name = parsed.node_text(&node).to_owned();
        let formal = task.formal_target && !task.nested;
        let binding = if formal {
            *self.formals.entry(name.clone()).or_default() += 1;
            Binding::Local(self.binding(self.owner, &name))
        } else {
            self.resolve(node, &name)
        };
        if binding == Binding::Unresolved {
            self.unresolved_stores.insert(name.clone());
        }
        let Some(place) = self.place(node, task) else {
            if let Binding::Local(binding) = binding {
                self.bindings[binding].nested_store = true;
            }
            return;
        };
        if let Binding::Local(binding) = binding {
            if !formal && self.const_write(binding, node) {
                self.abrupt = Some("const_write");
            }
            self.stored.insert((place, binding));
            self.bindings[binding].uses.push(node.start_byte());
            self.bindings[binding].stores.push(self.stores.len());
        }
        // The formal itself is bound at entry; a store inside a default is like any other.
        let top = match self.graph.nodes.get(place) {
            Some(syntax) if place != ENTRY => syntax.start..syntax.end,
            _ => self
                .owner
                .child_by_field_name("parameters")
                .or_else(|| self.owner.child_by_field_name("parameter"))
                .map_or(0..0, |formals| formals.byte_range()),
        };
        let sure = !logical && !is_skippable(parsed, node, top);
        self.stores.push(Own {
            store: Store {
                byte: node.start_byte(),
                line: line(node),
                node: place,
                sure,
            },
            name,
            binding,
            logical,
        });
    }
}

/// Whether the store at `name` may be skipped while its node, the bytes `top`, runs.
fn is_skippable(parsed: &ParsedFile, name: Node<'_>, top: Range<usize>) -> bool {
    let mut child = name;
    while child.byte_range() != top {
        let Some(parent) = child.parent() else {
            return false;
        };
        let is = |field| parent.child_by_field_name(field) == Some(child);
        let operator = || {
            let operator = parent.child_by_field_name("operator");
            operator.map_or("", |o| parsed.node_text(&o))
        };
        let skips = match parent.kind() {
            "binary_expression" => matches!(operator(), "&&" | "||" | "??") && is("right"),
            "ternary_expression" => is("consequence") || is("alternative"),
            // The default of a pattern element or formal.
            "assignment_pattern" | "object_assignment_pattern" => is("right"),
            "required_parameter" | "optional_parameter" => is("value"),
            "augmented_assignment_expression" => matches!(operator(), "&&=" | "||=" | "??="),
            "call_expression" => is("arguments") && chain_is_optional(parent),
            "subscript_expression" => is("index") && chain_is_optional(parent),
            _ => false,
        };
        if skips {
            return true;
        }
        child = parent;
    }
    false
}

/// Whether a `?.` stands in the chain that ends at this call or index. Parentheses end a chain.
fn chain_is_optional(mut node: Node<'_>) -> bool {
    loop {
        let mut cursor = node.walk();
        if node
            .children(&mut cursor)
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
        {
            return true;
        }
        let next = match node.kind() {
            "call_expression" => node.child_by_field_name("function"),
            "member_expression" | "subscript_expression" => node.child_by_field_name("object"),
            "non_null_expression" => node.named_child(0),
            _ => None,
        };
        let Some(next) = next else {
            return false;
        };
        node = next;
    }
}

fn is_name(kind: &str) -> bool {
    matches!(
        kind,
        "identifier"
            | "undefined"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
    )
}

/// The name a function or class is declared with.
fn is_declaration_name(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.child_by_field_name("name") == Some(node)
            && matches!(
                parent.kind(),
                "function_declaration"
                    | "generator_function_declaration"
                    | "function_expression"
                    | "generator_function"
                    | "class_declaration"
                    | "class"
            )
    })
}

/// An expression under parentheses and TypeScript wrappers.
fn unwrap(mut node: Node<'_>) -> Node<'_> {
    loop {
        let mut cursor = node.walk();
        let mut parts = node.named_children(&mut cursor).filter(|c| !c.is_extra());
        let inner = match node.kind() {
            "parenthesized_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression" => parts.next(),
            "type_assertion" => parts.last(),
            _ => None,
        };
        match inner {
            Some(inner) => node = inner,
            None => return node,
        }
    }
}

/// An expression that is a whole statement. In parentheses it is none.
fn is_the_statement(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.kind() == "expression_statement")
}

/// Every name that a declaration under `owner` binds.
fn declared_names(parsed: &ParsedFile, owner: Node<'_>) -> BTreeSet<String> {
    let mut names = Vec::new();
    let mut pending = vec![owner];
    while let Some(node) = pending.pop() {
        let field = match node.kind() {
            "formal_parameters" => Some(node),
            "arrow_function" | "catch_clause" => node.child_by_field_name("parameter"),
            "variable_declarator"
            | "function_declaration"
            | "generator_function_declaration"
            | "function_expression"
            | "generator_function"
            | "class_declaration"
            | "abstract_class_declaration"
            | "class"
            | "enum_declaration"
            | "internal_module"
            | "import_alias" => node.child_by_field_name("name"),
            "for_in_statement" => node.child_by_field_name("left"),
            _ => None,
        };
        if let Some(field) = field {
            parsed.js_ts_pattern_bound_names(field, &mut names);
        }
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    names.into_iter().collect()
}

/// The named children that are no comments.
fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

fn line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}
