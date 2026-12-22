//! A1 (#1089) overlap O2: a file-local proof that two selector paths under one root name different
//! storage. Two spellings can name one field through an embedded field (`s.F` and `s.I.F`); the pair
//! is proved disjoint only when, after their common prefix, both next components are named (not
//! embedded) fields declared directly in the struct type of the root followed by that prefix, every
//! type on the way being a plain struct type declared once in this file. Anything else is unproved.
//! The root's type is known only when its declaration spells a plain `T` or `*T` (formal, receiver,
//! `var`, `T{..}`, `&T{..}`, `new(T)`).
use super::targets::first_named;
use crate::access_path::ARRAY_FIELD;
use crate::ast::ParsedFile;
use crate::cpg::binding_facts::{BindingFacts, BindingId};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Debug)]
struct Field {
    name: String,
    embedded: bool,
    /// The field's type when it spells a plain `T` or `*T`.
    ty: Option<String>,
}

/// Struct types declared in one file, by name. `None`: declared more than once anywhere in the file,
/// in any scope (a local type of a function, literal or block, a type parameter), as an alias, with
/// type parameters or as something other than a struct type. A name declared exactly once, at the
/// top level of this file, is the package's type for every use in this file: Go forbids a second
/// package-block declaration of it in another file of the package, and another file's local types
/// are not visible here, so no other file needs to be read.
#[derive(Debug, Default)]
pub(super) struct StructTable {
    types: BTreeMap<String, Option<Vec<Field>>>,
}

impl StructTable {
    pub(super) fn of_file(parsed: &ParsedFile) -> Self {
        let mut table = Self::default();
        let mut stack = vec![parsed.tree.root_node()];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "type_spec" | "type_alias" => table.declare(parsed, node),
                "type_parameter_declaration" => {
                    let mut cursor = node.walk();
                    for name in node.children_by_field_name("name", &mut cursor) {
                        table.poison(parsed.node_text(&name));
                    }
                }
                _ => {}
            }
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor));
        }
        table
    }

    fn declare(&mut self, parsed: &ParsedFile, spec: Node<'_>) {
        let Some(name) = spec.child_by_field_name("name") else {
            return;
        };
        let name = parsed.node_text(&name).to_owned();
        let top_level = spec
            .parent()
            .filter(|d| d.kind() == "type_declaration")
            .and_then(|d| d.parent())
            .is_some_and(|f| f.kind() == "source_file");
        if !top_level {
            self.poison(&name);
            return;
        }
        let fields = (spec.kind() == "type_spec"
            && spec.child_by_field_name("type_parameters").is_none())
        .then(|| spec.child_by_field_name("type"))
        .flatten()
        .filter(|ty| ty.kind() == "struct_type")
        .map(|ty| struct_fields(parsed, ty));
        match self.types.get_mut(&name) {
            Some(slot) => *slot = None,
            None => {
                self.types.insert(name, fields);
            }
        }
    }

    /// `name` is declared somewhere the table does not read: it proves nothing.
    fn poison(&mut self, name: &str) {
        self.types.insert(name.to_owned(), None);
    }

    fn field(&self, ty: &str, name: &str) -> Option<&Field> {
        self.types
            .get(ty)?
            .as_ref()?
            .iter()
            .find(|f| f.name == name)
    }

    /// `root_type.prefix.x` and `root_type.prefix.y` are proved to be different storage.
    pub(super) fn disjoint(&self, root_type: &str, prefix: &[String], x: &str, y: &str) -> bool {
        if x == ARRAY_FIELD || y == ARRAY_FIELD || x == y {
            return false;
        }
        let mut ty = root_type.to_owned();
        for component in prefix {
            match self.field(&ty, component) {
                Some(Field {
                    embedded: false,
                    ty: Some(next),
                    ..
                }) => ty = next.clone(),
                _ => return false,
            }
        }
        // A direct field wins over a promoted one, so two direct fields are different storage.
        let direct = |name: &str| self.field(&ty, name).is_some_and(|f| !f.embedded);
        direct(x) && direct(y)
    }
}

fn struct_fields(parsed: &ParsedFile, struct_type: Node<'_>) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut cursor = struct_type.walk();
    for list in struct_type
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "field_declaration_list")
    {
        let mut cursor = list.walk();
        for decl in list
            .named_children(&mut cursor)
            .filter(|c| c.kind() == "field_declaration")
        {
            let ty_node = decl.child_by_field_name("type");
            let ty = ty_node.and_then(|t| plain_type(parsed, t));
            let mut cursor = decl.walk();
            let names: Vec<_> = decl.children_by_field_name("name", &mut cursor).collect();
            if names.is_empty() {
                // Embedded: the field is named by its type's identifier.
                if let Some(name) = ty_node.and_then(|t| embedded_name(parsed, t)) {
                    fields.push(Field {
                        name,
                        embedded: true,
                        ty: None,
                    });
                }
                continue;
            }
            for name in names {
                fields.push(Field {
                    name: parsed.node_text(&name).to_owned(),
                    embedded: false,
                    ty: ty.clone(),
                });
            }
        }
    }
    fields
}

/// `T` or `*T` with `T` a plain type identifier.
pub(super) fn plain_type(parsed: &ParsedFile, ty: Node<'_>) -> Option<String> {
    match ty.kind() {
        "type_identifier" => Some(parsed.node_text(&ty).to_owned()),
        "pointer_type" => {
            let inner = first_named(ty)?;
            (inner.kind() == "type_identifier").then(|| parsed.node_text(&inner).to_owned())
        }
        _ => None,
    }
}

