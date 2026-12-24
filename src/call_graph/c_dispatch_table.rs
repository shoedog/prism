//! Level 2 certifies same-file C arrays by accounting for every use of their name.

use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

#[path = "c_dispatch_table/syntax.rs"]
mod syntax;
use syntax::{callee, children, declarator, field, words, Layout, Shape, Targets, Types};

type Span = (usize, usize);
type Selection<'a> = Option<&'a str>;
type Table<'a> = (Node<'a>, Shape, Node<'a>);
type Calls<'a> = Vec<(Span, Selection<'a>)>;

#[derive(Default)]
pub(super) struct DispatchTables<'a> {
    tables: Vec<Targets<'a>>,
    calls: HashMap<Span, (usize, Selection<'a>)>,
}

#[derive(Default)]
struct Census<'a> {
    arrays: HashMap<&'a str, Vec<Table<'a>>>,
    calls: HashMap<&'a str, Calls<'a>>,
    declarations: HashSet<&'a str>,
    nonfunctions: HashSet<&'a str>,
    allowed_declarators: HashSet<usize>,
    refused: HashSet<&'a str>,
    macros: HashMap<&'a str, bool>,
    single_args: HashSet<usize>,
    count_uses: Vec<(&'a str, &'a str)>,
    types: Types<'a>,
}

impl<'a> DispatchTables<'a> {
    pub(super) fn new(root: Node<'a>, source: &'a str, known: &BTreeSet<String>) -> Self {
        if root.end_byte() != source.len() {
            return Self::default();
        }
        let mut census = Census::default();
        census.walk(root, source);
        for (name, callee) in census.count_uses {
            if known.contains(callee)
                || census.declarations.contains(callee)
                || census.macros.get(callee) == Some(&false)
            {
                census.refused.insert(name);
            }
        }

        let mut result = Self::default();
        let mut layouts = HashMap::<_, Option<Layout>>::new();
        for (name, sites) in census.calls {
            if census.refused.contains(name) {
                continue;
            }
            let Some(&[(base, element, list)]) = census.arrays.get(name).map(Vec::as_slice) else {
                continue;
            };
            let layout = census
                .types
                .record(source, base, element)
                .and_then(|record| {
                    layouts
                        .entry(record.id())
                        .or_insert_with(|| census.types.layout(source, record))
                        .as_ref()
                });
            let Some(targets) = Targets::read(
                source,
                list,
                layout,
                |target| known.contains(target) && !census.nonfunctions.contains(target),
                |name| census.types.has_alias(name) && !census.macros.contains_key(name),
            ) else {
                continue;
            };
            let id = result.tables.len();
            result.tables.push(targets);
            result.calls.extend(
                sites
                    .into_iter()
                    .map(|(span, selection)| (span, (id, selection))),
            );
        }
        result
    }

    pub(super) fn targets(&self, span: Span) -> impl Iterator<Item = &'a str> + '_ {
        self.calls
            .get(&span)
            .into_iter()
            .flat_map(|&(id, selection)| self.tables[id].get(selection))
    }
}

