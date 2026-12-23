//! The pair certificate of a Python owner (Refs #1085, S4.1): may a pair (definition of a name, line that
//! uses it) take a label from the owner's graph (`py_owner`)?
//!
//! The graph orders statements, so it speaks for a pair only when both ends are what the producer takes them
//! for. All of these must hold for the name N, the definition's byte and the use's line:
//! - P1 both ends are the bare name, no field and no index;
//! - P2 the definition is a formal or a store of N by a statement of the owner itself;
//! - P3 that statement stores N once;
//! - P4 N is not the name of a nested `def`, whose binding the producer does not record;
//! - P5 no identifier of the owner is outside ASCII (Python compares NFKC forms) and N is not spelled
//!   `__..` or `_..__..` (it may be the mangled form of another name);
//! - P6 the line reads N, and every read of it there is evaluated by the owner itself, at that point;
//! - P7 no read of N on the line comes after a store of N in the same statement;
//! - P8 the solver's definitions of N are, by byte, the owner's stores of N and its formal: `transfer`
//!   compares this syntax inventory with the solver's own list. A definition made for an alias kills
//!   nothing and one in a nested body has no node, so both are left out.
use super::py_owner::named;
use crate::access_path::AccessPath;
use crate::ast::python::header_defs::python_target_identifiers;
use crate::ast::python::read_roles::{evaluated, reads_name, When};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

/// A condition that a pair fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Failed {
    Storage,
    DefNotOwn,
    DefWrittenTwice,
    NestedDefName,
    Spelling,
    NoRead,
    ReadShadowed,
    /// A read that the owner does not evaluate at that point.
    Read(When),
    ReadAfterStore,
    /// A definition of the solver where the owner stores nothing.
    TransferFabricated,
    /// A store the solver has no definition for.
    TransferMissing,
    TransferFormal,
}

impl Failed {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Failed::Storage => "storage",
            Failed::DefNotOwn => "def_not_own",
            Failed::DefWrittenTwice => "def_written_twice",
            Failed::NestedDefName => "nested_def_name",
            Failed::Spelling => "spelling",
            Failed::NoRead => "no_read",
            Failed::ReadShadowed => "read_shadowed",
            Failed::Read(When::Eager) => "read_eager",
            Failed::Read(When::Lambda) => "read_lambda",
            Failed::Read(When::Genexp) => "read_genexp",
            Failed::Read(When::Annotation) => "read_annotation",
            Failed::Read(When::TypeParam) => "read_typeparam",
            Failed::Read(When::Nested) => "read_nested",
            Failed::ReadAfterStore => "read_after_store",
            Failed::TransferFabricated => "transfer_fabricated",
            Failed::TransferMissing => "transfer_missing",
            Failed::TransferFormal => "transfer_formal",
        }
    }
}

/// A name bound by a statement of the owner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Store {
    pub(crate) byte: usize,
    /// The start of the statement it belongs to.
    statement: usize,
    /// A `for` target, bound on a node of its own after the header's reads.
    header: bool,
}

/// An occurrence that reads a name, outside nested bodies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Read {
    pub(crate) byte: usize,
    pub(crate) line: usize,
    pub(crate) when: When,
    /// A comprehension or lambda around it binds the name.
    pub(crate) shadowed: bool,
    statement: usize,
    /// Inside an assignment's target, which runs after the targets to its left are stored.
    in_target: bool,
}

/// The names of one owner: what its own statements store and read, by byte.
pub(crate) struct PyNames {
    pub(crate) stores: BTreeMap<String, Vec<Store>>,
    pub(crate) reads: BTreeMap<String, Vec<Read>>,
    pub(crate) formals: BTreeMap<String, usize>,
    /// Names of nested functions and classes.
    nested_names: BTreeSet<String>,
    /// Bodies and formals of nested functions and lambdas, and class bodies.
    nested: Vec<Range<usize>>,
    ascii: bool,
    /// P8, per name.
    transfer: BTreeMap<String, BTreeSet<Failed>>,
}

/// Names that a comprehension or lambda binds, with the scope around it.
struct Scope {
    names: BTreeSet<String>,
    outer: usize,
}

/// A position on the way down.
#[derive(Clone, Copy)]
struct Place<'t> {
    node: Node<'t>,
    when: When,
    scope: usize,
    statement: usize,
    in_target: bool,
}

