//! Python writes that no kill can stand for (Refs #1085, #1118 review 2), a label-only belt.
//!
//! A name's older defs look alive across a write that the producer records no def for, or whose def
//! no CFG node carries. By name and owner-wide, the owner's pairs of such a name take neither `exact`
//! nor `sameline` (`py_bind::Binds::withhold`); `killed` stays. A pair the construct cannot come
//! between keeps its label (`Belt::apart`, the shape of Go rule O): the def starts after the construct
//! or the read ends before it, and no loop holds the construct with either. A nested `nonlocal` writer
//! has no such proof, for a call can run it anywhere.
//!
//! The closed list, found by asking the producer about each binding construct of the language:
//! a `with .. as` target other than a bare name (tuple, list, starred, parenthesized; `async with`
//! too), a `match` capture, a `type` alias, a walrus in the header of a nested definition, a lambda or
//! a `with` (it has a def, but the header is no statement of the CFG), a walrus in a generator (it runs
//! when the generator is consumed, #1126), and a nested callable that declares the name `nonlocal` and
//! writes it. A generator that a listed builtin consumes on the spot (`any(..)`, `deferred.rs`) runs in
//! its statement. For one that does not, an order is proved only for a read before it exists; a pair
//! inside the generator is left alone. Such a walrus also stands against every name when its target has a
//! second spelling (`Spelling`: NFKC, class-private mangling), and against a name that has one.
//!
//! Not in it: `del` and an annotated star formal, which have no def either but put no value between a
//! def and a read; a nested `def` or `class` name, a known limit (on seven corpora it would take
//! about 50 labels, and of the 39 pairs a bytecode oracle graded, 0 were wrong); and `with .. as x`,
//! which has a def but no node of its own (a `with` header is no statement of the CFG): it kills
//! nothing, or only from the header of an enclosing `if`, loop or `try`.
//!
//! Known limit: the scope a nested `nonlocal` writer hits is read from formals and recorded defs, by raw
//! spelling. An annotated splat, a bare annotation, a `del` or a lambda's walrus of the name in a
//! function in between, a non-ASCII or mangled spelling and `__class__` are misread. None of them
//! stands beside one of the 121 `nonlocal` names of the seven corpora.
use super::py_nested_header::Spelling;
use super::DefSite;
use crate::ast::python::deferred::{runs_on_the_spot, type_alias_name};
use crate::ast::python::header_defs::python_target_identifiers;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use tree_sitter::Node;

/// Where a construct binds, as bytes and as the line it starts on.
#[derive(Clone, Copy)]
struct Place {
    start: usize,
    end: usize,
    line: usize,
    /// The generator around it that may run at any time after it is made.
    deferred: Option<Turn>,
    /// It runs later and its target has a second spelling, so it may write any name.
    any_name: bool,
}

/// A generator: what stands in it runs in one turn, whenever that is.
#[derive(Clone, Copy)]
struct Turn {
    start: usize,
    end: usize,
    first_line: usize,
    last_line: usize,
}

impl Turn {
    fn holds(&self, def: usize, use_line: usize) -> bool {
        (self.start..self.end).contains(&def)
            && (self.first_line..=self.last_line).contains(&use_line)
    }
}

/// The writes behind one name: any place at any time (`None`), or these constructs.
type Writes = Option<Vec<Place>>;

/// What the defs of an owner lose to writes without a kill.
pub(super) struct Belt {
    /// Per def, its start and the writes of its name; `None` when it has none.
    defs: Vec<Option<(usize, Writes)>>,
    /// Loops of the owner, comprehensions included: bytes and lines.
    loops: Vec<(Range<usize>, RangeInclusive<usize>)>,
    /// Lines of generators and lambdas, whose reads may run later than their place says.
    deferred: Vec<RangeInclusive<usize>>,
}

impl Belt {
    /// Whether def `index` keeps no `exact` or `sameline` into a read on `use_line`.
    pub(super) fn holds(&self, index: usize, use_line: usize) -> bool {
        match &self.defs[index] {
            None => false,
            Some((_, None)) => true,
            Some((def, Some(places))) => places
                .iter()
                .any(|place| !self.apart(*place, *def, use_line)),
        }
    }

