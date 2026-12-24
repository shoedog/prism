//! Level 2. Read declarations and calls in source order, restoring bindings at
//! scope exit. Calls retain table IDs, so neither lookup nor target extraction
//! walks the file again. Class members can have a later out-of-class definition.

use crate::ast::ParsedFile;
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

#[path = "c_dispatch_table/syntax.rs"]
mod syntax;
use syntax::{callee, children, declarator, field, Selection, Targets, Types};

type Span = (usize, usize);
type Member<'a> = (&'a str, &'a str);

#[derive(Clone, Copy, PartialEq)]
enum Value {
    Unknown,
    Function,
    Table(usize),
}

#[derive(Clone, Copy)]
struct Binding {
    local: bool,
    value: Value,
}

#[derive(Default)]
pub(super) struct DispatchTables<'a> {
    invalidated: HashSet<usize>,
    tables: Vec<Targets<'a>>,
    calls: HashMap<Span, (usize, Option<Selection<'a>>)>,
}

struct Walk<'a, 'k> {
    parsed: &'a ParsedFile,
    known: &'k BTreeSet<String>,
    index: DispatchTables<'a>,
    visible: HashMap<&'a str, Binding>,
    undo: Vec<(&'a str, Option<Binding>)>,
    members: HashMap<Member<'a>, Value>,
    pending: Vec<(Span, Member<'a>, Value, Option<Selection<'a>>)>,
    classes_with_clear_lookup: HashSet<&'a str>,
    types: Types<'a>,
}

impl<'a> DispatchTables<'a> {
    pub(super) fn new(parsed: &'a ParsedFile, known: &BTreeSet<String>) -> Self {
        let root = parsed.tree.root_node();
        if root.end_byte() != parsed.source.len() {
            return Self::default();
        }
        let mut walk = Walk {
            parsed,
            known,
            index: Self::default(),
            visible: HashMap::new(),
            undo: Vec::new(),
            members: HashMap::new(),
            pending: Vec::new(),
            classes_with_clear_lookup: HashSet::new(),
            types: Types::new(parsed.language),
        };
        walk.visit(root, false, None, false);
        for (span, member, global, field) in walk.pending {
            let value = walk.members.get(&member).copied().unwrap_or_else(|| {
                if walk.classes_with_clear_lookup.contains(member.0) {
                    global
                } else {
                    Value::Unknown
                }
            });
            walk.index.record(span, value, field);
        }
        walk.index
    }

    fn record(&mut self, span: Span, value: Value, field: Option<Selection<'a>>) {
        if let Value::Table(id) = value {
            self.calls.insert(span, (id, field));
        }
    }

    pub(super) fn targets(&self, span: Span) -> impl Iterator<Item = &'a str> + '_ {
        self.calls
            .get(&span)
            .filter(|(id, _)| !self.invalidated.contains(id))
            .into_iter()
            .flat_map(|&(id, field)| self.tables[id].for_call(field).iter().copied())
    }
}

impl<'a> Walk<'a, '_> {
    fn visit(&mut self, node: Node<'a>, local: bool, owner: Option<&'a str>, conditional: bool) {
        let kind = node.kind();
        let scope = matches!(
            kind,
            "function_definition"
                | "compound_statement"
                | "for_statement"
                | "if_statement"
                | "switch_statement"
                | "while_statement"
                | "catch_clause"
        );
        let restore_types = (scope || kind == "field_declaration_list" && self.types.cpp())
            .then(|| self.types.enter_scope());
        self.visit_node(node, local, owner, conditional, scope);
        if let Some(restore) = restore_types {
            self.types.exit_scope(restore);
        }
    }