/// The outermost scope: the owner's own names.
const OWN: usize = 0;

impl PyNames {
    /// The inventory of `owner`, whose `function_definition` is `function`.
    pub(crate) fn of(parsed: &ParsedFile, owner: Node<'_>, function: Node<'_>) -> Self {
        let mut names = PyNames {
            stores: BTreeMap::new(),
            reads: BTreeMap::new(),
            formals: BTreeMap::new(),
            nested_names: BTreeSet::new(),
            nested: Vec::new(),
            ascii: ascii_identifiers(parsed, owner),
            transfer: BTreeMap::new(),
        };
        for name in formals(function) {
            let text = parsed.node_text(&name).to_owned();
            names.formals.insert(text, name.start_byte());
        }
        if let Some(body) = function.child_by_field_name("body") {
            Walk::new(parsed, &mut names).run(body);
        }
        names
    }

    /// Whether `byte` lies in the body or formals of a nested function or lambda, or in a class body.
    pub(crate) fn in_nested(&self, byte: usize) -> bool {
        self.nested.iter().any(|range| range.contains(&byte))
    }

    /// P8. `records`: (name, byte) of the solver's definitions of bare names, without alias definitions.
    pub(crate) fn transfer<'a>(&mut self, records: impl Iterator<Item = (&'a str, usize)>) {
        let mut have = BTreeMap::<&str, BTreeSet<usize>>::new();
        for (name, byte) in records.filter(|(_, byte)| !self.in_nested(*byte)) {
            have.entry(name).or_default().insert(byte);
        }
        let mut failed = Vec::new();
        for (name, stores) in &self.stores {
            let have = have.get(name.as_str());
            if !stores
                .iter()
                .all(|s| have.is_some_and(|h| h.contains(&s.byte)))
            {
                failed.push((name.clone(), Failed::TransferMissing));
            }
        }
        for (name, byte) in &self.formals {
            if !have.get(name.as_str()).is_some_and(|h| h.contains(byte)) {
                failed.push((name.clone(), Failed::TransferFormal));
            }
        }
        for (name, bytes) in have {
            if !bytes.iter().all(|&byte| self.binds(name, byte)) {
                failed.push((name.to_owned(), Failed::TransferFabricated));
            }
        }
        for (name, condition) in failed {
            self.transfer.entry(name).or_default().insert(condition);
        }
    }

    /// Whether the owner stores `name` at `byte`, its formal included.
    pub(crate) fn binds(&self, name: &str, byte: usize) -> bool {
        self.formals.get(name) == Some(&byte) || self.stores_of(name).iter().any(|s| s.byte == byte)
    }

    /// P4, P5 and P8: what refuses every pair of `name`.
    pub(crate) fn name_conditions(&self, name: &str) -> BTreeSet<Failed> {
        let mut failed = self.transfer.get(name).cloned().unwrap_or_default();
        if self.nested_names.contains(name) {
            failed.insert(Failed::NestedDefName);
        }
        let mangled = name.starts_with("__") || (name.starts_with('_') && name[1..].contains("__"));
        if !self.ascii || mangled {
            failed.insert(Failed::Spelling);
        }
        failed
    }

    /// The conditions the pair fails; none: it is certified.
    pub(crate) fn conditions(
        &self,
        (definition, byte): (&AccessPath, usize),
        (used, line): (&AccessPath, usize),
    ) -> BTreeSet<Failed> {
        let name = definition.base.as_str();
        let mut failed = self.name_conditions(name);
        if !definition.is_simple() || !used.is_simple() || used.base != name {
            failed.insert(Failed::Storage);
        }
        if !self.binds(name, byte) {
            failed.insert(Failed::DefNotOwn);
        }
        let stores = self.stores_of(name);
        if let Some(store) = stores.iter().find(|s| s.byte == byte) {
            let same = stores.iter().filter(|s| s.statement == store.statement);
            if same.count() > 1 {
                failed.insert(Failed::DefWrittenTwice);
            }
        }
        let reads = self.reads.get(name).map_or(&[][..], Vec::as_slice);
        let mut any = false;
        for read in reads.iter().filter(|read| read.line == line) {
            any = true;
            if read.shadowed {
                failed.insert(Failed::ReadShadowed);
            } else if read.when != When::Eager {
                failed.insert(Failed::Read(read.when));
            } else if read.in_target
                && stores
                    .iter()
                    .any(|s| s.statement == read.statement && !s.header && s.byte < read.byte)
            {
                failed.insert(Failed::ReadAfterStore);
            }
        }
        if !any {
            failed.insert(Failed::NoRead);
        }
        failed
    }

    fn stores_of(&self, name: &str) -> &[Store] {
        self.stores.get(name).map_or(&[], Vec::as_slice)
    }
}

