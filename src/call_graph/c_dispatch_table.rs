//! Level 2 certifies same-file C arrays by accounting for every use of their name.

use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

#[path = "c_dispatch_table/syntax.rs"]
mod syntax;
use syntax::{callee, children, declarator, field, Layout, Shape, SubscriptUse, Targets, Types};

type Span = (usize, usize);
type Table<'a> = (Node<'a>, Shape, Node<'a>);
type Calls<'a> = Vec<(Span, Option<&'a str>)>;
type MacroSafety<'a> = (bool, bool, Option<&'a str>);

#[derive(Default)]
pub(super) struct DispatchTables<'a> {
    tables: Vec<Targets<'a>>,
    calls: HashMap<Span, (usize, Option<&'a str>)>,
}

#[derive(Default)]
struct Census<'a> {
    arrays: HashMap<&'a str, Vec<Table<'a>>>,
    calls: HashMap<&'a str, Calls<'a>>,
    declarations: HashSet<&'a str>,
    nonfunctions: HashSet<&'a str>,
    allowed_declarators: HashSet<usize>,
    refused: HashSet<&'a str>,
    macros: HashMap<&'a str, MacroSafety<'a>>,
    arguments: Vec<(&'a str, &'a str, bool)>,
    pointees: HashMap<&'a str, HashSet<&'a str>>,
    types: Types<'a>,
}

impl<'a> DispatchTables<'a> {
    pub(super) fn new(root: Node<'a>, source: &'a str, known: &BTreeSet<String>) -> Self {
        if root.end_byte() != source.len() {
            return Self::default();
        }
        let mut census = Census::default();
        census.walk(root, source);
        for &(name, callee, count) in &census.arguments {
            let counts = census.macros.get(callee).is_none_or(|m| m.1);
            if count && (!counts || known.contains(callee) || census.declarations.contains(callee))
                || !count && !census.macro_reads(callee)
            {
                census.refused.insert(name);
            }
        }

        let mut result = Self::default();
        let mut layouts = HashMap::<_, Option<Layout>>::new();
        let is_macro = |name: &str| census.macros.contains_key(name);
        for (name, sites) in census.calls {
            if census.refused.contains(name) {
                continue;
            }
            let Some(&[(base, element, list)]) = census.arrays.get(name).map(Vec::as_slice) else {
                continue;
            };
            let Ok(record) = census.types.record(source, base, element, is_macro) else {
                continue;
            };
            let layout = record.and_then(|record| {
                layouts
                    .entry(record.id())
                    .or_insert_with(|| census.types.layout(source, record, is_macro))
                    .as_ref()
            });
            if record.is_some() && layout.is_none()
                || census.pointees.get(name).is_some_and(|fields| {
                    !layout.is_some_and(|row| fields.iter().all(|field| row.is_pointer(field)))
                })
            {
                continue;
            }
            let called: HashSet<_> = sites
                .iter()
                .map(|&(_, selection)| selection)
                .filter(|selection| selection.is_some() == layout.is_some())
                .collect();
            if called.is_empty() {
                continue;
            }
            let Some(targets) = Targets::read(
                source,
                list,
                layout,
                &called,
                |target| known.contains(target) && !census.nonfunctions.contains(target),
                |name| census.types.has_alias(name) && !is_macro(name),
            ) else {
                continue;
            };
            let id = result.tables.len();
            result.tables.push(targets);
            result
                .calls
                .extend(sites.into_iter().filter_map(|(span, selection)| {
                    called
                        .contains(&selection)
                        .then_some((span, (id, selection)))
                }));
        }
        result
    }

    pub(super) fn targets(&self, span: Span) -> impl Iterator<Item = &'a str> + '_ {
        self.calls
            .get(&span)
            .into_iter()
            .flat_map(|&(id, selection)| self.tables[id].get(selection))
    }

    pub(super) fn certifies(&self, span: Span) -> bool {
        self.calls.contains_key(&span)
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
                "preproc_def" | "preproc_function_def" | "ERROR" => {
                    self.define_macro(&source[node.start_byte()..])
                }
                "preproc_arg" if parent.is_some_and(|p| p.kind() == "preproc_call") => {
                    self.refused.extend(
                        text(node).split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')),
                    );
                }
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
                let ty = field(node, "type")
                    .filter(|_| global && !node.has_error())
                    .map(|base| (base, shape, element));
                self.types.define_alias(name, ty);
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

    fn define_macro(&mut self, text: &'a str) {
        let Some((name, safe)) = syntax::macro_definition(text, |token| {
            self.refused.insert(token);
        }) else {
            return;
        };
        self.macros
            .entry(name)
            .and_modify(|prior| {
                prior.0 &= safe.0 && prior.2 == safe.2;
                prior.1 &= safe.1;
            })
            .or_insert(safe);
        self.nonfunctions.insert(name);
        self.refused.insert(name);
    }

    fn macro_reads(&self, mut callee: &'a str) -> bool {
        let mut seen = HashSet::new();
        while let Some(&(reads, _, alias)) = self.macros.get(callee) {
            if !reads || !seen.insert(callee) {
                return false;
            }
            let Some(next) = alias else { break };
            callee = next;
        }
        true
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
                match syntax::subscript_use(p, parents) {
                    SubscriptUse::Read => return,
                    SubscriptUse::Argument(callee) => {
                        self.arguments
                            .push((name, &source[callee.byte_range()], false));
                        return;
                    }
                    SubscriptUse::Pointee(field) => {
                        self.pointees
                            .entry(name)
                            .or_default()
                            .insert(&source[field.byte_range()]);
                        return;
                    }
                    SubscriptUse::Write => {}
                }
            } else if in_sizeof && child.kind() != "type_identifier" {
                return;
            } else if p.kind() == "argument_list" && syntax::single_argument(p) {
                if let Some(callee) = syntax::argument_callee(parents.next()) {
                    self.arguments
                        .push((name, &source[callee.byte_range()], true));
                    return;
                }
            }
        }
        self.refused.insert(name);
    }
}