fn embedded_name(parsed: &ParsedFile, ty: Node<'_>) -> Option<String> {
    match ty.kind() {
        "type_identifier" => Some(parsed.node_text(&ty).to_owned()),
        "pointer_type" | "generic_type" => embedded_name(parsed, first_named(ty)?),
        "qualified_type" => ty
            .child_by_field_name("name")
            .map(|n| parsed.node_text(&n).to_owned()),
        _ => None,
    }
}

/// The plain struct type `T` (from `T` or `*T`) the declaration `binding` of `name` spells: a
/// formal or receiver type, a `var` type, or a `T{..}`, `&T{..}` or `new(T)` initializer.
pub(super) fn root_type(
    parsed: &ParsedFile,
    owner: Node<'_>,
    facts: &BindingFacts,
    name: &str,
    binding: &BindingId,
) -> Option<String> {
    let BindingId::Declaration(_) = binding else {
        return None;
    };
    let mut found = None;
    let mut stack = vec![owner];
    while let Some(node) = stack.pop() {
        let declared = match node.kind() {
            "parameter_declaration" => named(parsed, node, name)
                .then(|| {
                    let callable = enclosing_callable(node)?;
                    let probe = callable.child_by_field_name("body")?.start_byte();
                    Some((probe, node.child_by_field_name("type")?))
                })
                .flatten()
                .and_then(|(probe, ty)| Some((probe, plain_type(parsed, ty)?))),
            "var_spec" => named(parsed, node, name)
                .then(|| {
                    let ty = match node.child_by_field_name("type") {
                        Some(ty) => plain_type(parsed, ty),
                        None => value_type(parsed, facts, node, name),
                    };
                    Some((node.end_byte(), ty?))
                })
                .flatten(),
            "short_var_declaration" if left_names(parsed, node, name) => {
                value_type(parsed, facts, node, name).map(|ty| (node.end_byte(), ty))
            }
            _ => None,
        };
        if let Some((probe, ty)) = declared {
            if facts.binding_at(name, probe) == *binding {
                if found.is_some() {
                    return None;
                }
                found = Some(ty);
            }
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    found
}

/// `node` (a parameter or `var` spec) declares `name`.
fn named(parsed: &ParsedFile, node: Node<'_>, name: &str) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children_by_field_name("name", &mut cursor)
        .any(|n| parsed.node_text(&n) == name);
    found
}

/// `name` is on the left of the `:=` statement `node`.
fn left_names(parsed: &ParsedFile, node: Node<'_>, name: &str) -> bool {
    node.child_by_field_name("left").is_some_and(|left| {
        let mut cursor = left.walk();
        let found = left
            .named_children(&mut cursor)
            .any(|n| n.kind() == "identifier" && parsed.node_text(&n) == name);
        found
    })
}

/// The type of the initializer of `name` in a `var` spec or `:=` statement, when it is
/// `T{..}`, `&T{..}` or `new(T)`. `new(T)` counts only when `new` is the builtin: the file declares
/// nothing named `new` and `T` is no local of the owner (a type then, so a package function `new` of
/// another file could not take it as an argument).
fn value_type(
    parsed: &ParsedFile,
    facts: &BindingFacts,
    node: Node<'_>,
    name: &str,
) -> Option<String> {
    let names: Vec<Node<'_>> = match node.kind() {
        "var_spec" => {
            let mut cursor = node.walk();
            let names = node.children_by_field_name("name", &mut cursor).collect();
            names
        }
        _ => {
            let left = node.child_by_field_name("left")?;
            let mut cursor = left.walk();
            let names = left
                .named_children(&mut cursor)
                .filter(|c| !c.is_extra())
                .collect();
            names
        }
    };
    let position = names.iter().position(|n| parsed.node_text(n) == name)?;
    let values = node.child_by_field_name(match node.kind() {
        "var_spec" => "value",
        _ => "right",
    })?;
    let mut cursor = values.walk();
    let values: Vec<Node<'_>> = values
        .named_children(&mut cursor)
        .filter(|c| !c.is_extra())
        .collect();
    if values.len() != names.len() {
        return None;
    }
    let mut value = values[position];
    if value.kind() == "unary_expression"
        && value
            .child_by_field_name("operator")
            .is_some_and(|op| op.kind() == "&")
    {
        value = value.child_by_field_name("operand")?;
    }
    match value.kind() {
        "composite_literal" => plain_type(parsed, value.child_by_field_name("type")?),
        "call_expression" => {
            let function = value.child_by_field_name("function")?;
            if function.kind() != "identifier" || parsed.node_text(&function) != "new" {
                return None;
            }
            let arguments = value.child_by_field_name("arguments")?;
            let ty = first_named(arguments)?;
            if !matches!(ty.kind(), "type_identifier" | "identifier")
                || file_declares_new(parsed)
                || matches!(
                    facts.binding_at(parsed.node_text(&ty), ty.start_byte()),
                    BindingId::Declaration(_)
                )
            {
                return None;
            }
            Some(parsed.node_text(&ty).to_owned())
        }
        _ => None,
    }
}

/// The file spells `new` other than as the callee of a call: a declaration of it (function,
/// variable, parameter, type), or a use as a value, which the builtin cannot have.
fn file_declares_new(parsed: &ParsedFile) -> bool {
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if matches!(node.kind(), "identifier" | "type_identifier")
            && parsed.node_text(&node) == "new"
        {
            let callee = node.parent().is_some_and(|p| {
                p.kind() == "call_expression"
                    && p.child_by_field_name("function")
                        .is_some_and(|f| f.id() == node.id())
            });
            if !callee {
                return true;
            }
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}

/// The function or literal whose parameter list holds `parameter`.
fn enclosing_callable(parameter: Node<'_>) -> Option<Node<'_>> {
    let mut node = parameter.parent()?;
    while !matches!(
        node.kind(),
        "function_declaration" | "method_declaration" | "func_literal"
    ) {
        node = node.parent()?;
    }
    Some(node)
}
