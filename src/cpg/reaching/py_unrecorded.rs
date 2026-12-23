//! Python writes that no kill can stand for (Refs #1085, #1118 review 2), a label-only belt.
//!
//! A name's older defs look alive across a write that the producer records no def for, or whose def
//! no CFG node carries. By name and owner-wide, without an order proof, the owner's pairs of such a
//! name take neither `exact` nor `sameline` (`py_bind::Binds::withhold`); `killed` stays.
//!
//! The closed list, found by asking the producer about each binding construct of the language:
//! a `with .. as` target other than a bare name (tuple, list, starred, parenthesized; `async with`
//! too), a `match` capture, a `type` alias, a walrus in the header of a nested definition or lambda
//! (it has a def, but the header is no statement of the CFG), and a nested callable that declares the
//! name `nonlocal` and writes it.
//!
//! Not in it: `del` and an annotated star formal, which have no def either but put no value between a
//! def and a read; a nested `def` or `class` name, a known limit (on seven corpora it would take
//! about 50 labels, and of the 39 pairs a bytecode oracle graded, 0 were wrong); and `with .. as x`,
//! which has a def but no node of its own (a `with` header is no statement of the CFG): it kills
//! nothing, or only from the header of an enclosing `if`, loop or `try`.
use super::DefSite;
use crate::ast::python::header_defs::python_target_identifiers;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// Per def of `owner`, whether its name has such a write; `None` when no def has.
pub(super) fn mask(parsed: &ParsedFile, owner: Node<'_>, defs: &[DefSite]) -> Option<Vec<bool>> {
    if parsed.language != Language::Python {
        return None;
    }
    let scope = Scope::new(parsed, parsed.unwrap_decorated(owner))?;
    let mut names = scope.unrecorded.clone();
    let source = &parsed.source[owner.start_byte()..owner.end_byte()];
    if source.contains("nonlocal") {
        for nested in &scope.nested {
            nested.escaping(defs, &mut names);
        }
    }
    if names.is_empty() {
        return None;
    }
    // A nested function's own local of the same name is another variable.
    let mut shadows = Vec::new();
    for nested in &scope.nested {
        nested.shadows(&names, defs, &mut shadows);
    }
    let mask: Vec<bool> = defs
        .iter()
        .map(|def| {
            let base = def.path.base.as_str();
            names.contains(base)
                && !shadows
                    .iter()
                    .any(|(name, body)| *name == base && body.contains(&def.start_byte))
        })
        .collect();
    mask.contains(&true).then_some(mask)
}

/// A function or class body and what it does to its names.
struct Scope<'p> {
    body: std::ops::Range<usize>,
    is_class: bool,
    formals: BTreeSet<String>,
    /// Names it binds by a construct of the closed list.
    unrecorded: BTreeSet<&'p str>,
    /// Names of its nested `def`s and classes: locals of this scope, outside the list.
    definitions: BTreeSet<&'p str>,
    nonlocal: BTreeSet<&'p str>,
    nested: Vec<Scope<'p>>,
}

impl<'p> Scope<'p> {
    fn new(parsed: &'p ParsedFile, definition: Node<'_>) -> Option<Self> {
        let body = definition.child_by_field_name("body")?;
        let is_class = definition.kind() == "class_definition";
        let mut scope = Scope {
            body: body.byte_range(),
            is_class,
            formals: BTreeSet::new(),
            unrecorded: BTreeSet::new(),
            definitions: BTreeSet::new(),
            nonlocal: BTreeSet::new(),
            nested: Vec::new(),
        };
        if !is_class {
            scope.formals = parsed
                .function_parameter_names(&definition)
                .into_iter()
                .collect();
        }
        scope.walk(parsed, body);
        Some(scope)
    }

