//! Syntax facts of a read of a `const` inside a nested function (#1256): the functions around it,
//! the expression that creates each of them, the statements the control-flow graph must reach,
//! arms of conditions and member writes of the binding. The names are answered by the site binder
//! (`JsBindingCache::for_sites`). The control-flow questions are asked by `cpg::closure_reads`.

use std::collections::BTreeSet;
use std::ops::Range;

use tree_sitter::Node;

use super::props_keys::strip_transparent_wrappers;
use crate::ast::js_binding_walk::field_of;
use crate::ast::{is_js_ts_function_like, JsBindingCache, ParsedFile};

/// Per-file memo of the lookups.
#[derive(Default)]
pub(crate) struct ClosureSyntax<'a> {
    bindings: JsBindingCache<'a>,
    written: Option<WrittenBindings>,
}

/// The bindings the file writes a member of: by declaration node, or by spelling where the binder
/// does not answer for the written name.
#[derive(Default)]
struct WrittenBindings {
    declarations: BTreeSet<usize>,
    spellings: BTreeSet<String>,
}

/// What the control-flow graph has still to answer for a capture read. Lines are 1-based.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaptureRead {
    /// The line of the statement that holds the definition.
    pub definition: usize,
    /// The line of the statement that creates the outermost closure; `None` when that is the
    /// definition's statement.
    pub creation: Option<usize>,
    /// `(entry, statement)` inside a closure: the statement must be the entry or follow it.
    pub from_entry: Vec<(usize, usize)>,
}

