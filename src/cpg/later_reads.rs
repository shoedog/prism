//! Byte-keyed reads that feed only their own call argument binding.

use super::var_index::VarIndex;
use super::walk_proofs::syntax::{ancestors, args};
use super::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::go::qualifier_scope::{Descent, GoFileBindings};
use crate::ast::python::read_roles::reads_name;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin};
use crate::languages::Language;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use petgraph::Direction::Incoming;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

type Graph = DiGraph<CpgNode, CpgEdge>;

fn supported(language: Language) -> bool {
    matches!(language, Language::Python | Language::Go)
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Read {
    pub(super) site: CallSite,
    pub(super) slot: usize,
}

impl CodePropertyGraph {
    /// A physical argument-only Use. It does not participate in the line projection.
    pub fn is_later_argument_read(&self, node: NodeIndex) -> bool {
        self.later_read(node).is_some()
    }

    pub(super) fn later_read(&self, node: NodeIndex) -> Option<&Read> {
        self.later_reads.get(&node.index())
    }
}

#[derive(Default)]
pub(super) struct Candidates<'a> {
    by_call: BTreeMap<(&'a str, usize, usize), Vec<(std::ops::Range<usize>, NodeIndex)>>,
    nodes: BTreeMap<usize, (Read, NodeIndex)>,
}

impl<'a> Candidates<'a> {
    pub(super) fn collect(
        calls: &'a CallGraph,
        files: &BTreeMap<String, ParsedFile>,
        lookup: &VarIndex,
        graph: &mut Graph,
    ) -> Self {
        let mut candidates = Self::default();
        let mut current_file = None;
        let sites = calls
            .calls
            .values()
            .flatten()
            .chain(calls.python_constructors.incoming().map(|(_, site)| site));
        for site in sites {
            let caller = &site.caller;
            let Some(parsed) = files.get(&caller.file).filter(|p| supported(p.language)) else {
                continue;
            };
            let key = (caller.file.as_str(), site.start_byte, site.end_byte);
            let Some(call) = super::go_returns::source_call(parsed, site) else {
                continue;
            };
            if candidates.by_call.contains_key(&key) {
                continue;
            }
            if current_file
                .as_ref()
                .is_none_or(|(file, _)| *file != &caller.file)
            {
                current_file = Some((&caller.file, Facts::new(parsed)));
            }
            let (_, facts) = current_file.as_mut().expect("caller file facts");
            for (slot, arg) in args(call).into_iter().enumerate() {
                let Some(actual) = bare(arg) else { continue };
                let name = parsed.node_text(&actual);
                let line = actual.start_position().row + 1;
                let path = AccessPath::simple(name);
                let Some(first) = lookup.get_ref(
                    graph,
                    super::var_index::VarKeyRef {
                        file: &caller.file,
                        function: &caller.name,
                        function_start_line: caller.start_line,
                        line,
                        path: &path,
                        access: VarAccess::Use,
                    },
                ) else {
                    continue;
                };
                let CpgNode::Variable {
                    start_byte,
                    end_byte,
                    ..
                } = &graph[first]
                else {
                    continue;
                };
                let first_span = (*start_byte, *end_byte);
                if first_span.0 >= actual.start_byte() || !facts.stable(name, first_span, actual) {
                    continue;
                }
                let mut read = graph[first].clone();
                if let CpgNode::Variable {
                    start_byte,
                    end_byte,
                    ..
                } = &mut read
                {
                    *start_byte = actual.start_byte();
                    *end_byte = actual.end_byte();
                }
                let node = graph.add_node(read);
                candidates.nodes.insert(
                    node.index(),
                    (
                        Read {
                            site: site.clone(),
                            slot,
                        },
                        first,
                    ),
                );
                candidates
                    .by_call
                    .entry(key)
                    .or_default()
                    .push((actual.byte_range(), node));
            }
        }
        candidates
    }

    pub(super) fn lookup(
        &self,
        site: &CallSite,
        span: &std::ops::Range<usize>,
    ) -> Option<NodeIndex> {
        if site.origin != CallSiteOrigin::Source {
            return None;
        }
        let reads =
            self.by_call
                .get(&(site.caller.file.as_str(), site.start_byte, site.end_byte))?;
        reads.iter().find_map(|(actual, node)| {
            (span.start <= actual.start && actual.end <= span.end).then_some(*node)
        })
    }

    pub(super) fn contains(&self, node: NodeIndex) -> bool {
        self.nodes.contains_key(&node.index())
    }

    pub(super) fn indices(&self) -> impl Iterator<Item = NodeIndex> + '_ {
        self.nodes.keys().copied().map(NodeIndex::new)
    }

    // Candidate nodes are a suffix of the graph and still have no incident edges.
    // Compact them before return assembly creates more nodes.
    pub(super) fn retain_bound(
        &mut self,
        graph: &mut Graph,
        bound: &BTreeSet<usize>,
    ) -> BTreeMap<usize, usize> {
        self.by_call.clear();
        let mut retained = Vec::new();
        for (index, read) in std::mem::take(&mut self.nodes).into_iter().rev() {
            let node = graph
                .remove_node(NodeIndex::new(index))
                .expect("candidate suffix");
            if bound.contains(&index) {
                retained.push((index, node, read));
            }
        }
        retained
            .into_iter()
            .rev()
            .map(|(old, node, read)| {
                let new = graph.add_node(node).index();
                self.nodes.insert(new, read);
                (old, new)
            })
            .collect()
    }

    pub(super) fn publish(self, graph: &mut Graph) -> BTreeMap<usize, Read> {
        self.nodes
            .into_iter()
            .map(|(index, (read, first))| {
                let node = NodeIndex::new(index);
                if graph
                    .edges(node)
                    .any(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
                {
                    let incoming: Vec<_> = graph
                        .edges_directed(first, Incoming)
                        .filter_map(|edge| {
                            matches!(edge.weight(), CpgEdge::DataFlow(_))
                                .then(|| (edge.source(), edge.weight().clone()))
                        })
                        .collect();
                    for (def, label) in incoming {
                        graph.add_edge(def, node, label);
                    }
                }
                (index, read)
            })
            .collect()
    }
}

fn bare(mut node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "keyword_argument" {
        node = node.child_by_field_name("value")?;
    }
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        node = node
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())?;
    }
    (node.kind() == "identifier").then_some(node)
}

