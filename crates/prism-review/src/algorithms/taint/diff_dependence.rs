//! Which `taint_sink` findings the diff has a part in (#622).
//!
//! Framework request reads seed every loaded file, whatever the diff touched, so a review also
//! finds flows that were there before. A finding is diff-dependent when
//! - a diff line is one of its path sources or its sink line;
//! - a diff line lies in a function holding the sink or a path source (an edited or deleted
//!   guard), in the class around it outside the other methods, or in the statement the function
//!   stands in outside the bodies of its other callables;
//! - a changed statement of any loaded file, or a deleted line, mentions such a function, a
//!   class around it or one of its callers by name (a registration).
//!
//! Otherwise it is pre-existing. The certificate is positive: a finding is demoted only when its
//! path sources are known, every one is an automatic seed, and the function around each site is
//! known. Anything else stays.
use prism::ast::ParsedFile;
use prism::cpg::CodePropertyGraph;
use prism::diff::{DeletionAnchors, DiffInput};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod mentions;

pub(super) const CATEGORY: &str = "taint_sink_preexisting";
pub(super) const SEVERITY: &str = "suggestion";
pub(super) const SUFFIX: &str = " (pre-existing: no diff line on the route)";

/// A source or a sink: file and 1-indexed line.
pub(super) type Site = (String, usize);

/// The path sources of a sink: the bytes of the values the paths start with. An empty range is a
/// source known by its line only.
pub(super) type Sources = BTreeMap<Site, BTreeSet<(usize, usize)>>;

/// First and last line of a function and its attached headers.
type Extent = (usize, usize);

pub(super) struct DiffTouch<'a> {
    files: &'a BTreeMap<String, ParsedFile>,
    added: BTreeSet<(&'a str, usize)>,
    /// Added lines and deletion anchors, per file.
    touched: BTreeMap<&'a str, BTreeSet<usize>>,
    /// Every word of the changed statements and of the deleted lines.
    words: BTreeSet<String>,
    explicit: &'a [Site],
    /// Where the callers of a function are read.
    graph: Option<&'a CodePropertyGraph>,
}

impl<'a> DiffTouch<'a> {
    pub(super) fn new(
        files: &'a BTreeMap<String, ParsedFile>,
        diff: &'a DiffInput,
        anchors: &'a DeletionAnchors,
        explicit: &'a [Site],
    ) -> Self {
        let mut added = BTreeSet::new();
        let mut touched: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for info in &diff.files {
            let file = info.file_path.as_str();
            added.extend(info.diff_lines.iter().map(|line| (file, *line)));
            touched.entry(file).or_default().extend(&info.diff_lines);
        }
        for (file, at) in anchors {
            let touched = touched.entry(file).or_default();
            touched.extend(&at.lines);
            if let Some(parsed) = files.get(file) {
                let below = |line: &usize| first_definition(parsed, *line);
                touched.extend(at.next_definition.iter().filter_map(below));
            }
        }
        let mut words = BTreeSet::new();
        for (file, lines) in &touched {
            if let Some(parsed) = files.get(*file) {
                mentions::add_touched(parsed, lines, &mut words);
            }
        }
        for at in anchors.values() {
            mentions::add_words(&at.deleted, &mut words);
        }
        Self {
            files,
            added,
            touched,
            words,
            explicit,
            graph: None,
        }
    }

    /// Count a mention of a caller of a function as a mention of the function.
    pub(super) fn with_callers(mut self, graph: &'a CodePropertyGraph) -> Self {
        self.graph = Some(graph);
        self
    }

    /// Whether the diff provably has no part in the flow from `sources` to `sink`.
    pub(super) fn is_preexisting(&self, sink: &Site, sources: &Sources) -> bool {
        !sources.is_empty()
            && !self.touches_sink(sink)
            && !sources
                .iter()
                .any(|(source, spans)| self.touches_source(source, spans))
    }

    /// Whether the diff has, or may have, a part in the flow at its source.
    pub(super) fn touches_source(&self, source: &Site, spans: &BTreeSet<(usize, usize)>) -> bool {
        self.is_added(source) || self.explicit.contains(source) || !self.is_untouched(source, spans)
    }

