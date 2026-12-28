//! The words of the statements a diff touches, and the names a function goes by (#1115).
//!
//! A changed statement that mentions a handler may publish it (`app.get('/run', runTool)`), so
//! every word counts: what a name is used for is not asked. A mention too many leaves a finding
//! where it was; a form overlooked hides one.
use super::{attached, extent, is_class};
use prism::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// Add the words of `text`: runs of letters, digits, `_` and `$`.
pub(super) fn add_words(text: &str, words: &mut BTreeSet<String>) {
    let in_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    for word in text.split(|c| !in_word(c)).filter(|w| !w.is_empty()) {
        words.insert(word.to_string());
        if word.contains('$') {
            let parts = word.split('$').filter(|part| !part.is_empty());
            words.extend(parts.map(str::to_string));
        }
    }
}

/// Add the words of the statements on `rows` (1-indexed): the outermost statement that is no
/// function or class, or the header of a function or class with its decorators. The bodies of
/// callables inside a statement count only when a row lies in them.
pub(super) fn add_touched(
    parsed: &ParsedFile,
    rows: &BTreeSet<usize>,
    words: &mut BTreeSet<String>,
) {
    let reader = Reader {
        parsed,
        rows,
        definitions: parsed.language.function_node_types(),
        callables: parsed.language.callable_boundary_node_types(),
    };
    reader.block(parsed.tree.root_node(), words);
}

struct Reader<'a> {
    parsed: &'a ParsedFile,
    rows: &'a BTreeSet<usize>,
    definitions: Vec<&'static str>,
    callables: Vec<&'static str>,
}

impl Reader<'_> {
    fn on(&self, first: usize, last: usize) -> bool {
        first <= last && self.rows.range(first..=last).next().is_some()
    }

    fn touches(&self, node: Node<'_>) -> bool {
        self.on(node.start_position().row + 1, node.end_position().row + 1)
    }

    /// The function or class `node` defines, looked for inside its decorators and `export`.
    fn definition<'t>(&self, node: Node<'t>) -> Option<Node<'t>> {
        if matches!(node.kind(), "decorated_definition" | "export_statement") {
            let mut cursor = node.walk();
            let found = node
                .named_children(&mut cursor)
                .find_map(|child| self.definition(child));
            return found;
        }
        (self.definitions.contains(&node.kind()) || is_class(&node))
            .then_some(node)
            .or_else(|| self.parsed.cpp_wrapped_function(node))
    }

    fn block(&self, block: Node<'_>, words: &mut BTreeSet<String>) {
        let mut cursor = block.walk();
        for child in block.children(&mut cursor) {
            if let Some(definition) = self.definition(child) {
                self.header(definition, words);
            } else if !self.touches(child) {
                continue;
            } else if child.kind() == "statement_list" {
                self.block(child, words);
            } else {
                self.statement(child, words);
            }
        }
    }

    fn header(&self, definition: Node<'_>, words: &mut BTreeSet<String>) {
        let (whole, before) = attached(self.parsed, &definition);
        let (first, last) = extent(self.parsed, &definition);
        let body = definition.child_by_field_name("body");
        let header_end = body
            .and_then(|body| body.prev_sibling())
            .map_or(last, |node| node.end_position().row + 1);
        if self.on(first, header_end) {
            for decorator in before {
                add_words(self.parsed.node_text(&decorator), words);
            }
            let end = body.map_or(whole.end_byte(), |body| body.start_byte());
            self.text(whole.start_byte(), end, words);
        }
        if let Some(body) = body.filter(|body| self.touches(*body)) {
            self.block(body, words);
        }
    }

    fn statement(&self, node: Node<'_>, words: &mut BTreeSet<String>) {
        let mut bodies = Vec::new();
        self.untouched_bodies(node, &mut bodies);
        let mut from = node.start_byte();
        for (start, end) in bodies {
            self.text(from, start, words);
            from = end;
        }
        self.text(from, node.end_byte(), words);
    }

    fn untouched_bodies(&self, node: Node<'_>, bodies: &mut Vec<(usize, usize)>) {
        let body = node
            .child_by_field_name("body")
            .filter(|body| self.callables.contains(&node.kind()) && !self.touches(*body));
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if body.is_some_and(|body| body.id() == child.id()) {
                bodies.push((child.start_byte(), child.end_byte()));
            } else {
                self.untouched_bodies(child, bodies);
            }
        }
    }

    fn text(&self, start: usize, end: usize, words: &mut BTreeSet<String>) {
        add_words(self.parsed.source.get(start..end).unwrap_or(""), words);
    }
}

/// The names of `function`, of the functions and classes around it, and of what they are assigned
/// to. A Go method counts its receiver type as its class.
pub(super) fn names(parsed: &ParsedFile, function: Node<'_>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut inside = None;
    let mut at = Some(function);
    while let Some(node) = at {
        // A call or a member of its result is no name of a callback inside it.
        if !parsed.language.is_call_node(node.kind()) && node.kind() != "member_expression" {
            for field in ["name", "left", "key", "property", "declarator", "pattern"] {
                let target = node.child_by_field_name(field);
                if let Some(target) = target.filter(|target| Some(target.id()) != inside) {
                    add_target(parsed, target, &mut names);
                }
            }
        }
        let owner = match node.kind() {
            "method_declaration" => node.child_by_field_name("receiver"),
            "impl_item" => node.child_by_field_name("type"),
            _ => None,
        };
        if let Some(owner) = owner.and_then(first_type) {
            add_words(parsed.node_text(&owner), &mut names);
        }
        inside = Some(node.id());
        at = node.parent();
    }
    names
}

/// The names an assignment or definition gives: the last member of `exports.run`, the key of
/// `handlers['run']`, every element of a tuple, the innermost name of a C declarator.
fn add_target(parsed: &ParsedFile, target: Node<'_>, names: &mut BTreeSet<String>) {
    let member = target.kind() != "qualified_identifier" && target.named_child_count() > 1;
    let last = [
        "declarator",
        "property",
        "attribute",
        "field",
        "index",
        "subscript",
    ]
    .iter()
    .find_map(|field| target.child_by_field_name(field))
    .filter(|_| member || target.child_by_field_name("declarator").is_some());
    match last {
        Some(last) => add_target(parsed, last, names),
        None => add_words(parsed.node_text(&target), names),
    }
}

fn first_type(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "type_identifier" {
        return Some(node);
    }
    let mut cursor = node.walk();
    let found = node.named_children(&mut cursor).find_map(first_type);
    found
}

#[cfg(test)]
#[path = "mentions_tests.rs"]
mod tests;
