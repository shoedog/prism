//! Binding names for Python keyword eligibility. The positional walk keeps its
//! existing scope scan and cutoff rules.

use std::borrow::Cow;
use std::collections::BTreeMap;
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

use super::super::syntax::{children, lhs_rhs};
use crate::ast::{python::deferred::type_alias_name, ParsedFile};

pub(super) fn definition_name(node: Node<'_>) -> Option<Node<'_>> {
    matches!(node.kind(), "function_definition" | "class_definition")
        .then(|| node.child_by_field_name("name"))
        .flatten()
}

fn scoped_parent(parent: Node<'_>, child: Node<'_>) -> bool {
    matches!(
        parent.kind(),
        "function_definition" | "class_definition" | "lambda"
    ) && parent.child_by_field_name("body") == Some(child)
}

pub(in crate::cpg) fn lexical_scope(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        if scoped_parent(parent, node) {
            return parent;
        }
        node = parent;
    }
    node
}

pub(in crate::cpg) fn identifier(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.nfkc().collect())
    }
}

type Names<'tree> = BTreeMap<Cow<'tree, str>, Vec<Node<'tree>>>;
type Declarations<'tree> = BTreeMap<(usize, Cow<'tree, str>), Node<'tree>>;

#[derive(Default)]
pub(in crate::cpg) struct ScopeNames<'tree> {
    scopes: BTreeMap<usize, Names<'tree>>,
    attributes: Names<'tree>,
}

