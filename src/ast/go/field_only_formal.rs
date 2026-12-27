//! A Go parameter that is read only through its fields (`sink(p.Name)`), and what a whole value
//! given to it may look like (#1259).
//!
//! Both answers are syntax only and err towards refusing. [`ParsedFile::go_field_only_reads`]
//! says which field reads of a parameter stand for it: the parameter then has a definition with
//! an edge to each, which an argument can flow into. It aims never to reach what a parameter read
//! bare would not reach, so a line gives at most its first occurrence of the name, and nothing is
//! projected where the owner writes through the name. [`ParsedFile::go_whole_definition`] says
//! what a definition of the argument's name brings.

use super::returned_field::NameFacts;
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

/// Per field path, the projected read on each line: line -> (start, end).
pub(crate) type FieldReads = BTreeMap<AccessPath, BTreeMap<usize, (usize, usize)>>;

/// An owner with more identifiers is refused. An identifier gives at most two definitions or two
/// reads, so the parameter's definition and edges cannot push such an owner over the producer's
/// limit of 2,048 definitions or 1,000,000 fallback pairs, which would relabel or drop edges the
/// owner has without them.
pub(crate) const MAX_OWNER_IDENTIFIERS: usize = 1_000;

/// What a definition of a name gives it.
pub(crate) enum GoDefinition<'a> {
    /// The value of a parameter.
    Parameter,
    /// No value: `var d T`, a named result, `&T{}`, `new`, `make`, `nil`.
    Empty,
    /// A call result, range variable, received value, type switch or assertion, element or
    /// field, computed from this expression.
    Computed(Node<'a>),
    /// A copy of this name.
    Copy(Node<'a>),
    /// Anything else.
    Refused,
}

impl ParsedFile {
    /// The field reads to project from the parameter whose identifier is `formal`, or `None`
    /// when `owner` does not read it only through fields. Never empty.
    pub(crate) fn go_field_only_reads(
        &self,
        owner: Node<'_>,
        formal: Node<'_>,
    ) -> Option<FieldReads> {
        #[cfg(test)]
        if self.path.starts_with(tests::BASE_GRAPH) {
            return None;
        }
        if self.language != Language::Go
            || !matches!(owner.kind(), "function_declaration" | "method_declaration")
            || owner.has_error()
        {
            return None;
        }
        let declaration = formal.parent()?;
        let name = self.node_text(&formal);
        if declaration.kind() != "parameter_declaration"
            || declaration.parent()?.id() != owner.child_by_field_name("parameters")?.id()
            || name == "_"
        {
            return None;
        }
        let occurrences = self.go_field_bases(owner, name)?;
        // The producer asks this first (`classify_parameter_use`) and then has an ordinary
        // parameter. It also counts a declared field or a type of the parameter's name.
        if self.has_bare_references(&owner, name) {
            return None;
        }

        let mut facts = NameFacts::default();
        // Every node of the owner, function literals included. The visibility answer is not
        // used, so the span is empty.
        let mut pending = vec![owner];
        while let Some(node) = pending.pop() {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
            self.go_name_facts(node, owner, name, (0, 0), &mut facts);
        }
        if facts.declarations != 1 || facts.refused {
            return None;
        }

        let mut reads = FieldReads::new();
        let mut lines = BTreeSet::new();
        for base in occurrences {
            let line = base.start_position().row + 1;
            // An ordinary parameter has one read on a line, the first.
            if !lines.insert(line) {
                continue;
            }
            let mut read = base;
            let mut fields = 0;
            while let Some(parent) = read.parent().filter(|parent| {
                parent.kind() == "selector_expression"
                    && parent.child_by_field_name("operand").map(|n| n.id()) == Some(read.id())
            }) {
                read = parent;
                fields += 1;
            }
            if read.start_position().row != read.end_position().row
                || is_called(read)
                || is_under_index(read, owner)
            {
                continue;
            }
            // The path and identity the value reads of the same text have.
            let path = AccessPath::from_expr(self.node_text(&read));
            if path.base == name && path.fields.len() == fields {
                reads
                    .entry(path)
                    .or_default()
                    .entry(line)
                    .or_insert((read.start_byte(), read.end_byte()));
            }
        }
        (!reads.is_empty()).then_some(reads)
    }

    /// The occurrences of `name` in the body of `owner`, in source order, when each is the base
    /// of a selector: no bare read, no `(*p).x`, no key `{p: ..}`. `None` otherwise, and for an
    /// owner with more than [`MAX_OWNER_IDENTIFIERS`] identifiers.
    fn go_field_bases<'a>(&self, owner: Node<'a>, name: &str) -> Option<Vec<Node<'a>>> {
        let body = owner.child_by_field_name("body")?.byte_range();
        let mut identifiers = 0;
        let mut bases = Vec::new();
        let mut pending = vec![owner];
        while let Some(node) = pending.pop() {
            if node.kind() == "identifier" {
                identifiers += 1;
                if identifiers > MAX_OWNER_IDENTIFIERS {
                    return None;
                }
                if body.contains(&node.start_byte()) && self.node_text(&node) == name {
                    let parent = node.parent()?;
                    if parent.kind() != "selector_expression"
                        || parent.child_by_field_name("operand")?.id() != node.id()
                    {
                        return None;
                    }
                    bases.push(node);
                }
            }
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
        bases.sort_by_key(Node::start_byte);
        Some(bases)
    }

    /// [`Self::go_field_only_reads`] for the parameter `name` of `owner`.
    pub(crate) fn go_field_only_named(&self, owner: Node<'_>, name: &str) -> Option<FieldReads> {
        if self.language != Language::Go {
            return None;
        }
        let parameters = owner.child_by_field_name("parameters")?;
        let mut cursor = parameters.walk();
        let formal = parameters
            .named_children(&mut cursor)
            .find_map(|declaration| {
                let mut cursor = declaration.walk();
                let formal = declaration
                    .children_by_field_name("name", &mut cursor)
                    .find(|formal| self.node_text(formal) == name);
                formal
            })?;
        self.go_field_only_reads(owner, formal)
    }

    /// Whether the identifier at `span` is a parameter that is read only through fields.
    pub(crate) fn go_field_only_at(&self, span: Range<usize>) -> bool {
        if self.language != Language::Go {
            return false;
        }
        let Some(formal) = self.go_identifier_at(span) else {
            return false;
        };
        // parameter -> declaration -> list -> function
        let owner = formal.parent().and_then(|n| n.parent()?.parent());
        owner.is_some_and(|owner| self.go_field_only_reads(owner, formal).is_some())
    }

    fn go_identifier_at(&self, span: Range<usize>) -> Option<Node<'_>> {
        self.tree
            .root_node()
            .descendant_for_byte_range(span.start, span.end)
            .filter(|node| node.kind() == "identifier" && node.byte_range() == span)
    }

    /// What the definition whose identifier is at `span` gives the name it defines.
    pub(crate) fn go_whole_definition(&self, span: Range<usize>) -> GoDefinition<'_> {
        let Some(name) = self.go_identifier_at(span) else {
            return GoDefinition::Refused;
        };
        let Some(parent) = name.parent() else {
            return GoDefinition::Refused;
        };
        match parent.kind() {
            "parameter_declaration" | "variadic_parameter_declaration" => {
                let result = parent.parent().is_some_and(|list| {
                    list.parent().is_some_and(|function| {
                        function.child_by_field_name("result").map(|n| n.id()) == Some(list.id())
                    })
                });
                if result {
                    GoDefinition::Empty
                } else {
                    GoDefinition::Parameter
                }
            }
            "var_spec" => {
                let mut cursor = parent.walk();
                let names: Vec<_> = parent
                    .children_by_field_name("name", &mut cursor)
                    .filter(Node::is_named)
                    .collect();
                match parent.child_by_field_name("value") {
                    Some(values) => self.go_slot_value(name, &names, &elements(values)),
                    None => GoDefinition::Empty,
                }
            }
            "expression_list" => {
                let Some(statement) = parent.parent() else {
                    return GoDefinition::Refused;
                };
                let field = |field: &str| statement.child_by_field_name(field);
                if statement.kind() == "type_switch_statement" {
                    return match field("value") {
                        Some(value) => GoDefinition::Computed(value),
                        None => GoDefinition::Refused,
                    };
                }
                let (Some(left), Some(right)) = (field("left"), field("right")) else {
                    return GoDefinition::Refused;
                };
                if left.id() != parent.id() {
                    return GoDefinition::Refused;
                }
                match statement.kind() {
                    "range_clause" | "receive_statement" => GoDefinition::Computed(right),
                    "short_var_declaration" => {
                        self.go_slot_value(name, &elements(left), &elements(right))
                    }
                    "assignment_statement"
                        if field("operator").is_some_and(|o| self.node_text(&o) == "=") =>
                    {
                        self.go_slot_value(name, &elements(left), &elements(right))
                    }
                    _ => GoDefinition::Refused,
                }
            }
            _ => GoDefinition::Refused,
        }
    }

    /// What `values` give the name `name`, one of `names` on the left.
    fn go_slot_value<'a>(
        &self,
        name: Node<'a>,
        names: &[Node<'a>],
        values: &[Node<'a>],
    ) -> GoDefinition<'a> {
        let Some(slot) = names.iter().position(|n| n.id() == name.id()) else {
            return GoDefinition::Refused;
        };
        // `a, b := f()`: the one value gives every name.
        let single = values.len() != names.len();
        let value = match values {
            [only] => *only,
            _ if !single => values[slot],
            _ => return GoDefinition::Refused,
        };
        match self.go_value_kind(value) {
            // A name or a literal cannot give two names their values.
            GoDefinition::Copy(_) | GoDefinition::Empty if single => GoDefinition::Refused,
            kind => kind,
        }
    }

    fn go_value_kind<'a>(&self, value: Node<'a>) -> GoDefinition<'a> {
        let value = unparenthesized(value);
        match value.kind() {
            "identifier" => GoDefinition::Copy(value),
            "nil" => GoDefinition::Empty,
            "call_expression" => {
                let allocates = value
                    .child_by_field_name("function")
                    .is_some_and(|f| matches!(self.node_text(&f), "new" | "make"));
                if allocates {
                    GoDefinition::Empty
                } else {
                    GoDefinition::Computed(value)
                }
            }
            "selector_expression" | "index_expression" | "type_assertion_expression" => {
                GoDefinition::Computed(value)
            }
            "composite_literal" if is_empty_literal(value) => GoDefinition::Empty,
            "unary_expression" => {
                let operator = value.child_by_field_name("operator");
                let operand = value.child_by_field_name("operand").map(unparenthesized);
                match (operator.map(|o| self.node_text(&o)), operand) {
                    (Some("<-"), Some(_)) => GoDefinition::Computed(value),
                    (Some("&"), Some(literal)) if is_empty_literal(literal) => GoDefinition::Empty,
                    _ => GoDefinition::Refused,
                }
            }
            _ => GoDefinition::Refused,
        }
    }

    /// Every name read in `value`, function literals aside, with each selector chain that starts
    /// at it, as the path and line of its value read.
    pub(crate) fn go_names_read(&self, value: Node<'_>) -> Vec<(AccessPath, usize)> {
        let mut reads = Vec::new();
        let mut pending = vec![value];
        while let Some(node) = pending.pop() {
            match node.kind() {
                "func_literal" => continue,
                "identifier" => {
                    let line = node.start_position().row + 1;
                    reads.push((AccessPath::simple(self.node_text(&node)), line));
                }
                "selector_expression" => reads.push((
                    AccessPath::from_expr(self.node_text(&node)),
                    node.start_position().row + 1,
                )),
                _ => {}
            }
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
        reads
    }
}

