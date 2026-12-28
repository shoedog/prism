//! Java parts of `ParsedFile`: the syntax of `super.m()` (#1331), type declarations and names.
//! `resolution::super_calls` puts these together.

use super::ParsedFile;
use tree_sitter::Node;

/// `super.m(..)` or `X.super.m(..)`.
pub(crate) struct JavaSuperCall<'a> {
    pub name: &'a str,
    pub arguments: Vec<Node<'a>>,
    /// The `X` of `X.super.m(..)`.
    pub qualifier: Option<Node<'a>>,
    /// The declaration around the call: a type, `new T() { .. }` or an enum constant.
    pub class: Node<'a>,
    /// The method around the call, if the class declares it.
    pub method: Option<Node<'a>>,
}

/// A method that a type declares.
pub(crate) struct JavaMethod<'a> {
    pub node: Node<'a>,
    /// The parameter names and types as written.
    pub names: Vec<&'a str>,
    pub types: Vec<JavaParameterType<'a>>,
    pub variadic: bool,
    pub access: JavaAccess,
    pub is_static: bool,
    pub callable: bool,
}

pub(crate) struct JavaParameterType<'a> {
    pub written: String,
    pub references: Vec<Node<'a>>,
}

#[derive(PartialEq, Eq)]
pub(crate) enum JavaAccess {
    Private,
    Package,
    Inherited,
}

impl JavaMethod<'_> {
    pub(crate) fn admits(&self, arguments: usize) -> bool {
        arguments == self.types.len() || self.variadic && arguments + 1 >= self.types.len()
    }
}

pub(crate) struct JavaImport<'a> {
    pub names: Vec<&'a str>,
    /// `import a.b.*`
    pub all: bool,
    pub is_static: bool,
}

const TYPES: [&str; 5] = [
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
];

pub(crate) fn is_type(node: Node<'_>) -> bool {
    TYPES.contains(&node.kind())
}

fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.named_child_count()).filter_map(move |i| node.named_child(i))
}

/// The header and the members of a type are read.
pub(crate) fn is_read(class: Node<'_>) -> bool {
    let mut left = vec![class];
    while let Some(node) = left.pop() {
        if node.is_error() || node.is_missing() {
            return false;
        }
        let inside = (0..node.child_count()).filter_map(|i| node.child(i));
        for child in inside.filter(|n| n.has_error()) {
            if matches!(child.kind(), "block" | "constructor_body") {
                if body_can_hide_member(child) {
                    return false;
                }
            } else {
                left.push(child);
            }
        }
    }
    true
}

fn body_can_hide_member(body: Node<'_>) -> bool {
    let mut left = vec![(body, false)];
    while let Some((node, broken)) = left.pop() {
        let broken = broken || node.is_error();
        if (node.is_missing() && matches!(node.kind(), "{" | "}"))
            || (broken && matches!(node.kind(), "formal_parameters" | "method_declaration"))
        {
            return true;
        }
        let children = (0..node.child_count()).filter_map(|i| node.child(i));
        left.extend(
            children
                .filter(|n| broken || n.has_error())
                .map(|n| (n, broken)),
        );
    }
    false
}

pub(crate) fn java_member_access(owner: Node<'_>, member: Node<'_>) -> JavaAccess {
    if has_modifier(member, "private") {
        JavaAccess::Private
    } else if has_modifier(member, "public")
        || has_modifier(member, "protected")
        || matches!(
            owner.kind(),
            "interface_declaration" | "annotation_type_declaration"
        )
    {
        JavaAccess::Inherited
    } else {
        JavaAccess::Package
    }
}

pub(crate) fn has_modifier(node: Node<'_>, word: &str) -> bool {
    children(node)
        .find(|n| n.kind() == "modifiers")
        .is_some_and(|modifiers| {
            let mut cursor = modifiers.walk();
            let found = modifiers.children(&mut cursor).any(|n| n.kind() == word);
            found
        })
}

/// The members of a type, `new T() { .. }` or enum constant.
fn members(class: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let body = class
        .child_by_field_name("body")
        .or_else(|| children(class).find(|n| n.kind() == "class_body"));
    body.into_iter()
        .flat_map(children)
        .flat_map(|n| match n.kind() {
            "enum_body_declarations" => children(n).collect(),
            _ => vec![n],
        })
}

impl ParsedFile {
    /// `call` as `super.m(..)` or `X.super.m(..)`.
    pub(crate) fn java_super_call<'a>(&'a self, call: Node<'a>) -> Option<JavaSuperCall<'a>> {
        let object = call.child_by_field_name("object")?;
        let qualifier = match object.kind() {
            "super" => None,
            _ => Some(object).filter(|_| children(call).any(|n| n.kind() == "super")),
        };
        if object.kind() != "super" && qualifier.is_none() {
            return None;
        }
        let arguments = call.child_by_field_name("arguments")?;
        let mut node = call;
        let class = loop {
            let parent = node.parent()?;
            if matches!(
                parent.kind(),
                "class_body" | "interface_body" | "enum_body_declarations"
            ) {
                let body = parent.parent()?;
                break match body.kind() {
                    "enum_body" => body.parent()?,
                    _ => body,
                };
            }
            node = parent;
        };
        Some(JavaSuperCall {
            name: self.node_text(&call.child_by_field_name("name")?),
            arguments: children(arguments)
                .filter(|n| !n.kind().ends_with("comment"))
                .collect(),
            qualifier,
            class,
            method: Some(node).filter(|n| n.kind() == "method_declaration"),
        })
    }