struct Facts<'a> {
    parsed: &'a ParsedFile,
    identifiers_by_scope: BTreeMap<usize, BTreeMap<&'a str, Vec<Node<'a>>>>,
    go: GoFileBindings<'a>,
    descent: Descent<'a>,
}

impl<'a> Facts<'a> {
    fn new(parsed: &'a ParsedFile) -> Self {
        Self {
            parsed,
            identifiers_by_scope: BTreeMap::new(),
            go: GoFileBindings::new(parsed),
            descent: Descent::new(parsed),
        }
    }

    fn stable(&mut self, name: &str, first: (usize, usize), actual: Node<'a>) -> bool {
        let parsed = self.parsed;
        let python = parsed.language == Language::Python;
        let Some(callable) = owner(actual) else {
            return false;
        };
        if callable.has_error() || python && parsed.python_file_hidden_hazard() {
            return false;
        }
        let literal = callable.kind() == "func_literal";
        // A captured variable can be written on this row outside the literal.
        // Check the whole enclosing declaration for writes and address-taking.
        let scope = if literal {
            ancestors(Some(callable))
                .take_while(|node| node.kind() != "source_file")
                .last()
                .unwrap_or(callable)
        } else {
            callable
        };
        let names = self
            .identifiers_by_scope
            .entry(scope.id())
            .or_insert_with(|| identifiers(parsed, scope));
        let Some(sites) = names.get(name) else {
            return false;
        };
        let row = actual.start_position().row;
        let line = parsed.line_start_byte(row + 1)..parsed.line_start_byte(row + 2);
        let go_binding = (!python).then(|| {
            self.go.binding(
                name,
                actual.start_byte(),
                self.descent.path(actual.start_byte()),
            )
        });
        if go_binding
            .as_ref()
            .is_some_and(|binding| !binding.is_local() || binding.decl.is_none())
        {
            return false;
        }
        let mut earliest = None;
        for &site in sites {
            if python {
                if py_write(site, &line) {
                    return false;
                }
            } else {
                if go_addressed(site, &line) || go_write(site, &line) {
                    return false;
                }
            }
            if site.start_position().row != row || python && !reads_name(site) {
                continue;
            }
            if owner(site) != Some(callable) {
                // A different callable cannot supply the representative read.
                // A later read there does not affect a pair within this literal.
                if literal && site.start_byte() > first.0 {
                    continue;
                }
                return false;
            }
            if python
                && (parsed.python_bound_between(site, callable, name)
                    || ancestors(site.parent())
                        .take_while(|n| *n != callable)
                        .any(|n| {
                            matches!(n.kind(), "generator_expression" | "type_alias_statement")
                        }))
            {
                return false;
            }
            if let Some(binding) = &go_binding {
                let at = site.start_byte();
                if &self.go.binding(name, at, self.descent.path(at)) != binding {
                    return false;
                }
            }
            earliest.get_or_insert(site);
        }
        earliest.is_some_and(|node| node.byte_range() == (first.0..first.1))
    }
}