/// The elements of an expression list, or the node itself.
fn elements(node: Node<'_>) -> Vec<Node<'_>> {
    if node.kind() != "expression_list" {
        return vec![node];
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = node.named_child(0) else {
            break;
        };
        node = inner;
    }
    node
}

/// `T{}`: a composite literal without elements.
fn is_empty_literal(node: Node<'_>) -> bool {
    node.kind() == "composite_literal"
        && node.child_by_field_name("body").is_some_and(|body| {
            let mut cursor = body.walk();
            let empty = body
                .named_children(&mut cursor)
                .all(|child| child.kind() == "comment");
            empty
        })
}

/// Whether `read` is what a call calls.
fn is_called(mut read: Node<'_>) -> bool {
    while let Some(parent) = read.parent() {
        match parent.kind() {
            "parenthesized_expression" => read = parent,
            "call_expression" => {
                return parent.child_by_field_name("function").map(|n| n.id()) == Some(read.id());
            }
            _ => break,
        }
    }
    false
}

/// Whether an index or slice expression holds `read`, inside `owner`.
fn is_under_index(read: Node<'_>, owner: Node<'_>) -> bool {
    let mut node = read;
    while let Some(parent) = node.parent().filter(|_| node.id() != owner.id()) {
        if matches!(parent.kind(), "index_expression" | "slice_expression") {
            return true;
        }
        node = parent;
    }
    false
}

#[cfg(test)]
#[path = "field_only_formal_tests.rs"]
pub(crate) mod tests;