/// The walk over the owner's body, top down with the time and scope of every position.
struct Walk<'p, 'n, 't> {
    parsed: &'p ParsedFile,
    out: &'n mut PyNames,
    scopes: Vec<Scope>,
    stack: Vec<Place<'t>>,
}

impl<'p, 'n, 't> Walk<'p, 'n, 't> {
    fn new(parsed: &'p ParsedFile, out: &'n mut PyNames) -> Self {
        let own = Scope {
            names: BTreeSet::new(),
            outer: OWN,
        };
        Walk {
            parsed,
            out,
            scopes: vec![own],
            stack: Vec::new(),
        }
    }

    fn run(mut self, body: Node<'t>) {
        self.stack.push(Place {
            node: body,
            when: When::Eager,
            scope: OWN,
            statement: body.start_byte(),
            in_target: false,
        });
        while let Some(place) = self.stack.pop() {
            self.visit(place);
        }
    }

    fn visit(&mut self, at: Place<'t>) {
        let node = at.node;
        match node.kind() {
            "identifier" => return self.read(at),
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => return self.comprehension(at),
            "lambda" => return self.lambda(at),
            "function_definition" | "class_definition" => self.nested(node),
            "assignment" if node.child_by_field_name("right").is_some() => {
                self.targets(at, "left", false)
            }
            "augmented_assignment" => self.targets(at, "left", false),
            "for_statement" => self.targets(at, "left", true),
            "named_expression" if at.when != When::Lambda => self.targets(at, "name", false),
            "import_statement" | "import_from_statement" => self.imports(at),
            _ => {}
        }
        self.children(at, |_, _| {});
    }