    /// Whether the construct cannot run between the def and the read: they are in source order with
    /// it on the outside, and no loop holds it together with either.
    fn apart(&self, place: Place, def: usize, use_line: usize) -> bool {
        // The generator's own write and read: when it runs does not matter to them.
        if place.deferred.is_some_and(|turn| turn.holds(def, use_line)) {
            return true;
        }
        let read_first =
            use_line < place.line && !self.deferred.iter().any(|lines| lines.contains(&use_line));
        (read_first || (def >= place.end && place.deferred.is_none()))
            && !self.loops.iter().any(|(bytes, lines)| {
                bytes.contains(&place.start) && (bytes.contains(&def) || lines.contains(&use_line))
            })
    }
}

/// The belt of `owner`; `None` when no def has a write of the list.
pub(super) fn belt(parsed: &ParsedFile, owner: Node<'_>, defs: &[DefSite]) -> Option<Belt> {
    if parsed.language != Language::Python {
        return None;
    }
    let scope = Scope::new(parsed, parsed.unwrap_decorated(owner))?;
    let mut anywhere = BTreeSet::new();
    let source = &parsed.source[owner.start_byte()..owner.end_byte()];
    if source.contains("nonlocal") {
        for nested in &scope.nested {
            nested.escaping(defs, &mut anywhere);
        }
    }
    let mut names = anywhere.clone();
    names.extend(scope.unrecorded.keys());
    if names.is_empty() {
        return None;
    }
    // A nested function's own local of the same name is another variable.
    let mut shadows = Vec::new();
    for nested in &scope.nested {
        nested.shadows(&names, defs, &mut shadows);
    }
    let spelling = Spelling::at(owner);
    let written = |base: &str| {
        let twin = spelling.has_a_twin(base);
        let all = scope.unrecorded.iter().flat_map(|(name, places)| {
            let of_name = *name == base;
            let may = move |p: &&Place| of_name || p.any_name || (twin && p.deferred.is_some());
            places.iter().filter(may)
        });
        all.copied().collect::<Vec<_>>()
    };
    let writes = |def: &DefSite| {
        let base = def.path.base.as_str();
        let shadowed = shadows
            .iter()
            .any(|(name, body)| *name == base && body.contains(&def.start_byte));
        let places = Some(written(base)).filter(|_| !anywhere.contains(base));
        let none = places.as_ref().is_some_and(Vec::is_empty);
        (!none && !shadowed).then_some((def.start_byte, places))
    };
    let defs: Vec<_> = defs.iter().map(writes).collect();
    if defs.iter().all(Option::is_none) {
        return None;
    }
    let mut belt = Belt {
        defs,
        loops: Vec::new(),
        deferred: Vec::new(),
    };
    let mut stack = vec![owner];
    while let Some(node) = stack.pop() {
        let lines = node.start_position().row + 1..=node.end_position().row + 1;
        match node.kind() {
            "for_statement"
            | "while_statement"
            | "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension" => belt.loops.push((node.byte_range(), lines)),
            "generator_expression" => {
                belt.deferred.push(lines.clone());
                belt.loops.push((node.byte_range(), lines));
            }
            "lambda" => belt.deferred.push(lines),
            _ => {}
        }
        stack.extend(named(node));
    }
    Some(belt)
}

impl Place {
    fn of(node: Node<'_>) -> Self {
        Self {
            start: node.start_byte(),
            end: node.end_byte(),
            line: node.start_position().row + 1,
            deferred: None,
            any_name: false,
        }
    }

    /// The whole statement around `node`: a construct inside an expression may run before what stands
    /// to its left (`x if g(lambda a=(x := 1): a) else z`). Of a definition only the header binds.
    fn statement(node: Node<'_>) -> Self {
        let mut top = node;
        while let Some(parent) = top.parent().filter(|p| p.kind() != "block") {
            top = parent;
        }
        let mut place = Self::of(top);
        let definition = top.child_by_field_name("definition").unwrap_or(top);
        if matches!(
            definition.kind(),
            "function_definition" | "class_definition"
        ) {
            if let Some(body) = definition.child_by_field_name("body") {
                place.end = body.start_byte();
            }
        }
        place
    }
}