    fn walk(&mut self, parsed: &'p ParsedFile, node: Node<'_>) {
        match node.kind() {
            "function_definition" | "class_definition" | "lambda" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.definitions.insert(parsed.node_text(&name));
                }
                let body = node.child_by_field_name("body");
                for part in named(node).into_iter().filter(|c| Some(*c) != body) {
                    self.header(parsed, part);
                }
                if node.kind() != "lambda" {
                    self.nested.extend(Scope::new(parsed, node));
                }
                return;
            }
            "decorator" => return self.header(parsed, node),
            "with_clause" => self.with_targets(parsed, node),
            "case_pattern" => return self.captures(parsed, node),
            // `type(x).a = v` and `type[x] = v` parse as this statement too, and bind no name.
            "type_alias_statement" => {
                let mut name = node.child_by_field_name("left");
                while let Some(outer) = name.filter(|n| n.kind() != "identifier") {
                    name = matches!(outer.kind(), "type" | "generic_type" | "subscript")
                        .then(|| outer.named_child(0))
                        .flatten();
                }
                self.unrecorded
                    .extend(name.map(|name| parsed.node_text(&name)));
            }
            "nonlocal_statement" => {
                self.nonlocal
                    .extend(named(node).iter().map(|name| parsed.node_text(name)));
                return;
            }
            _ => {}
        }
        for child in named(node) {
            self.walk(parsed, child);
        }
    }

    /// The walruses of a nested definition's header, which bind here; a lambda's body binds its own.
    fn header(&mut self, parsed: &'p ParsedFile, node: Node<'_>) {
        if node.kind() == "named_expression" {
            let name = node.child_by_field_name("name");
            self.unrecorded
                .extend(name.map(|name| parsed.node_text(&name)));
        }
        let deferred = (node.kind() == "lambda")
            .then(|| node.child_by_field_name("body"))
            .flatten();
        for child in named(node).into_iter().filter(|c| Some(*c) != deferred) {
            self.header(parsed, child);
        }
    }

    fn with_targets(&mut self, parsed: &'p ParsedFile, node: Node<'_>) {
        if node.kind() == "as_pattern_target" {
            let target = node.named_child(0).unwrap_or(node);
            if target.kind() != "identifier" {
                let names = python_target_identifiers(target);
                self.unrecorded
                    .extend(names.iter().map(|name| parsed.node_text(name)));
            }
            return;
        }
        for child in named(node) {
            self.with_targets(parsed, child);
        }
    }

    /// The names a `case` pattern captures. A dotted name of several parts is a value, the first name
    /// of a class pattern is the class, that of a keyword pattern the attribute.
    fn captures(&mut self, parsed: &'p ParsedFile, node: Node<'_>) {
        let children = named(node);
        let skip = match node.kind() {
            "class_pattern" | "keyword_pattern" => 1,
            "dotted_name" if children.len() > 1 => return,
            _ => 0,
        };
        if node.kind() == "identifier" {
            self.unrecorded.insert(parsed.node_text(&node));
        }
        for child in children.into_iter().skip(skip) {
            self.captures(parsed, child);
        }
    }

    /// Whether this scope itself writes `name`: a construct of the list, a nested definition or a
    /// recorded def.
    fn writes(&self, name: &str, defs: &[DefSite]) -> bool {
        let recorded = |def: &DefSite| {
            !def.alias_derived
                && def.path.fields.is_empty()
                && def.path.base == name
                && self.body.contains(&def.start_byte)
                && !self
                    .nested
                    .iter()
                    .any(|nested| nested.body.contains(&def.start_byte))
        };
        self.unrecorded.contains(name)
            || self.definitions.contains(name)
            || defs.iter().any(recorded)
    }

    /// Whether `name` is a local of this function.
    fn binds(&self, name: &str, defs: &[DefSite]) -> bool {
        !self.is_class
            && !self.nonlocal.contains(name)
            && (self.formals.contains(name) || self.writes(name, defs))
    }

    /// The names of enclosing functions that this scope or one nested in it writes.
    fn escaping(&self, defs: &[DefSite], out: &mut BTreeSet<&'p str>) {
        for name in &self.nonlocal {
            if self.writes(name, defs) {
                out.insert(name);
            }
        }
        let mut inner = BTreeSet::new();
        for nested in &self.nested {
            nested.escaping(defs, &mut inner);
        }
        out.extend(inner.into_iter().filter(|name| !self.binds(name, defs)));
    }

    /// The bodies in which a name of `names` is a nested function's local.
    fn shadows(
        &self,
        names: &BTreeSet<&'p str>,
        defs: &[DefSite],
        out: &mut Vec<(&'p str, std::ops::Range<usize>)>,
    ) {
        for name in names {
            if self.binds(name, defs) {
                out.push((name, self.body.clone()));
            }
        }
        for nested in &self.nested {
            nested.shadows(names, defs, out);
        }
    }
}

fn named<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}