    /// Push the children, each at the time its slot gives it; `change` adjusts them first.
    fn children(&mut self, at: Place<'t>, change: impl Fn(&str, &mut Place<'t>)) {
        let node = at.node;
        let assigns = matches!(node.kind(), "assignment" | "augmented_assignment");
        let mut cursor = node.walk();
        if !cursor.goto_first_child() {
            return;
        }
        loop {
            let child = cursor.node();
            let field = cursor.field_name().unwrap_or("");
            if child.is_named() {
                let mut place = Place {
                    node: child,
                    when: evaluated(node.kind(), field).within(at.when),
                    ..at
                };
                if node.kind() == "block" {
                    place.statement = child.start_byte();
                }
                place.in_target |= assigns && field == "left";
                change(field, &mut place);
                if place.when != When::Nested {
                    self.stack.push(place);
                }
            }
            if !cursor.goto_next_sibling() {
                return;
            }
        }
    }

    fn read(&mut self, at: Place<'t>) {
        if !reads_name(at.node) {
            return;
        }
        let name = self.parsed.node_text(&at.node);
        let mut scope = at.scope;
        let mut shadowed = false;
        while scope != OWN && !shadowed {
            shadowed = self.scopes[scope].names.contains(name);
            scope = self.scopes[scope].outer;
        }
        let read = Read {
            byte: at.node.start_byte(),
            line: at.node.start_position().row + 1,
            when: at.when,
            shadowed,
            statement: at.statement,
            in_target: at.in_target,
        };
        self.out
            .reads
            .entry(name.to_owned())
            .or_default()
            .push(read);
    }

    fn store(&mut self, name: Node<'_>, statement: usize, header: bool) {
        let text = self.parsed.node_text(&name).to_owned();
        self.out.stores.entry(text).or_default().push(Store {
            byte: name.start_byte(),
            statement,
            header,
        });
    }

    fn targets(&mut self, at: Place<'t>, field: &str, header: bool) {
        let target = at.node.child_by_field_name(field);
        for name in target.map(python_target_identifiers).unwrap_or_default() {
            self.store(name, at.statement, header);
        }
    }

    /// `import a.b` binds `a`; an alias binds itself.
    fn imports(&mut self, at: Place<'t>) {
        let mut cursor = at.node.walk();
        let names: Vec<_> = at
            .node
            .children_by_field_name("name", &mut cursor)
            .collect();
        for name in names {
            let bound = match name.child_by_field_name("alias") {
                Some(alias) => Some(alias),
                None => name.named_child(0),
            };
            if let Some(bound) = bound {
                self.store(bound, at.statement, false);
            }
        }
    }

    /// The first iterable runs in place, outside the comprehension's names. The rest runs in place too,
    /// except in a generator, and sees them.
    fn comprehension(&mut self, at: Place<'t>) {
        let generator = at.node.kind() == "generator_expression";
        let clauses: Vec<_> = named(at.node)
            .into_iter()
            .filter(|child| child.kind() == "for_in_clause")
            .collect();
        let mut names = BTreeSet::new();
        for clause in &clauses {
            let target = clause.child_by_field_name("left");
            for name in target.map(identifiers).unwrap_or_default() {
                names.insert(self.parsed.node_text(&name).to_owned());
            }
        }
        let inner = self.scope(names, at.scope);
        for child in named(at.node) {
            let first = clauses.first() == Some(&child);
            let place = Place {
                node: child,
                scope: inner,
                ..at
            };
            if matches!(child.kind(), "for_in_clause" | "if_clause") {
                self.children(place, |field, part| {
                    if first && field == "right" {
                        part.scope = at.scope;
                        part.when = at.when;
                    } else if !generator {
                        part.when = at.when;
                    }
                });
            } else {
                let when = evaluated(at.node.kind(), "body").within(at.when);
                self.stack.push(Place { when, ..place });
            }
        }
    }

    /// Defaults run in place; the body runs with the lambda's formals when it is called.
    fn lambda(&mut self, at: Place<'t>) {
        let bound = formals(at.node);
        self.out.nested.extend(bound.iter().map(Node::byte_range));
        let names = bound.iter().map(|n| self.parsed.node_text(n).to_owned());
        let inner = self.scope(names.collect(), at.scope);
        self.out
            .nested
            .extend(at.node.child_by_field_name("body").map(|b| b.byte_range()));
        self.children(at, |field, part| {
            if field == "body" {
                part.scope = inner;
            }
        });
    }

    fn nested(&mut self, node: Node<'t>) {
        if let Some(name) = node.child_by_field_name("name") {
            let name = self.parsed.node_text(&name).to_owned();
            self.out.nested_names.insert(name);
        }
        let formals = formals(node).into_iter().map(|name| name.byte_range());
        self.out.nested.extend(formals);
        let body = node.child_by_field_name("body");
        self.out.nested.extend(body.map(|body| body.byte_range()));
    }

    fn scope(&mut self, names: BTreeSet<String>, outer: usize) -> usize {
        self.scopes.push(Scope { names, outer });
        self.scopes.len() - 1
    }
}

/// The names a function or lambda binds as formals.
fn formals(function: Node<'_>) -> Vec<Node<'_>> {
    let parameters = function.child_by_field_name("parameters");
    let mut out = Vec::new();
    let mut stack = parameters.map(named).unwrap_or_default();
    while let Some(formal) = stack.pop() {
        match formal.kind() {
            "identifier" => out.push(formal),
            "default_parameter" | "typed_default_parameter" => {
                stack.extend(formal.child_by_field_name("name"))
            }
            "typed_parameter" => stack.extend(formal.named_child(0)),
            "list_splat_pattern" | "dictionary_splat_pattern" | "tuple_pattern" => {
                stack.extend(named(formal))
            }
            _ => {}
        }
    }
    out
}

/// The identifiers under a comprehension's target, attribute members aside.
fn identifiers(target: Node<'_>) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    let mut stack = vec![target];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" => out.push(node),
            "attribute" => stack.extend(node.child_by_field_name("object")),
            _ => stack.extend(named(node)),
        }
    }
    out
}

/// Whether every identifier of `owner` is ASCII.
fn ascii_identifiers(parsed: &ParsedFile, owner: Node<'_>) -> bool {
    if parsed.node_text(&owner).is_ascii() {
        return true;
    }
    let mut stack = vec![owner];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" && !parsed.node_text(&node).is_ascii() {
            return false;
        }
        stack.extend(named(node));
    }
    true
}

#[cfg(test)]
#[path = "py_pair_tests.rs"]
mod tests;