    fn visit_node(
        &mut self,
        node: Node<'a>,
        local: bool,
        mut owner: Option<&'a str>,
        conditional: bool,
        scope: bool,
    ) {
        let kind = node.kind();
        let restore = self.undo.len();
        match kind {
            "ERROR"
            | "namespace_definition"
            | "template_declaration"
            | "lambda_expression"
            | "for_range_loop" => return,
            "preproc_if" if field(node, "condition").is_some_and(|n| self.text(n) == "0") => {
                if let Some(other) = field(node, "alternative") {
                    self.visit(other, local, owner, conditional);
                }
                return;
            }
            "field_declaration_list" => {
                let Some(class) = node.parent() else { return };
                if !self.types.cpp() {
                    // C introduces member type tags in the surrounding scope.
                    for ty in children(node).filter_map(|member| field(member, "type")) {
                        self.visit(ty, local, owner, conditional);
                    }
                    return;
                }
                if local || owner.is_some() {
                    return;
                }
                owner = field(class, "name").map(|name| self.text(name));
                if !conditional && !children(class).any(|n| n.kind() == "base_class_clause") {
                    self.classes_with_clear_lookup.extend(owner);
                }
            }
            "struct_specifier" | "union_specifier" | "class_specifier" => {
                self.types.record(self.parsed, node, conditional);
            }
            "type_definition" => {
                if let Some(ty) = field(node, "type") {
                    self.visit(ty, local, owner, conditional);
                    self.types.typedef(self.parsed, node, ty, conditional);
                    for child in children(node).filter(|&child| child != ty) {
                        self.visit(child, local, owner, conditional);
                    }
                }
                return;
            }
            "function_definition" => {
                let Some(decl) = field(node, "declarator") else {
                    return;
                };
                let Some((name, _, params)) = declarator(decl) else {
                    return;
                };
                if name.kind() == "qualified_identifier" {
                    let Some((class, _)) = self.qualified(name) else {
                        return;
                    };
                    owner = Some(class);
                } else if owner.is_none() {
                    self.bind(self.text(name), Value::Function, local);
                }
                let restore = self.undo.len();
                for param in params.into_iter().flat_map(children) {
                    if let Some(ty) = field(param, "type") {
                        self.visit(ty, true, owner, conditional);
                    }
                    self.parameter(param);
                }
                if let Some(body) = field(node, "body") {
                    self.visit(body, true, owner, conditional);
                }
                self.restore(restore);
                return;
            }
            "declaration" | "field_declaration" => {
                self.declare(node, local, owner, conditional);
                return;
            }
            "alias_declaration" => {
                if let Some(name) = field(node, "name") {
                    self.bind(self.text(name), Value::Unknown, local);
                    self.types.alias(self.parsed, node, name, conditional);
                }
            }
            "using_declaration" => {
                if let Some((_, name)) = children(node).find_map(|n| self.qualified(n)) {
                    self.bind(name, Value::Unknown, local);
                    self.types.hide(name);
                }
            }
            "catch_clause" => {
                for param in field(node, "parameters").into_iter().flat_map(children) {
                    self.parameter(param);
                }
            }
            "preproc_def" | "preproc_function_def" => {
                if let Some(name) = field(node, "name") {
                    self.bind(self.text(name), Value::Unknown, local);
                    self.types.hide(self.text(name));
                }
            }
            "assignment_expression" if owner.is_none() => {
                if let Some(name) = field(node, "left").filter(|n| n.kind() == "identifier") {
                    if let Some(Binding {
                        value: Value::Table(id),
                        ..
                    }) = self.visible.get(self.text(name))
                    {
                        self.index.invalidated.insert(*id);
                    }
                }
            }
            "call_expression" if !conditional => self.call(node, owner),
            _ => {}
        }
        let branch = matches!(
            kind,
            "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_elifdef"
        );
        for child in children(node) {
            self.visit(child, local || scope, owner, conditional || branch);
        }
        if scope {
            self.restore(restore);
        }
    }

    fn bind(&mut self, name: &'a str, value: Value, local: bool) {
        let prior = self.visible.insert(name, Binding { local, value });
        if local {
            self.undo.push((name, prior));
        }
    }

    fn restore(&mut self, to: usize) {
        while self.undo.len() > to {
            let (name, prior) = self.undo.pop().unwrap();
            match prior {
                Some(binding) => {
                    self.visible.insert(name, binding);
                }
                None => {
                    self.visible.remove(name);
                }
            }
        }
    }

    fn parameter(&mut self, node: Node<'a>) {
        let name = if node.kind() == "identifier" {
            Some(node)
        } else {
            field(node, "declarator")
                .and_then(declarator)
                .map(|(name, _, _)| name)
        };
        if let Some(name) = name {
            self.bind(self.text(name), Value::Unknown, true);
        }
    }

    fn table(&mut self, initializer: Option<Node<'a>>, shape: &str, row: Option<usize>) -> Value {
        let Some(targets) = initializer.and_then(|node| {
            Targets::read(node, shape, self.types.layout(row), self.parsed, |name| {
                self.known.contains(name)
                    && self
                        .visible
                        .get(name)
                        .is_none_or(|b| b.value == Value::Function)
            })
        }) else {
            return Value::Unknown;
        };
        let value = Value::Table(self.index.tables.len());
        self.index.tables.push(targets);
        value
    }

    fn call(&mut self, call: Node<'a>, owner: Option<&'a str>) {
        let Some((base, selected)) = field(call, "function")
            .filter(|n| !n.has_error())
            .and_then(callee)
        else {
            return;
        };
        let span = (call.start_byte(), call.end_byte());
        let selected = selected.map(|(n, indexed)| (self.text(n), indexed));
        if let Some(key) = self.qualified(base) {
            if !self.visible.get(key.0).is_some_and(|b| b.local) {
                self.pending.push((span, key, Value::Unknown, selected));
            }
        } else if base.kind() == "identifier" {
            let name = self.text(base);
            let binding = self.visible.get(name);
            let value = binding.map_or(Value::Unknown, |b| b.value);
            if let Some(owner) = owner.filter(|_| !binding.is_some_and(|b| b.local)) {
                self.pending.push((span, (owner, name), value, selected));
            } else {
                self.index.record(span, value, selected);
            }
        }
    }

    fn text(&self, node: Node<'a>) -> &'a str {
        self.parsed.source.get(node.byte_range()).unwrap_or("")
    }

    fn qualified(&self, node: Node<'a>) -> Option<Member<'a>> {
        if node.kind() != "qualified_identifier" {
            return None;
        }
        let scope = field(node, "scope").filter(|n| n.kind() == "namespace_identifier")?;
        let name = field(node, "name").filter(|n| n.kind() == "identifier")?;
        Some((self.text(scope), self.text(name)))
    }
}