    fn touches_sink(&self, sink: &Site) -> bool {
        self.is_added(sink) || !self.is_untouched(sink, &BTreeSet::new())
    }

    /// Whether the diff touches a function that holds one of `sites`. For a pre-existing finding
    /// that function is neither the source's nor the sink's: the known limit of the certificate.
    pub(super) fn touches_function_of<'s>(
        &self,
        sites: impl IntoIterator<Item = (&'s str, usize)>,
    ) -> bool {
        let sites: BTreeSet<_> = sites.into_iter().collect();
        self.touched.iter().any(|(file, lines)| {
            let Some(parsed) = self.files.get(*file) else {
                return false;
            };
            let extents: BTreeSet<Extent> = lines
                .iter()
                .flat_map(|line| innermost_functions(parsed, *line))
                .map(|function| extent(parsed, &function))
                .collect();
            sites.iter().any(|(site_file, line)| {
                site_file == file && extents.iter().any(|(a, b)| (*a..=*b).contains(line))
            })
        })
    }

    fn is_added(&self, (file, line): &Site) -> bool {
        self.added.contains(&(file.as_str(), *line))
    }

    /// False when a touched line has a part in a function holding `site`, and when the functions
    /// around `site` cannot be trusted (an unloaded file, a parse error). A module-level site is
    /// held by no function; there only its own line counts.
    fn is_untouched(&self, (file, line): &Site, spans: &BTreeSet<(usize, usize)>) -> bool {
        let Some(parsed) = self.files.get(file) else {
            return false;
        };
        let none = BTreeSet::new();
        let touched = self.touched.get(file.as_str()).unwrap_or(&none);
        if touched.contains(line) {
            return false;
        }
        let holding = holding_functions(parsed, *line, spans);
        if holding.is_empty() {
            return !parsed.tree.root_node().has_error();
        }
        holding.iter().all(|function| {
            let (first, last) = extent(parsed, function);
            !has_error(parsed, function)
                && touched.range(first..=last).next().is_none()
                && !touches_surroundings(parsed, *function, touched)
                && !self.mentions_one_of(&mentions::names(parsed, *function))
        }) && !self.mentions_a_caller(file, *line, &holding)
    }

    fn mentions_one_of(&self, names: &BTreeSet<String>) -> bool {
        names.iter().any(|name| self.words.contains(name))
    }

    /// Whether a function that calls one of `holding`, directly or through others, is mentioned.
    /// Calls of any confidence count.
    fn mentions_a_caller(&self, file: &str, line: usize, holding: &[Node<'_>]) -> bool {
        let Some(graph) = self.graph else {
            return false;
        };
        let callables = self.files[file].language.callable_boundary_node_types();
        let starts = holding
            .iter()
            .flat_map(|function| std::iter::successors(Some(*function), Node::parent))
            .filter(|node| callables.contains(&node.kind()))
            .map(|node| node.start_position().row + 1);
        let called: BTreeSet<_> = std::iter::once(line)
            .chain(starts)
            .flat_map(|line| {
                let named = graph.function_at(file, line);
                [named, graph.function_at_including_anonymous(file, line)]
            })
            .flatten()
            .map(|(node, _)| node)
            .collect();
        let callers: BTreeSet<_> = called
            .into_iter()
            .flat_map(|node| graph.callers_of_node_for_flow(node))
            .filter_map(|(node, _)| graph.to_function_id(node))
            .collect();
        callers.iter().any(|caller| {
            let mut names = BTreeSet::from([caller.name.clone()]);
            if let Some(parsed) = self.files.get(&caller.file) {
                for node in holding_functions(parsed, caller.start_line, &BTreeSet::new()) {
                    names.extend(mentions::names(parsed, node));
                }
            }
            self.mentions_one_of(&names)
        })
    }
}

/// Whether a touched line belongs to the statement `function` stands in and to no body of another
/// callable there, or to a class around it rather than to one of the methods of the class.
fn touches_surroundings(
    parsed: &ParsedFile,
    function: Node<'_>,
    touched: &BTreeSet<usize>,
) -> bool {
    let callables = parsed.language.callable_boundary_node_types();
    let is_body = |node: &Node<'_>| {
        node.parent().is_some_and(|parent| {
            let body = parent.child_by_field_name("body");
            callables.contains(&parent.kind()) && body.is_some_and(|body| body.id() == node.id())
        })
    };
    let ends = |node: &Node<'_>| {
        node.parent().is_none_or(|parent| is_class(&parent))
            || node.kind() == "statement_list"
            || is_body(node)
    };
    let mut statement = function;
    while let Some(parent) = statement.parent().filter(|parent| !ends(parent)) {
        statement = parent;
    }
    let outside_bodies = |leaf: &Node<'_>| {
        let mut node = *leaf;
        while node.id() != statement.id() {
            match node.parent() {
                Some(parent) if !is_body(&node) => node = parent,
                _ => return false,
            }
        }
        true
    };
    let (first, last) = extent(parsed, &statement);
    let mut lines = touched.range(first..=last);
    if lines.any(|line| on_row(parsed, *line).iter().any(outside_bodies)) {
        return true;
    }
    let mut node = function;
    while let Some(parent) = node.parent() {
        node = parent;
        let own = |leaf| owning_class(parsed, leaf, &callables) == Some(node.id());
        let (first, last) = extent(parsed, &node);
        if is_class(&node)
            && touched
                .range(first..=last)
                .any(|line| on_row(parsed, *line).into_iter().any(own))
        {
            return true;
        }
    }
    false
}