    /// The type a class extends: `extends T`, the `T` of `new T() { .. }`, or nothing.
    pub(crate) fn java_base<'a>(&self, class: Node<'a>) -> Option<Node<'a>> {
        match class.kind() {
            "object_creation_expression" => class.child_by_field_name("type"),
            _ => children(class.child_by_field_name("superclass")?).next(),
        }
    }

    /// The interfaces after `implements`, or after `extends` in an interface.
    pub(crate) fn java_interfaces<'a>(&self, class: Node<'a>) -> Vec<Node<'a>> {
        children(class)
            .filter(|n| matches!(n.kind(), "super_interfaces" | "extends_interfaces"))
            .flat_map(children)
            .flat_map(children)
            .collect()
    }

    /// The types that the file declares at its top.
    pub(crate) fn java_top_types(&self) -> impl Iterator<Item = Node<'_>> {
        children(self.tree.root_node()).filter(|n| is_type(*n))
    }

    /// The names of a type without its arguments: `a.B<C>.D` gives `a`, `B`, `D`.
    pub(crate) fn java_type_names<'a>(&'a self, node: Node<'a>) -> Vec<&'a str> {
        match node.kind() {
            "type_identifier" | "identifier" => vec![self.node_text(&node)],
            _ => children(node)
                .filter(|n| {
                    matches!(
                        n.kind(),
                        "type_identifier"
                            | "identifier"
                            | "generic_type"
                            | "scoped_type_identifier"
                            | "scoped_identifier"
                            | "field_access"
                    )
                })
                .flat_map(|n| self.java_type_names(n))
                .collect(),
        }
    }

    pub(crate) fn java_name(&self, declaration: Node<'_>) -> Option<&str> {
        Some(self.node_text(&declaration.child_by_field_name("name")?))
    }

    /// The type `name` that `node` (a type or block) declares directly.
    pub(crate) fn java_declared_type<'a>(&self, node: Node<'a>, name: &str) -> Option<Node<'a>> {
        let named = |n: &Node<'a>| is_type(*n) && self.java_name(*n) == Some(name);
        match node.kind() {
            "block" | "switch_block_statement_group" => children(node).find(named),
            _ => members(node).find(named),
        }
    }

    /// The methods `class` declares as `name`, including abstract redeclarations.
    pub(crate) fn java_methods<'a>(&'a self, class: Node<'a>, name: &str) -> Vec<JavaMethod<'a>> {
        members(class)
            .filter(|n| n.kind() == "method_declaration" && self.java_name(*n) == Some(name))
            .filter_map(|node| {
                let parameters: Vec<_> = children(node.child_by_field_name("parameters")?)
                    .filter(|n| matches!(n.kind(), "formal_parameter" | "spread_parameter"))
                    .collect();
                Some(JavaMethod {
                    node,
                    names: parameters
                        .iter()
                        .map(|p| {
                            let inner = children(*p).find(|n| n.kind() == "variable_declarator");
                            self.java_name(inner.unwrap_or(*p)).unwrap_or("")
                        })
                        .collect(),
                    types: parameters
                        .iter()
                        .map(|p| {
                            let of_type = p.child_by_field_name("type").or_else(|| {
                                children(*p).find(|n| {
                                    n.kind() != "modifiers" && n.kind() != "variable_declarator"
                                })
                            });
                            let mut written =
                                of_type.map_or(String::new(), |n| self.node_text(&n).to_owned());
                            if let Some(dimensions) = p.child_by_field_name("dimensions") {
                                written.push_str(self.node_text(&dimensions));
                            }
                            if p.kind() == "spread_parameter" {
                                written.push_str("[]");
                            }
                            let mut references = Vec::new();
                            if let Some(node) = of_type {
                                java_type_references(node, &mut references);
                            }
                            JavaParameterType {
                                written,
                                references,
                            }
                        })
                        .collect(),
                    variadic: parameters
                        .last()
                        .is_some_and(|p| p.kind() == "spread_parameter"),
                    access: java_member_access(class, node),
                    is_static: has_modifier(node, "static"),
                    callable: node.child_by_field_name("body").is_some()
                        || has_modifier(node, "native"),
                })
            })
            .collect()
    }

    pub(crate) fn java_package(&self) -> String {
        children(self.tree.root_node())
            .find(|n| n.kind() == "package_declaration")
            .map_or(String::new(), |n| {
                let name = children(n).find(|n| n.kind() != "modifiers" && !n.is_extra());
                name.map_or(String::new(), |n| self.java_type_names(n).join("."))
            })
    }

    /// The `import` statements.
    pub(crate) fn java_imports(&self) -> Vec<JavaImport<'_>> {
        children(self.tree.root_node())
            .filter(|n| n.kind() == "import_declaration")
            .filter_map(|n| {
                let name =
                    children(n).find(|n| matches!(n.kind(), "identifier" | "scoped_identifier"))?;
                Some(JavaImport {
                    names: self.java_type_names(name),
                    all: children(n).any(|n| n.kind() == "asterisk"),
                    is_static: (0..n.child_count())
                        .filter_map(|i| n.child(i))
                        .any(|child| child.kind() == "static"),
                })
            })
            .collect()
    }
}

/// Each referenced type, including those in generic arguments.
fn java_type_references<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    match node.kind() {
        "type_identifier" | "scoped_type_identifier" => out.push(node),
        "annotation" | "marker_annotation" => {}
        _ => children(node).for_each(|child| java_type_references(child, out)),
    }
}

pub(crate) fn java_type_parameters(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    children(node)
        .find(|n| n.kind() == "type_parameters")
        .into_iter()
        .flat_map(children)
        .filter(|n| n.kind() == "type_parameter")
        .filter_map(|n| children(n).find(|child| child.kind() == "type_identifier"))
}

pub(crate) fn java_type_arguments(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    children(node)
        .find(|n| n.kind() == "type_arguments")
        .into_iter()
        .flat_map(children)
}