impl ParsedFile {
    /// The innermost function around `bytes`.
    pub(crate) fn js_ts_function_around(&self, bytes: &Range<usize>) -> Option<Node<'_>> {
        let root = self.tree.root_node();
        function_around(root.descendant_for_byte_range(bytes.start, bytes.end)?)
    }

    /// The facts of a read of `name` on `line` for the definition whose binding identifier has the
    /// bytes `definition`. `None` when the syntax refuses the read.
    ///
    /// The definition is a `const` with a value, no member of it is written, and every read of the
    /// name on the line resolves to it from one function nested in the definition's function.
    pub(crate) fn js_ts_capture_read<'a>(
        &'a self,
        definition: Range<usize>,
        name: &str,
        line: usize,
        syntax: &mut ClosureSyntax<'a>,
    ) -> Option<CaptureRead> {
        let root = self.tree.root_node();
        let binding = root.descendant_for_byte_range(definition.start, definition.end)?;
        if binding.byte_range() != definition || self.node_text(&binding) != name {
            return None;
        }
        let declarator = self.js_ts_const_declarator(binding)?;
        let outer = function_around(declarator)?;
        // Asked first: it refuses the lines of a minified file before the tree is searched.
        let definition_statement = self.js_ts_block_statement(declarator, outer)?;

        let reads = self.js_ts_reads_on_line(name, line);
        let mut inner = None;
        for &read in &reads {
            let (_, declared) = self.js_ts_site_declaration(read, name, &mut syntax.bindings)?;
            let function = function_around(read)?;
            if declared.id() != declarator.id()
                || function == outer
                || *inner.get_or_insert(function) != function
                || self.js_ts_receives_member_write(read)
            {
                return None;
            }
        }
        let inner = inner?;

        let written = syntax
            .written
            .get_or_insert_with(|| self.js_ts_written_bindings(&mut syntax.bindings));
        if written.declarations.contains(&declarator.id()) || written.spellings.contains(name) {
            return None;
        }

        // The functions from the definition's function (excluded) down to the reading one.
        let mut path = vec![inner];
        let mut at = inner;
        loop {
            if matches!(
                at.kind(),
                "function_declaration" | "generator_function_declaration"
            ) {
                return None;
            }
            let mut ancestors = std::iter::successors(at.parent(), Node::parent);
            let above = ancestors
                .find(|node| is_js_ts_function_like(node.kind()) || node.kind() == "class_body")?;
            if above.kind() == "class_body" {
                return None;
            }
            if above == outer {
                break;
            }
            path.push(above);
            at = above;
        }
        path.reverse();

        let mut facts = CaptureRead {
            definition: line_of(definition_statement),
            creation: None,
            from_entry: Vec::new(),
        };
        let mut around = outer;
        for &creation in &path {
            if on_the_line_of_its_condition(creation, around) {
                return None;
            }
            if around == outer {
                let statement = self.js_ts_block_statement(creation, outer)?;
                if statement != definition_statement {
                    facts.creation = Some(line_of(statement));
                }
            } else {
                self.js_ts_reached_from_entry(creation, around, &mut facts.from_entry)?;
            }
            around = creation;
        }
        for read in reads {
            self.js_ts_reached_from_entry(read, inner, &mut facts.from_entry)?;
        }
        facts.from_entry.sort_unstable();
        facts.from_entry.dedup();
        Some(facts)
    }

    /// Notes what the graph must answer for `node` to run once `function` is entered. An
    /// expression body runs as a whole, so there is nothing to ask.
    fn js_ts_reached_from_entry(
        &self,
        node: Node<'_>,
        function: Node<'_>,
        out: &mut Vec<(usize, usize)>,
    ) -> Option<()> {
        let body = function.child_by_field_name("body")?;
        if body.kind() != "statement_block" {
            return contains(body, node).then_some(());
        }
        let statement = self.js_ts_block_statement(node, function)?;
        out.push((self.callable_entry(&function).first?, line_of(statement)));
        Some(())
    }

    /// The innermost statement around `node` that stands directly in a block or a `case` of
    /// `function`'s body. `None` when there is none, or when its line does not begin with it.
    fn js_ts_block_statement<'a>(&self, node: Node<'a>, function: Node<'a>) -> Option<Node<'a>> {
        let body = function.child_by_field_name("body")?;
        if !contains(body, node) {
            return None;
        }
        let mut at = node;
        while at != body {
            let parent = at.parent()?;
            let listed = match parent.kind() {
                "statement_block" | "switch_default" => true,
                "switch_case" => field_of(parent, at) != "value",
                _ => false,
            };
            if listed {
                let before = &self.source[..at.start_byte()];
                let line_start = before.rfind('\n').map_or(0, |end| end + 1);
                return before[line_start..].trim().is_empty().then_some(at);
            }
            at = parent;
        }
        None
    }

    /// The declarator of the `const` with a value whose pattern holds the identifier `binding`.
    fn js_ts_const_declarator<'a>(&self, binding: Node<'a>) -> Option<Node<'a>> {
        if !matches!(
            binding.kind(),
            "identifier" | "shorthand_property_identifier_pattern"
        ) {
            return None;
        }
        let mut at = binding;
        loop {
            let parent = at.parent()?;
            if pattern_holds(parent, at) {
                at = parent;
                continue;
            }
            if parent.kind() != "variable_declarator" || field_of(parent, at) != "name" {
                return None;
            }
            let declaration = parent.parent()?;
            let constant = declaration.kind() == "lexical_declaration"
                && declaration
                    .child_by_field_name("kind")
                    .is_some_and(|kind| self.node_text(&kind) == "const");
            return (constant && parent.child_by_field_name("value").is_some()).then_some(parent);
        }
    }

    /// The identifiers on `line` that read a value spelled `name`.
    fn js_ts_reads_on_line(&self, name: &str, line: usize) -> Vec<Node<'_>> {
        let row = line.saturating_sub(1);
        let (mut reads, mut pending) = (Vec::new(), vec![self.tree.root_node()]);
        while let Some(node) = pending.pop() {
            if node.start_position().row > row || node.end_position().row < row {
                continue;
            }
            if matches!(node.kind(), "identifier" | "shorthand_property_identifier")
                && node.start_position().row == row
                && self.node_text(&node) == name
                && self.js_ts_is_value_read(node)
            {
                reads.push(node);
            }
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
        reads
    }

    /// Whether the identifier reads a value: not a declared name, a pattern target, a type
    /// position, an import or export name, or an intrinsic JSX tag.
    fn js_ts_is_value_read(&self, ident: Node<'_>) -> bool {
        let erased = std::iter::successors(ident.parent(), Node::parent).any(|node| {
            matches!(
                node.kind(),
                "type_annotation"
                    | "type_arguments"
                    | "type_query"
                    | "type_predicate_annotation"
                    | "asserts_annotation"
                    | "interface_declaration"
                    | "type_alias_declaration"
                    | "implements_clause"
                    | "extends_type_clause"
                    | "import_statement"
                    | "export_specifier"
            )
        });
        if erased {
            return false;
        }
        let mut at = ident;
        let Some(mut parent) = at.parent() else {
            return false;
        };
        while pattern_holds(parent, at) {
            at = parent;
            let Some(next) = at.parent() else {
                return false;
            };
            parent = next;
        }
        let field = field_of(parent, at);
        match parent.kind() {
            "jsx_closing_element" => false,
            "jsx_opening_element" | "jsx_self_closing_element" if field == "name" => !self
                .node_text(&ident)
                .starts_with(|first: char| first.is_ascii_lowercase()),
            "variable_declarator" => field != "name",
            "assignment_expression" | "for_in_statement" => field != "left",
            "formal_parameters" => false,
            "required_parameter" | "optional_parameter" => field != "pattern",
            "arrow_function" | "catch_clause" => field != "parameter",
            kind if is_js_ts_function_like(kind) => field != "name",
            "function_signature" | "class_declaration" | "class" => field != "name",
            _ => true,
        }
    }

    /// Whether a member or element of the identifier's value is assigned, updated or deleted
    /// through this very occurrence.
    fn js_ts_receives_member_write(&self, ident: Node<'_>) -> bool {
        let mut at = ident;
        while let Some(parent) = at.parent() {
            match parent.kind() {
                "parenthesized_expression"
                | "non_null_expression"
                | "as_expression"
                | "satisfies_expression"
                | "type_assertion" => {}
                "member_expression" | "subscript_expression"
                    if field_of(parent, at) == "object" =>
                {
                    if self.member_is_write_target(parent) {
                        return true;
                    }
                }
                _ => break,
            }
            at = parent;
        }
        false
    }

    fn js_ts_written_bindings<'a>(&'a self, cache: &mut JsBindingCache<'a>) -> WrittenBindings {
        let mut written = WrittenBindings::default();
        let mut pending = vec![self.tree.root_node()];
        while let Some(node) = pending.pop() {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
            if !matches!(node.kind(), "member_expression" | "subscript_expression")
                || !self.member_is_write_target(node)
            {
                continue;
            }
            let mut base = node;
            while let Some(object) = base
                .child_by_field_name("object")
                .and_then(strip_transparent_wrappers)
            {
                if matches!(object.kind(), "member_expression" | "subscript_expression") {
                    base = object;
                    continue;
                }
                if object.kind() == "identifier" {
                    let name = self.node_text(&object);
                    match self.js_ts_site_declaration(object, name, cache) {
                        Some((_, declaration)) => {
                            written.declarations.insert(declaration.id());
                        }
                        None => {
                            written.spellings.insert(name.to_string());
                        }
                    }
                }
                break;
            }
        }
        written
    }
}

