//! What a C++ class body and a function body declare (#529). A place of a name that is not known to
//! be a use counts as a declaration: whoever asks must decline then.

use super::cpp_parameters::last_name;
use super::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// A method that stands directly in a class.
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
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

fn declarator_name(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        if let Some((name, _)) = last_name(node) {
            return Some(name);
        }
        node = node.child_by_field_name("declarator").or_else(|| {
            (node.kind() == "parenthesized_declarator")
                .then(|| children(node).into_iter().find(|n| !n.is_extra()))?
        })?;
    }
}

impl ParsedFile {
    /// The names inside of `node` at places that are no known use: `m(..)`, `x.m` and `N::m` are.
    /// Returns false if an include can declare more names.
    fn cpp_declared<'a, 'n>(
        &'a self,
        node: Node<'n>,
        skip: &impl Fn(Node<'n>) -> bool,
        out: &mut BTreeSet<&'a str>,
    ) -> bool {
        let mut pending = vec![(node, false)];
        while let Some((node, using)) = pending.pop() {
            if self.cpp_include(node) {
                return false;
            }
            let using = using || node.kind() == "using_declaration";
            let mut cursor = node.walk();
            for (index, child) in node.children(&mut cursor).enumerate() {
                if skip(child) {
                    continue;
                }
                if child.child_count() > 0 {
                    pending.push((child, using));
                } else if child.kind().ends_with("identifier") {
                    let used = match node.kind() {
                        "call_expression" => {
                            node.field_name_for_child(index as u32) == Some("function")
                        }
                        "field_expression" => {
                            node.field_name_for_child(index as u32) == Some("field")
                        }
                        "qualified_identifier" => !using,
                        _ => false,
                    };
                    if !used {
                        out.insert(self.node_text(&child));
                    }
                }
            }
        }
        true
    }

    /// The names that `function` can declare for the calls in its body. Of a macro call that opens
    /// a body, `TEST_F(F, N) {`, only the body counts.
    pub(crate) fn cpp_locals<'a>(
        &'a self,
        function: Node<'_>,
        body_only: bool,
    ) -> Option<BTreeSet<&'a str>> {
        let from = if body_only {
            function.child_by_field_name("body")?
        } else {
            self.function_extent(function)
        };
        let own = self.cpp_definition(function).map(|d| d.name);
        let mut out = BTreeSet::new();
        self.cpp_declared(from, &|node| Some(node) == own, &mut out)
            .then_some(out)
    }

    fn cpp_include(&self, node: Node<'_>) -> bool {
        let directive = node
            .child_by_field_name("directive")
            .map_or("", |d| self.node_text(&d));
        let name = directive.trim_start_matches('#').trim();
        node.kind() == "preproc_include" || matches!(name, "include" | "include_next")
    }

    /// The class must be unconditional and outside any template.
    pub(crate) fn cpp_class_can_bind(&self, node: Node<'_>) -> bool {
        std::iter::successors(node.parent(), Node::parent).all(|around| {
            !around.is_error()
                && around.kind() != "template_declaration"
                && (!around.kind().starts_with("preproc_") || self.is_header_guard(around))
        })
    }

    fn is_header_guard(&self, node: Node<'_>) -> bool {
        let extension = self.path.rsplit_once('.').map(|(_, ext)| ext);
        let name = |n: Node<'_>| n.child_by_field_name("name").map(|n| self.node_text(&n));
        node.kind() == "preproc_ifdef"
            && matches!(extension, Some("h" | "hh" | "hpp" | "hxx"))
            && node.child(0).is_some_and(|n| n.kind() == "#ifndef")
            && node.child_by_field_name("alternative").is_none()
            && node.parent().is_some_and(|n| n.parent().is_none())
            && children(node)
                .into_iter()
                .filter(|n| !n.is_extra())
                .nth(1)
                .is_some_and(|n| n.kind() == "preproc_def" && name(n) == name(node))
    }

    /// The namespaces around `node`, with an empty component for each unnamed namespace.
    pub(crate) fn cpp_namespaces<'a>(&'a self, node: Node<'_>) -> Option<Vec<&'a str>> {
        let mut out = Vec::new();
        for around in std::iter::successors(node.parent(), Node::parent) {
            match around.kind() {
                "namespace_definition" => {
                    let Some(name) = around.child_by_field_name("name") else {
                        out.push("");
                        continue;
                    };
                    let mut names = vec![name];
                    while let Some(name) = names.pop() {
                        match name.kind() {
                            "namespace_identifier" => out.push(self.node_text(&name)),
                            "nested_namespace_specifier" => names.extend(children(name)),
                            _ => {}
                        }
                    }
                }
                "translation_unit" | "declaration_list" | "linkage_specification" => {}
                kind if kind.starts_with("preproc_") => {}
                _ => return None,
            }
        }
        Some(out)
    }

    /// Class names and other declarations that can defeat the fixture lookup.
    pub(crate) fn cpp_class_names(&self) -> BTreeMap<&str, Vec<Option<Node<'_>>>> {
        let mut out = BTreeMap::<_, Vec<_>>::new();
        let mut pending = vec![self.tree.root_node()];
        while let Some(node) = pending.pop() {
            pending.extend(node.named_children(&mut node.walk()));
            let body = node.child_by_field_name("body");
            let name = match node.kind() {
                "class_specifier" | "struct_specifier" | "union_specifier"
                    if body.is_some() || node.next_sibling().is_some_and(|n| n.kind() == ";") =>
                {
                    node.child_by_field_name("name").and_then(|name| {
                        let written = name.child_by_field_name("name");
                        last_name(written.unwrap_or(name)).map(|(name, _)| name)
                    })
                }
                "alias_declaration" | "enumerator" | "namespace_alias_definition" => {
                    node.child_by_field_name("name")
                }
                "using_declaration" => {
                    // The grammar recovers earlier comma-separated names inside qualified names.
                    let mut declarators = children(node);
                    while let Some(part) = declarators.pop() {
                        if matches!(part.kind(), "qualified_identifier" | "ERROR") {
                            declarators.extend(children(part));
                        } else if let Some((name, _)) = last_name(part) {
                            out.entry(self.node_text(&name)).or_default().push(None);
                        }
                    }
                    None
                }
                "type_definition" => {
                    let mut inner = node.walk();
                    for name in node
                        .children_by_field_name("declarator", &mut inner)
                        .filter_map(declarator_name)
                    {
                        out.entry(self.node_text(&name)).or_default().push(None);
                    }
                    None
                }
                _ => None,
            };
            if let Some(name) = name {
                out.entry(self.node_text(&name))
                    .or_default()
                    .push(body.map(|_| node));
            }
        }
        out
    }

    /// The class that has `function` directly in its body. A friend is no method.
    pub(crate) fn cpp_class_around<'a>(&self, function: Node<'a>) -> Option<Node<'a>> {
        let around = std::iter::successors(function.parent(), Node::parent)
            .find(|n| n.kind() != "template_declaration" && !n.kind().starts_with("preproc_"))?;
        (around.kind() == "field_declaration_list").then(|| around.parent())?
    }

    pub(crate) fn cpp_members<'a>(&'a self, class: Node<'a>) -> Option<CppMembers<'a>> {
        let mut out = CppMembers::default();
        let mut pending = vec![(class.child_by_field_name("body")?, false)];
        // The members of a named nested class belong to that class.
        let skip = |node: Node<'a>| match node.kind() {
            "compound_statement" => true,
            "field_declaration_list" => node
                .parent()
                .and_then(|n| n.child_by_field_name("name"))
                .is_some(),
            _ => false,
        };
        while let Some((node, conditional)) = pending.pop() {
            let directive = node.kind().starts_with("preproc_");
            if self.cpp_include(node) {
                return None;
            }
            if directive || node.kind() == "field_declaration_list" {
                pending.extend(
                    children(node)
                        .into_iter()
                        .map(|n| (n, conditional || directive)),
                );
            } else if let Some((name, method)) = self.cpp_method(node, conditional) {
                out.methods.entry(name).or_default().push(method);
            } else if !self.cpp_declared(node, &skip, &mut out.others) {
                return None;
            }
        }
        Some(out)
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
        let mut declarators = node.children_by_field_name("declarator", &mut cursor);
        declarators.next()?;
        if declarators.next().is_some() {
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
        if children(definition.parameters).into_iter().any(|p| {
            p.child_by_field_name("type")
                .is_some_and(|ty| ty.kind() == "placeholder_type_specifier")
        }) {
            return None;
        }
        if !matches!(definition.name.kind(), "identifier" | "field_identifier") {
            return None;
        }
        let body = parts.iter().any(|n| n.kind() == "compound_statement");
        let deleted = parts.iter().any(|n| n.kind() == "delete_method_clause");
        let method = CppMethod {
            node,
            parameters: definition.parameters,
            body,
            complete: body || deleted,
            conditional,
        };
        Some((self.node_text(&definition.name), method))
    }
}