impl<'tree> ScopeNames<'tree> {
    pub(in crate::cpg) fn read(parsed: &'tree ParsedFile) -> Self {
        let root = parsed.tree.root_node();
        let mut names = Self::default();
        let mut directives = Declarations::new();
        let mut stack = vec![(root, root)];
        while let Some((scope, node)) = stack.pop() {
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor).map(|child| {
                (
                    if scoped_parent(node, child) {
                        node
                    } else {
                        scope
                    },
                    child,
                )
            }));
            match node.kind() {
                "global_statement" | "nonlocal_statement" => {
                    for name in children(node)
                        .into_iter()
                        .filter(|n| n.kind() == "identifier")
                    {
                        directives.insert((scope.id(), identifier(parsed.node_text(&name))), node);
                    }
                    continue;
                }
                _ => {}
            }
            names.visit_binders(parsed, scope, node);
        }

        // Declarations alone do not mutate anything. Route the writes of a
        // declaring scope to the module or the first enclosing function cell.
        let mut writes = Vec::new();
        for ((scope, name), directive) in &directives {
            let Some(bound) = names
                .scopes
                .get_mut(scope)
                .and_then(|local| local.remove(name.as_ref()))
            else {
                continue;
            };
            writes.push((name.clone(), *directive, bound));
        }
        for (name, directive, bound) in writes {
            let destination = if directive.kind() == "global_statement" {
                Some(root)
            } else {
                let mut scope = lexical_scope(lexical_scope(directive));
                while scope != root {
                    if scope.kind() == "function_definition"
                        && (names.scope_names(scope, &name).next().is_some()
                            || parsed.python_has_formal(&scope, &name))
                    {
                        break;
                    }
                    scope = lexical_scope(scope);
                }
                (scope != root).then_some(scope)
            };
            if let Some(scope) = destination {
                let entries = names
                    .scopes
                    .entry(scope.id())
                    .or_default()
                    .entry(name)
                    .or_default();
                // A function may run before the source position of its write.
                // Keep the directive as the marker for descriptor cutoff checks.
                entries.push(directive);
                entries.extend(bound);
            }
        }
        names
    }

    fn visit_binders(&mut self, parsed: &'tree ParsedFile, scope: Node<'tree>, node: Node<'tree>) {
        let kind = node.kind();
        let mut targets = Vec::new();
        if let Some(name) = definition_name(node) {
            targets.push(name);
        } else if let Some(lhs) = lhs_rhs(node).0 {
            if kind != "assignment" || node.child_by_field_name("right").is_some() {
                targets.push(lhs);
            }
        } else {
            match kind {
                "for_statement" => targets.extend(node.child_by_field_name("left")),
                "as_pattern" | "except_clause" => {
                    targets.extend(after_as(node).or_else(|| node.child_by_field_name("alias")));
                }
                "except_group_clause" => targets.extend(after_as(node)),
                "delete_statement" => targets.extend(children(node)),
                "type_alias_statement" => targets.extend(type_alias_name(node)),
                "import_statement" | "import_from_statement" | "future_import_statement" => {
                    let mut cursor = node.walk();
                    for item in node.children_by_field_name("name", &mut cursor) {
                        targets.extend(match item.kind() {
                            "dotted_name" => item.named_child(0),
                            "aliased_import" => item.child_by_field_name("alias"),
                            "identifier" => Some(item),
                            _ => None,
                        });
                    }
                }
                "case_clause" => {
                    for pattern in children(node)
                        .into_iter()
                        .filter(|n| n.kind() == "case_pattern")
                    {
                        capture_targets(pattern, &mut targets);
                    }
                }
                _ => {}
            }
        }
        while let Some(target) = targets.pop() {
            match target.kind() {
                "identifier" if parsed.node_text(&target) != "_" || kind != "case_clause" => {
                    self.scopes
                        .entry(scope.id())
                        .or_default()
                        .entry(identifier(parsed.node_text(&target)))
                        .or_default()
                        .push(node);
                }
                "attribute" => {
                    if let Some(name) = target.child_by_field_name("attribute") {
                        self.attributes
                            .entry(identifier(parsed.node_text(&name)))
                            .or_default()
                            .push(target);
                    }
                }
                "as_pattern_target"
                | "pattern_list"
                | "expression_list"
                | "tuple_pattern"
                | "list_pattern"
                | "list_splat_pattern"
                | "parenthesized_expression"
                | "tuple"
                | "list"
                | "list_splat" => targets.extend(children(target)),
                _ => {}
            }
        }
    }

    pub(in crate::cpg) fn scope_names(
        &self,
        scope: Node<'tree>,
        name: &str,
    ) -> impl Iterator<Item = Node<'tree>> + '_ {
        let names = self.scopes.get(&scope.id());
        names
            .and_then(|names| names.get(identifier(name).as_ref()))
            .into_iter()
            .flatten()
            .copied()
    }

    pub(in crate::cpg) fn before(&self, scope: Node<'tree>, name: &str, cutoff: usize) -> bool {
        self.scope_names(scope, name).any(|node| {
            node.start_byte() < cutoff
                || matches!(node.kind(), "global_statement" | "nonlocal_statement")
        })
    }

    pub(in crate::cpg) fn attribute_stores(&self, name: &str) -> &[Node<'tree>] {
        self.attributes
            .get(identifier(name).as_ref())
            .map_or(&[], Vec::as_slice)
    }
}

fn after_as(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let found = node.named_children(&mut cursor).find(|child| {
        child
            .prev_sibling()
            .is_some_and(|token| token.kind() == "as")
    });
    found
}

fn capture_targets<'tree>(node: Node<'tree>, out: &mut Vec<Node<'tree>>) {
    match node.kind() {
        "dotted_name" if node.named_child_count() == 1 => out.extend(node.named_child(0)),
        "identifier" => out.push(node),
        "as_pattern" | "splat_pattern" | "case_pattern" | "list_pattern" | "tuple_pattern"
        | "union_pattern" => {
            for child in children(node) {
                capture_targets(child, out);
            }
        }
        "class_pattern" | "keyword_pattern" => {
            for child in children(node).into_iter().skip(1) {
                capture_targets(child, out);
            }
        }
        "dict_pattern" => {
            let mut cursor = node.walk();
            for child in node.children_by_field_name("value", &mut cursor) {
                capture_targets(child, out);
            }
            for child in children(node)
                .into_iter()
                .filter(|n| n.kind() == "splat_pattern")
            {
                capture_targets(child, out);
            }
        }
        _ => {}
    }
}