fn function_around(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(node.parent(), Node::parent)
        .find(|node| is_js_ts_function_like(node.kind()))
}

/// Whether `node` is a binding or a target inside the pattern `pattern`.
fn pattern_holds(pattern: Node<'_>, node: Node<'_>) -> bool {
    match pattern.kind() {
        "object_pattern" | "array_pattern" | "rest_pattern" => true,
        "pair_pattern" => field_of(pattern, node) == "value",
        "assignment_pattern" | "object_assignment_pattern" => field_of(pattern, node) == "left",
        _ => false,
    }
}

/// Whether `creation` lies in an arm of `if`, `?:`, `&&`, `||` or `??` (or the assigning form of
/// one) whose condition ends on the line where the creation starts, below `around`.
fn on_the_line_of_its_condition(creation: Node<'_>, around: Node<'_>) -> bool {
    let row = creation.start_position().row;
    let mut child = creation;
    while let Some(parent) = child.parent().filter(|_| child != around) {
        let short_circuit = || {
            parent
                .child_by_field_name("operator")
                .is_some_and(|operator| {
                    matches!(operator.kind(), "&&" | "||" | "??" | "&&=" | "||=" | "??=")
                })
        };
        let condition = match parent.kind() {
            "if_statement" | "ternary_expression"
                if matches!(field_of(parent, child), "consequence" | "alternative") =>
            {
                parent.child_by_field_name("condition")
            }
            "binary_expression" | "augmented_assignment_expression"
                if field_of(parent, child) == "right" && short_circuit() =>
            {
                parent.child_by_field_name("left")
            }
            _ => None,
        };
        if condition.is_some_and(|condition| condition.end_position().row == row) {
            return true;
        }
        child = parent;
    }
    false
}

fn line_of(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

fn contains(outer: Node<'_>, inner: Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

#[cfg(test)]
#[path = "closures_tests.rs"]
mod tests;