/// A function or class body and what it does to its names.
struct Scope<'p> {
    body: Range<usize>,
    is_class: bool,
    formals: BTreeSet<String>,
    /// Names it binds by a construct of the closed list, and where.
    unrecorded: BTreeMap<&'p str, Vec<Place>>,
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
            unrecorded: BTreeMap::new(),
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
                let place = Place::statement(node);
                for part in named(node).into_iter().filter(|c| Some(*c) != body) {
                    self.header(parsed, part, place);
                }
                if node.kind() != "lambda" {
                    self.nested.extend(Scope::new(parsed, node));
                }
                return;
            }
            "decorator" => return self.header(parsed, node, Place::statement(node)),
            "with_clause" => {
                let place = Place::of(node);
                self.with_targets(parsed, node, place);
                self.header(parsed, node, place);
            }
            "case_pattern" => return self.captures(parsed, node, Place::of(node)),
            "type_alias_statement" => {
                if let Some(name) = type_alias_name(node) {
                    self.write(parsed, name, Place::of(node));
                }
            }
            "generator_expression" if writes_later(parsed, node) => {
                self.header(parsed, node, Place::statement(node));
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

    fn write(&mut self, parsed: &'p ParsedFile, name: Node<'_>, place: Place) {
        let places = self.unrecorded.entry(parsed.node_text(&name)).or_default();
        places.push(place);
    }

    /// The walruses of a deferred generator or of the header of a nested definition or a `with`, which
    /// bind here; a lambda's body binds its own.
    fn header(&mut self, parsed: &'p ParsedFile, node: Node<'_>, mut place: Place) {
        if node.kind() == "generator_expression" && writes_later(parsed, node) {
            place.deferred = Some(Turn {
                start: node.start_byte(),
                end: node.end_byte(),
                first_line: node.start_position().row + 1,
                last_line: node.end_position().row + 1,
            });
        }
        if node.kind() == "named_expression" {
            if let Some(name) = node.child_by_field_name("name") {
                let twin = Spelling::at(name).has_a_twin(parsed.node_text(&name));
                let any_name = twin && place.deferred.is_some();
                self.write(parsed, name, Place { any_name, ..place });
            }
        }
        let deferred = (node.kind() == "lambda")
            .then(|| node.child_by_field_name("body"))
            .flatten();
        for child in named(node).into_iter().filter(|c| Some(*c) != deferred) {
            self.header(parsed, child, place);
        }
    }

    fn with_targets(&mut self, parsed: &'p ParsedFile, node: Node<'_>, place: Place) {
        if node.kind() == "as_pattern_target" {
            let target = node.named_child(0).unwrap_or(node);
            if target.kind() != "identifier" {
                for name in python_target_identifiers(target) {
                    self.write(parsed, name, place);
                }
            }
            return;
        }
        for child in named(node) {
            self.with_targets(parsed, child, place);
        }
    }

    /// The names a `case` pattern captures. A dotted name of several parts is a value, the first name
    /// of a class pattern is the class, that of a keyword pattern the attribute.
    fn captures(&mut self, parsed: &'p ParsedFile, node: Node<'_>, place: Place) {
        let children = named(node);
        let skip = match node.kind() {
            "class_pattern" | "keyword_pattern" => 1,
            "dotted_name" if children.len() > 1 => return,
            _ => 0,
        };
        if node.kind() == "identifier" {
            self.write(parsed, node, place);
        }
        for child in children.into_iter().skip(skip) {
            self.captures(parsed, child, place);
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
        self.unrecorded.contains_key(name)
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
        out: &mut Vec<(&'p str, Range<usize>)>,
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

/// Whether the generator `node` holds a walrus and may run after its statement.
fn writes_later(parsed: &ParsedFile, node: Node<'_>) -> bool {
    parsed.node_text(&node).contains(":=") && !runs_on_the_spot(parsed, node)
}

fn named<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}