impl<'a> Census<'a> {
    fn walk(&mut self, root: Node<'a>, source: &'a str) {
        // Node::parent searches from the root. Keep the path on the heap instead.
        let mut path = Vec::new();
        let mut work = vec![(root, 0, false, false, false)];
        while let Some((node, depth, in_sizeof, callable, inactive)) = work.pop() {
            path.truncate(depth);
            let parent = path.last().copied();
            let global = depth == 1;
            let text = |node: Node<'_>| &source[node.byte_range()];
            let kind = node.kind();
            match kind {
                "declaration"
                | "type_definition"
                | "parameter_declaration"
                | "function_definition" => {
                    self.declare(source, node, global);
                }
                "struct_specifier" if field(node, "body").is_some() => {
                    self.types.define_struct(
                        source,
                        node,
                        global
                            || depth == 2
                                && parent.is_some_and(|p: Node<'_>| {
                                    matches!(p.kind(), "declaration" | "type_definition")
                                }),
                    );
                }
                "preproc_def" | "preproc_function_def" => {
                    if let Some(name) = field(node, "name") {
                        let name = text(name);
                        let safe = kind == "preproc_function_def"
                            && field(node, "value").is_some_and(|body| {
                                let body = text(body);
                                words(body).any(|word| word == "sizeof")
                                    && !["=", "++", "--", "{", ";"]
                                        .iter()
                                        .any(|op| body.contains(op))
                            });
                        self.macros
                            .entry(name)
                            .and_modify(|prior| *prior &= safe)
                            .or_insert(safe);
                        self.nonfunctions.insert(name);
                        self.refused.insert(name);
                    }
                }
                "argument_list" if syntax::single_argument(node) => {
                    self.single_args.insert(node.id());
                }
                "preproc_arg" => self.refused.extend(words(text(node))),
                "identifier" | "type_identifier" | "statement_identifier" => {
                    let name = text(node);
                    if parent.is_some_and(|p| {
                        matches!(p.kind(), "enumerator" | "parameter_list")
                            && (field(p, "name") == Some(node) || p.kind() == "parameter_list")
                    }) {
                        self.declarations.insert(name);
                        self.nonfunctions.insert(name);
                        self.refused.insert(name);
                    }
                    if !self.allowed_declarators.contains(&node.id()) {
                        self.check_use(name, node, &path, source, in_sizeof);
                    }
                }
                "call_expression" if callable && !inactive => {
                    if let Some((name, selection)) = field(node, "function").and_then(callee) {
                        self.calls
                            .entry(text(name))
                            .or_default()
                            .push(((node.start_byte(), node.end_byte()), selection.map(text)));
                    }
                }
                _ => {}
            }
            path.push(node);
            let callable = if kind == "function_definition" {
                !node.has_error()
            } else {
                callable
            };
            let in_sizeof = in_sizeof || kind == "sizeof_expression";
            let zero_branch = kind == "preproc_if"
                && field(node, "condition").is_some_and(|cond| text(cond) == "0");
            let alternative = field(node, "alternative");
            work.extend(children(node).map(|child| {
                let inactive = inactive || zero_branch && alternative != Some(child);
                (child, depth + 1, in_sizeof, callable, inactive)
            }));
        }
    }

    fn declare(&mut self, source: &'a str, node: Node<'a>, global: bool) {
        let mut cursor = node.walk();
        for decl in node.children_by_field_name("declarator", &mut cursor) {
            let Some((id, shape, element)) = declarator(decl) else {
                continue;
            };
            let name = &source[id.byte_range()];
            self.declarations.insert(name);
            if shape != Shape::Function
                || matches!(node.kind(), "type_definition" | "parameter_declaration")
            {
                self.nonfunctions.insert(name);
            }
            if node.kind() == "type_definition" {
                self.types.define_alias(
                    name,
                    global && !node.has_error(),
                    field(node, "type"),
                    shape,
                );
            }
            if global
                && node.kind() == "declaration"
                && !node.has_error()
                && shape == Shape::Array
                && element != Shape::Array
            {
                self.allowed_declarators.insert(id.id());
                if let (Some(base), Some(list)) = (field(node, "type"), field(decl, "value")) {
                    self.arrays
                        .entry(name)
                        .or_default()
                        .push((base, element, list));
                }
            } else {
                self.refused.insert(name);
            }
        }
    }

    fn check_use(
        &mut self,
        name: &'a str,
        mut child: Node<'a>,
        path: &[Node<'a>],
        source: &'a str,
        in_sizeof: bool,
    ) {
        // Discard transparent parentheses around the name before inspecting its role.
        let mut parents = path.iter().rev().copied();
        let parent = loop {
            match parents.next() {
                Some(p) if p.kind() == "parenthesized_expression" => child = p,
                parent => break parent,
            }
        };
        if let Some(p) = parent {
            if p.kind() == "subscript_expression" && field(p, "argument") == Some(child) {
                if syntax::read_subscript(p, parents) {
                    return;
                }
            } else if in_sizeof && child.kind() != "type_identifier" {
                return;
            } else if self.single_args.contains(&p.id()) {
                if let Some(callee) = parents
                    .next()
                    .and_then(|call| field(call, "function"))
                    .filter(|callee| callee.kind() == "identifier")
                {
                    self.count_uses.push((name, &source[callee.byte_range()]));
                    return;
                }
            }
        }
        self.refused.insert(name);
    }
}