fn owner(node: Node<'_>) -> Option<Node<'_>> {
    ancestors(node.parent())
        .find(|n| {
            matches!(
                n.kind(),
                "function_definition"
                    | "function_declaration"
                    | "method_declaration"
                    | "func_literal"
                    | "lambda"
                    | "class_definition"
            )
        })
        .filter(|n| {
            !matches!(n.kind(), "lambda" | "class_definition")
                && n.child_by_field_name("body")
                    .is_some_and(|body| body.byte_range().contains(&node.start_byte()))
        })
}

fn identifiers<'a>(parsed: &'a ParsedFile, owner: Node<'a>) -> BTreeMap<&'a str, Vec<Node<'a>>> {
    let mut names = BTreeMap::<_, Vec<_>>::new();
    let mut pending = vec![owner];
    while let Some(node) = pending.pop() {
        if node.kind() == "identifier" {
            names.entry(parsed.node_text(&node)).or_default().push(node);
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.named_children(&mut cursor).collect();
        pending.extend(children.into_iter().rev());
    }
    names
}

fn shared_row(node: Node<'_>, line: &std::ops::Range<usize>) -> bool {
    // A compound statement's header ends before its suite. In particular,
    // the parameter list of a function does not write on every body line.
    let mut cursor = node.walk();
    let body = node.named_children(&mut cursor).find(|child| {
        matches!(
            child.kind(),
            "block" | "expression_case" | "type_case" | "default_case" | "communication_case"
        )
    });
    let end = body
        .and_then(|body| body.prev_sibling())
        .map_or_else(|| node.end_byte(), |header| header.end_byte());
    node.start_byte() < line.end && line.start < end
}

// The bare read inherits field contributions too. A direct projected write
// can change those contributions even when the binding itself is unchanged.
fn projected_target(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        let field = match parent.kind() {
            "parenthesized_expression" => None,
            "attribute" => Some("object"),
            "subscript" => Some("value"),
            "selector_expression" | "index_expression" => Some("operand"),
            "unary_expression"
                if parent
                    .child_by_field_name("operator")
                    .is_some_and(|op| op.kind() == "*") =>
            {
                Some("operand")
            }
            _ => break,
        };
        if field.is_some_and(|field| parent.child_by_field_name(field) != Some(node)) {
            break;
        }
        node = parent;
    }
    node
}

fn py_write(node: Node<'_>, line: &std::ops::Range<usize>) -> bool {
    if node.parent().is_some_and(|parent| {
        (parent.kind() == "keyword_argument" && parent.child_by_field_name("name") == Some(node))
            || (parent.kind() == "attribute"
                && parent.child_by_field_name("attribute") == Some(node))
    }) {
        return false;
    }
    if reads_name(node) {
        let target = projected_target(node);
        let holder = ancestors(target.parent()).find(|n| {
            !matches!(
                n.kind(),
                "tuple"
                    | "list"
                    | "tuple_pattern"
                    | "list_pattern"
                    | "pattern_list"
                    | "expression_list"
                    | "list_splat"
                    | "list_splat_pattern"
            )
        });
        let writes = holder.is_some_and(|n| match n.kind() {
            "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => n
                .child_by_field_name("left")
                .is_some_and(|left| left.byte_range().contains(&target.start_byte())),
            "as_pattern_target" | "delete_statement" => true,
            _ => false,
        });
        if !writes {
            return false;
        }
    }
    ancestors(node.parent())
        .take_while(|parent| !matches!(parent.kind(), "block" | "module"))
        .filter(|parent| {
            matches!(
                parent.kind(),
                "expression_statement"
                    | "return_statement"
                    | "assert_statement"
                    | "raise_statement"
                    | "if_statement"
                    | "elif_clause"
                    | "while_statement"
                    | "match_statement"
                    | "for_statement"
                    | "with_statement"
                    | "delete_statement"
                    | "import_statement"
                    | "import_from_statement"
                    | "case_clause"
                    | "except_clause"
                    | "function_definition"
                    | "class_definition"
                    | "global_statement"
                    | "nonlocal_statement"
                    | "type_alias_statement"
            )
        })
        .any(|statement| shared_row(statement, line))
}

fn go_write(node: Node<'_>, line: &std::ops::Range<usize>) -> bool {
    let target = projected_target(node);
    if !crate::data_flow::is_plain_write_site(target) {
        return false;
    }
    ancestors(target.parent())
        .take_while(|n| !matches!(n.kind(), "block" | "statement_list" | "source_file"))
        .any(|statement| shared_row(statement, line))
}

fn go_addressed(node: Node<'_>, line: &std::ops::Range<usize>) -> bool {
    ancestors(node.parent())
        .take_while(|parent| {
            matches!(
                parent.kind(),
                "parenthesized_expression"
                    | "unary_expression"
                    | "selector_expression"
                    | "index_expression"
                    | "slice_expression"
            )
        })
        .any(|parent| {
            parent
                .child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "&")
                && ancestors(Some(parent))
                    .take_while(|n| !matches!(n.kind(), "block" | "statement_list" | "source_file"))
                    .any(|statement| shared_row(statement, line))
        })
}
