//! What a C++ class body and a function body declare (#529). A place of a name that is not known to
//! be a use counts as a declaration: whoever asks must decline then.

use super::cpp_parameters::last_name;
use super::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// A method that stands directly in a class.
#[derive(Clone, Copy)]
pub(crate) struct CppMethod<'a> {
    pub node: Node<'a>,
    pub parameters: Node<'a>,
    pub body: bool,
    /// Nothing outside of the class can add to it: it has a body or is deleted.
    pub complete: bool,
    /// It stands in a branch of the preprocessor inside of the class.
    pub conditional: bool,
}

#[derive(Default)]
pub(crate) struct CppMembers<'a> {
    pub methods: BTreeMap<&'a str, Vec<CppMethod<'a>>>,
    /// The names in all other places of the class body.
    pub others: BTreeSet<&'a str>,
    /// An `#include` in the body can declare anything.
    pub includes: bool,
}

pub(crate) fn is_class(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "class_specifier" | "struct_specifier" | "union_specifier"
    ) && node.child_by_field_name("body").is_some()
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

impl ParsedFile {
    fn cpp_text<'a>(&'a self, node: Node<'_>) -> &'a str {
        &self.source[node.byte_range()]
    }

    /// The names inside of `node` at places that are no known use: `m(..)`, `x.m` and `N::m` are.
    /// `skip` leaves out a node.
    fn cpp_declared<'a, 'n>(
        &'a self,
        node: Node<'n>,
        skip: &impl Fn(Node<'n>) -> bool,
        out: &mut BTreeSet<&'a str>,
    ) {
        let mut pending = vec![(node, false)];
        while let Some((node, using)) = pending.pop() {
            let using = using || node.kind() == "using_declaration";
            let mut cursor = node.walk();
            let mut more = cursor.goto_first_child();
            while more {
                let child = cursor.node();
                if child.child_count() > 0 {
                    if !skip(child) {
                        pending.push((child, using));
                    }
                } else if child.kind().ends_with("identifier") && !skip(child) {
                    let used = match node.kind() {
                        "call_expression" => cursor.field_name() == Some("function"),
                        "field_expression" => cursor.field_name() == Some("field"),
                        "qualified_identifier" => !using,
                        _ => false,
                    };
                    if !used {
                        out.insert(self.cpp_text(child));
                    }
                }
                more = cursor.goto_next_sibling();
            }
        }
    }

    /// The names that `function` can declare for the calls in its body. Of a macro call that opens
    /// a body, `TEST_F(F, N) {`, only the body counts.
    pub(crate) fn cpp_locals<'a>(
        &'a self,
        function: Node<'_>,
        body_only: bool,
    ) -> BTreeSet<&'a str> {
        let mut out = BTreeSet::new();
        let own = self.cpp_definition(function).map(|d| d.name);
        let from = match body_only {
            true => function.child_by_field_name("body"),
            false => Some(self.function_extent(function)),
        };
        if let Some(from) = from {
            self.cpp_declared(from, &|node| Some(node) == own, &mut out);
        }
        out
    }

    /// Whether `node` stands in a branch of the preprocessor or in text that was not read. The
    /// guard around a header is no branch.
    pub(crate) fn cpp_conditional(&self, node: Node<'_>) -> bool {
        std::iter::successors(node.parent(), Node::parent).any(|around| {
            around.is_error()
                || (around.kind().starts_with("preproc_") && !self.is_header_guard(around))
        })
    }

    fn is_header_guard(&self, node: Node<'_>) -> bool {
        let name = |n: Node<'_>| n.child_by_field_name("name").map(|n| self.cpp_text(n));
        let mut inner = children(node).into_iter().skip(1);
        node.kind() == "preproc_ifdef"
            && node.child(0).is_some_and(|n| n.kind() == "#ifndef")
            && node.child_by_field_name("alternative").is_none()
            && node.parent().is_some_and(|n| n.parent().is_none())
            && inner
                .find(|n| n.kind() != "comment")
                .is_some_and(|n| n.kind() == "preproc_def" && name(n) == name(node))
    }

    /// The namespaces around `node`, without the nameless ones; `None` inside of anything else.
    pub(crate) fn cpp_namespaces<'a>(&'a self, node: Node<'_>) -> Option<Vec<&'a str>> {
        let mut out = Vec::new();
        for around in std::iter::successors(node.parent(), Node::parent) {
            match around.kind() {
                "namespace_definition" => {
                    out.extend(around.child_by_field_name("name").map(|n| self.cpp_text(n)))
                }
                "translation_unit" | "declaration_list" | "linkage_specification" => {}
                kind if kind.starts_with("preproc_") => {}
                _ => return None,
            }
        }
        Some(out)
    }

    /// The classes of the file with a body, by name.
    pub(crate) fn cpp_classes(&self) -> BTreeMap<&str, Vec<Node<'_>>> {
        let mut out = BTreeMap::<_, Vec<_>>::new();
        let mut cursor = self.tree.walk();
        loop {
            let node = cursor.node();
            if is_class(node) {
                // `B<int>` is another class than `B`, and has its name.
                let name = node.child_by_field_name("name").and_then(|name| {
                    let written = name.child_by_field_name("name");
                    last_name(written.unwrap_or(name))
                });
                if let Some((name, _)) = name {
                    out.entry(self.cpp_text(name)).or_default().push(node);
                }
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return out;
                }
            }
        }
    }

    /// The class that has `function` directly in its body. A friend is no method.
    pub(crate) fn cpp_class_around<'a>(&self, function: Node<'a>) -> Option<Node<'a>> {
        let mut around = function.parent()?;
        while around.kind() == "template_declaration" || around.kind().starts_with("preproc_") {
            around = around.parent()?;
        }
        (around.kind() == "field_declaration_list").then(|| around.parent())?
    }

    pub(crate) fn cpp_members<'a>(&'a self, class: Node<'a>) -> CppMembers<'a> {
        let mut out = CppMembers::default();
        let mut pending: Vec<_> = class
            .child_by_field_name("body")
            .map(|body| (body, false))
            .into_iter()
            .collect();
        while let Some((node, conditional)) = pending.pop() {
            let inner = |conditional| children(node).into_iter().map(move |n| (n, conditional));
            match node.kind() {
                "field_declaration_list" | "template_declaration" => {
                    pending.extend(inner(conditional))
                }
                // The grammar knows no `#include` here.
                "preproc_call" => out.includes |= self.cpp_text(node).contains("include"),
                kind if kind.starts_with("preproc_") => pending.extend(inner(true)),
                _ => {
                    if let Some((name, method)) = self.cpp_method(node, conditional) {
                        out.methods.entry(name).or_default().push(method);
                        continue;
                    }
                    // The members of a nested class are its own, those of a nameless one are not.
                    let skip = |inner: Node<'a>| {
                        inner.kind() == "compound_statement"
                            || (inner.kind() == "field_declaration_list"
                                && inner
                                    .parent()
                                    .is_some_and(|n| n.child_by_field_name("name").is_some()))
                    };
                    self.cpp_declared(node, &skip, &mut out.others);
                }
            }
        }
        out
    }

    /// `node` as one method with a type and a plain name, read without an error.
    fn cpp_method<'a>(
        &'a self,
        node: Node<'a>,
        conditional: bool,
    ) -> Option<(&'a str, CppMethod<'a>)> {
        if !matches!(node.kind(), "function_definition" | "field_declaration") {
            return None;
        }
        node.child_by_field_name("type")?;
        let mut cursor = node.walk();
        if node
            .children_by_field_name("declarator", &mut cursor)
            .count()
            != 1
        {
            return None;
        }
        let parts = children(node);
        if parts
            .iter()
            .any(|n| n.kind() != "compound_statement" && n.has_error())
        {
            return None;
        }
        let definition = self.cpp_definition(node)?;
        if !matches!(definition.name.kind(), "identifier" | "field_identifier") {
            return None;
        }
        let body = node
            .child_by_field_name("body")
            .is_some_and(|n| n.kind() == "compound_statement");
        let deleted = parts.iter().any(|n| n.kind() == "delete_method_clause");
        let method = CppMethod {
            node,
            parameters: definition.parameters,
            body,
            complete: body || deleted,
            conditional,
        };
        Some((self.cpp_text(definition.name), method))
    }
}