fn is_class(node: &Node<'_>) -> bool {
    // The keyword `class` is a token of the kind `class`.
    node.is_named()
        && matches!(
            node.kind(),
            "class_definition"
                | "class_declaration"
                | "abstract_class_declaration"
                | "class"
                | "class_specifier"
                | "struct_specifier"
                | "impl_item"
        )
}

/// The class `leaf` is a part of, its decorators and heading included; `None` for a part of a
/// method or of a method's decorators.
fn owning_class(parsed: &ParsedFile, leaf: Node<'_>, callables: &[&str]) -> Option<usize> {
    let mut node = leaf;
    loop {
        let decorated = match node.kind() {
            "decorated_definition" => node.child_by_field_name("definition"),
            "export_statement" => node.child_by_field_name("declaration"),
            _ => None,
        };
        if let Some(class) = decorated.filter(is_class) {
            return Some(class.id());
        }
        if is_class(&node) {
            return Some(node.id());
        }
        let of_method = node.kind() == "decorator"
            && node
                .parent()
                .is_some_and(|parent| parent.kind() == "class_body");
        if of_method
            || callables.contains(&node.kind())
            || parsed.cpp_wrapped_function(node).is_some()
        {
            return None;
        }
        node = node.parent()?;
    }
}

/// The tokens on `line`, comments aside.
fn on_row(parsed: &ParsedFile, line: usize) -> Vec<Node<'_>> {
    fn collect<'t>(node: Node<'t>, row: usize, found: &mut Vec<Node<'t>>) {
        let rows = node.start_position().row..=node.end_position().row;
        if !rows.contains(&row) || is_comment(&node) {
            return;
        }
        if node.child_count() == 0 {
            // The newline and indentation tokens of a grammar hold no text.
            if node.end_byte() > node.start_byte() {
                found.push(node);
            }
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect(child, row, found);
        }
    }
    let mut found = Vec::new();
    collect(parsed.tree.root_node(), line.saturating_sub(1), &mut found);
    found.retain(|leaf| !parsed.node_text(leaf).trim().is_empty());
    found
}

fn is_comment(node: &Node<'_>) -> bool {
    node.kind().ends_with("comment")
}

/// The line of the first function or class that starts at `line` or below it.
fn first_definition(parsed: &ParsedFile, line: usize) -> Option<usize> {
    fn first(node: Node<'_>, row: usize, kinds: &[&str]) -> Option<usize> {
        if node.end_position().row < row {
            return None;
        }
        let start = node.start_position().row;
        if start >= row && (kinds.contains(&node.kind()) || is_class(&node)) {
            return Some(start + 1);
        }
        let mut cursor = node.walk();
        let found = node
            .named_children(&mut cursor)
            .find_map(|child| first(child, row, kinds));
        found
    }
    let kinds = parsed.language.function_node_types();
    first(parsed.tree.root_node(), line.saturating_sub(1), &kinds)
}

/// The function that owns `node`, itself included: the innermost one around it. Handlers are
/// often callbacks inside one long setup function, so an outer function is not counted.
fn owner<'t>(parsed: &ParsedFile, node: Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    let mut at = Some(node);
    while let Some(node) = at {
        let class = node.kind() == "decorated_definition"
            && node
                .child_by_field_name("definition")
                .is_some_and(|inner| is_class(&inner));
        if kinds.contains(&node.kind()) && !class {
            return Some(node);
        }
        if let Some(definition) = parsed.cpp_wrapped_function(node) {
            return Some(definition);
        }
        at = node.parent();
    }
    None
}

/// The functions that hold a site: the owners of `spans` when every span is a value on `line`,
/// else the owners of all the code on `line`.
fn holding_functions<'t>(
    parsed: &'t ParsedFile,
    line: usize,
    spans: &BTreeSet<(usize, usize)>,
) -> Vec<Node<'t>> {
    let kinds = parsed.language.function_node_types();
    let root = parsed.tree.root_node();
    let value = |(start, end): &(usize, usize)| {
        root.descendant_for_byte_range(*start, *end)
            .filter(|node| end > start && node.start_position().row + 1 == line)
    };
    let mut nodes: Vec<Node<'t>> = spans.iter().filter_map(value).collect();
    if nodes.is_empty() || nodes.len() < spans.len() {
        nodes = on_row(parsed, line);
    }
    if nodes.is_empty() {
        return innermost_functions(parsed, line);
    }
    let mut seen = BTreeSet::new();
    nodes
        .into_iter()
        .filter_map(|node| owner(parsed, node, &kinds))
        .filter(|function| seen.insert(function.id()))
        .collect()
}

/// The functions around `line` that hold no smaller one there.
fn innermost_functions(parsed: &ParsedFile, line: usize) -> Vec<Node<'_>> {
    fn collect<'t>(
        parsed: &ParsedFile,
        node: Node<'t>,
        row: usize,
        kinds: &[&str],
        found: &mut Vec<Node<'t>>,
    ) {
        if !(node.start_position().row..=node.end_position().row).contains(&row) {
            return;
        }
        let before = found.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect(parsed, child, row, kinds, found);
        }
        if found.len() == before {
            found.extend(if kinds.contains(&node.kind()) {
                Some(node)
            } else {
                parsed.cpp_wrapped_function(node)
            });
        }
    }
    let mut found = Vec::new();
    let kinds = parsed.language.function_node_types();
    collect(
        parsed,
        parsed.tree.root_node(),
        line.saturating_sub(1),
        &kinds,
        &mut found,
    );
    found
}

/// The node of a definition with everything attached to it, and the decorators and attributes
/// before it (TypeScript and Rust keep them as siblings, comments between them included).
fn attached<'t>(parsed: &ParsedFile, definition: &Node<'t>) -> (Node<'t>, Vec<Node<'t>>) {
    let whole = parsed.function_extent(*definition);
    let whole = whole
        .parent()
        .filter(|parent| matches!(parent.kind(), "decorated_definition" | "export_statement"))
        .unwrap_or(whole);
    let mut before = Vec::new();
    let mut at = whole.prev_sibling();
    while let Some(node) = at {
        if matches!(node.kind(), "decorator" | "attribute_item") {
            before.push(node);
        } else if !is_comment(&node) {
            break;
        }
        at = node.prev_sibling();
    }
    (whole, before)
}

fn extent(parsed: &ParsedFile, definition: &Node<'_>) -> Extent {
    let (whole, before) = attached(parsed, definition);
    let first = before.last().unwrap_or(&whole);
    (first.start_position().row + 1, whole.end_position().row + 1)
}

fn has_error(parsed: &ParsedFile, definition: &Node<'_>) -> bool {
    let (whole, before) = attached(parsed, definition);
    whole.has_error() || before.iter().any(Node::has_error)
}

#[cfg(test)]
mod tests;
