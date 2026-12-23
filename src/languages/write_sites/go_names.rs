//! The declarations of one Go file and the identity of a spelling at a byte (FEEDS certificate,
//! track stmt-span S0a, #1093). tree-sitter-go cannot tell a type, a package and a value apart in
//! some positions (`T(x)`, `p.F`, `xs[i](y)` parsed as a conversion of `xs[i]`); the certificate
//! answers there only from a declaration this file holds, else Unknown.
//!
//! Scope follows the Go specification: a parameter, result or type parameter is in scope in its
//! function; a local constant or variable from the end of its spec (or short declaration) to the
//! end of the innermost block, an `if`/`for`/`switch` header's to the end of that statement, a
//! case clause's to the end of the clause; a local type from its name. Imports are file-scoped and
//! exclude any package-level declaration of the same name (a compile error otherwise).
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

/// What a composite literal of a type builds, for its keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Struct,
    Map,
    Indexed,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Identity {
    Value,
    Type(Shape),
    /// A package name proved by an import (an alias, or the path's last element).
    Package,
    PredeclaredType,
    PredeclaredFunc,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Value,
    Type(Shape),
}

#[derive(Debug, Clone)]
struct Local {
    scope: Range<usize>,
    visible_from: usize,
    kind: Kind,
}

const PREDECLARED_TYPES: &[&str] = &[
    "any",
    "bool",
    "byte",
    "comparable",
    "complex64",
    "complex128",
    "error",
    "float32",
    "float64",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "rune",
    "string",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
];

const PREDECLARED_FUNCS: &[&str] = &[
    "append", "cap", "clear", "close", "complex", "copy", "delete", "imag", "len", "make", "max",
    "min", "new", "panic", "print", "println", "real", "recover",
];

#[derive(Debug, Default)]
pub(crate) struct GoNames {
    locals: BTreeMap<String, Vec<Local>>,
    top: BTreeMap<String, Vec<Kind>>,
    /// File-block package names; `false` when the import is known but its name is not proved.
    imports: BTreeMap<String, bool>,
    declared: BTreeSet<String>,
    dot_import: bool,
    /// A parse error may hide a declaration: no identity is proved.
    broken: bool,
}

fn text<'s>(node: Node<'_>, source: &'s [u8]) -> &'s str {
    node.utf8_text(source).unwrap_or("")
}

fn span(node: Node<'_>) -> Range<usize> {
    node.start_byte()..node.end_byte()
}

fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|c| !c.is_extra())
        .collect()
}

fn fields<'t>(node: Node<'t>, field: &str) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor).collect()
}

/// A name a declaration's left side may hold: an identifier, or a predeclared constant spelling
/// the parser gives its own kind (`nil := 1` declares `nil`).
fn is_declared_name(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "identifier" | "true" | "false" | "nil" | "iota"
    )
}

/// The names of an `expression_list` (or one name).
fn list_names(node: Option<Node<'_>>) -> Vec<Node<'_>> {
    match node {
        Some(n) if n.kind() == "expression_list" => named(n)
            .into_iter()
            .filter(|c| is_declared_name(*c))
            .collect(),
        Some(n) if is_declared_name(n) => vec![n],
        _ => Vec::new(),
    }
}

fn is_blank(name: &str) -> bool {
    name == "_"
}

/// The package name an unaliased import path declares by convention: its last element, without a
/// `/vN` major-version element or a `.vN` suffix; `None` when that is not an identifier.
fn import_name(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let is_version = |p: &str| {
        p.strip_prefix('v')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    if parts.len() > 1 && parts.last().is_some_and(|p| is_version(p)) {
        parts.pop();
    }
    let mut last = (*parts.last()?).to_string();
    if let Some((stem, version)) = last.rsplit_once('.') {
        if is_version(version) {
            last = stem.to_string();
        }
    }
    let ident = last
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && last.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ident.then_some(last)
}

/// The shape a type node builds (through parentheses and a pointer, as literal elision allows).
fn type_shape(node: Node<'_>, source: &[u8], names: &GoNames) -> Shape {
    match node.kind() {
        "struct_type" => Shape::Struct,
        "map_type" => Shape::Map,
        "array_type" | "slice_type" | "implicit_length_array_type" => Shape::Indexed,
        "parenthesized_type" | "pointer_type" => named(node)
            .first()
            .map_or(Shape::Other, |inner| type_shape(*inner, source, names)),
        "generic_type" => node
            .child_by_field_name("type")
            .map_or(Shape::Other, |t| type_shape(t, source, names)),
        "type_identifier" => match names.identity(text(node, source), node.start_byte()) {
            Identity::Type(shape) => shape,
            _ => Shape::Other,
        },
        _ => Shape::Other,
    }
}

/// A declared type's own shape, from its syntax alone (named types are not followed).
fn declared_shape(node: Option<Node<'_>>) -> Shape {
    match node.map(|n| n.kind()) {
        Some("struct_type") => Shape::Struct,
        Some("map_type") => Shape::Map,
        Some("array_type" | "slice_type" | "implicit_length_array_type") => Shape::Indexed,
        _ => Shape::Other,
    }
}

/// The innermost block-like node holding `node`: its declarations' scope.
fn innermost_block(node: Node<'_>) -> Option<Node<'_>> {
    let mut cur = node.parent();
    while let Some(n) = cur {
        match n.kind() {
            "block" | "expression_case" | "type_case" | "default_case" | "communication_case"
            | "source_file" => return Some(n),
            _ => cur = n.parent(),
        }
    }
    None
}

impl GoNames {
    pub(crate) fn of(root: Node<'_>, source: &[u8]) -> Self {
        let mut names = GoNames {
            broken: root.has_error(),
            ..GoNames::default()
        };
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            names.visit(node, source);
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor));
        }
        names
    }

    fn local(
        &mut self,
        name: Node<'_>,
        source: &[u8],
        scope: Range<usize>,
        from: usize,
        kind: Kind,
    ) {
        let spelling = text(name, source);
        if is_blank(spelling) {
            return;
        }
        self.declared.insert(spelling.to_string());
        self.locals
            .entry(spelling.to_string())
            .or_default()
            .push(Local {
                scope,
                visible_from: from,
                kind,
            });
    }

    fn top_level(&mut self, name: Node<'_>, source: &[u8], kind: Kind) {
        let spelling = text(name, source);
        if is_blank(spelling) {
            return;
        }
        self.declared.insert(spelling.to_string());
        self.top.entry(spelling.to_string()).or_default().push(kind);
    }

    fn visit(&mut self, node: Node<'_>, source: &[u8]) {
        match node.kind() {
            "function_declaration" | "method_declaration" | "func_literal" => {
                let scope = span(node);
                if node.kind() == "function_declaration" {
                    if let Some(name) = node.child_by_field_name("name") {
                        self.top_level(name, source, Kind::Value);
                    }
                }
                for field in ["parameters", "result", "receiver"] {
                    for list in fields(node, field) {
                        if list.kind() != "parameter_list" {
                            continue;
                        }
                        for decl in named(list) {
                            for name in fields(decl, "name") {
                                self.local(name, source, scope.clone(), scope.start, Kind::Value);
                            }
                        }
                    }
                }
                for list in fields(node, "type_parameters") {
                    for decl in named(list) {
                        for name in fields(decl, "name") {
                            let kind = Kind::Type(Shape::Other);
                            self.local(name, source, scope.clone(), scope.start, kind);
                        }
                    }
                }
            }
            "type_spec" | "type_alias" => {
                let shape = declared_shape(node.child_by_field_name("type"));
                let is_top = node
                    .parent()
                    .and_then(|d| d.parent())
                    .is_some_and(|p| p.kind() == "source_file");
                if let Some(name) = node.child_by_field_name("name") {
                    if is_top {
                        self.top_level(name, source, Kind::Type(shape));
                    } else if let Some(block) = innermost_block(node) {
                        let scope = node.start_byte()..block.end_byte();
                        self.local(name, source, scope, name.start_byte(), Kind::Type(shape));
                    }
                }
                for list in fields(node, "type_parameters") {
                    for decl in named(list) {
                        for name in fields(decl, "name") {
                            let kind = Kind::Type(Shape::Other);
                            self.local(name, source, span(node), node.start_byte(), kind);
                        }
                    }
                }
            }
            "var_spec" | "const_spec" => {
                let is_top = std::iter::successors(node.parent(), |n| n.parent())
                    .find(|n| matches!(n.kind(), "var_declaration" | "const_declaration"))
                    .and_then(|d| d.parent())
                    .is_some_and(|p| p.kind() == "source_file");
                for name in fields(node, "name") {
                    if is_top {
                        self.top_level(name, source, Kind::Value);
                    } else if let Some(block) = innermost_block(node) {
                        let scope = node.end_byte()..block.end_byte();
                        self.local(name, source, scope, node.end_byte(), Kind::Value);
                    }
                }
            }
            "short_var_declaration" => {
                let header = node.parent().filter(|p| {
                    matches!(
                        p.kind(),
                        "if_statement"
                            | "for_clause"
                            | "expression_switch_statement"
                            | "type_switch_statement"
                    )
                });
                let scope_node = match header {
                    Some(h) if h.kind() == "for_clause" => h.parent(),
                    Some(h) => Some(h),
                    None => innermost_block(node),
                };
                if let Some(scope_node) = scope_node {
                    let scope = node.end_byte()..scope_node.end_byte();
                    for name in list_names(node.child_by_field_name("left")) {
                        self.local(name, source, scope.clone(), node.end_byte(), Kind::Value);
                    }
                }
            }
            "range_clause" | "receive_statement" => {
                let defines = {
                    let mut cursor = node.walk();
                    let found = node
                        .children(&mut cursor)
                        .any(|c| !c.is_named() && c.kind() == ":=");
                    found
                };
                let scope_node = if node.kind() == "range_clause" {
                    node.parent()
                } else {
                    node.parent().filter(|p| p.kind() == "communication_case")
                };
                if let (true, Some(scope_node)) = (defines, scope_node) {
                    let scope = node.end_byte()..scope_node.end_byte();
                    for name in list_names(node.child_by_field_name("left")) {
                        self.local(name, source, scope.clone(), node.end_byte(), Kind::Value);
                    }
                }
            }
            "type_switch_statement" => {
                let from = node
                    .child_by_field_name("value")
                    .map_or(node.start_byte(), |v| v.end_byte());
                for name in list_names(node.child_by_field_name("alias")) {
                    self.local(name, source, span(node), from, Kind::Value);
                }
            }
            "import_spec" => match node.child_by_field_name("name") {
                Some(n) if n.kind() == "dot" => self.dot_import = true,
                Some(n) if n.kind() == "package_identifier" => {
                    let spelling = text(n, source).to_string();
                    self.declared.insert(spelling.clone());
                    self.imports.insert(spelling, true);
                }
                Some(_) => {}
                None => {
                    let path = node
                        .child_by_field_name("path")
                        .map(|p| text(p, source).trim_matches(['"', '`']).to_string())
                        .unwrap_or_default();
                    if let Some(name) = import_name(&path) {
                        self.declared.insert(name.clone());
                        self.imports.insert(name, true);
                    }
                }
            },
            _ => {}
        }
    }

    /// Whether the file declares `name` anywhere (a predeclared constant spelled so may be read).
    pub(crate) fn declares(&self, name: &str) -> bool {
        self.declared.contains(name)
    }

    pub(crate) fn identity(&self, name: &str, at: usize) -> Identity {
        if self.broken {
            return Identity::Unknown;
        }
        let local = self
            .locals
            .get(name)
            .into_iter()
            .flatten()
            .filter(|l| l.scope.start <= at && at < l.scope.end && l.visible_from <= at)
            .min_by_key(|l| (l.scope.end - l.scope.start, usize::MAX - l.visible_from));
        if let Some(l) = local {
            return match l.kind {
                Kind::Value => Identity::Value,
                Kind::Type(shape) => Identity::Type(shape),
            };
        }
        let top = self.top.get(name);
        match (self.imports.get(name), top) {
            (Some(_), Some(_)) => return Identity::Unknown,
            (Some(true), None) => return Identity::Package,
            (Some(false), None) => return Identity::Unknown,
            (None, Some(kinds)) => {
                return if kinds.iter().all(|k| *k == Kind::Value) {
                    Identity::Value
                } else if let [Kind::Type(shape)] = kinds.as_slice() {
                    Identity::Type(*shape)
                } else {
                    Identity::Unknown
                };
            }
            (None, None) => {}
        }
        if self.dot_import && name.chars().next().is_some_and(char::is_uppercase) {
            return Identity::Unknown;
        }
        if PREDECLARED_TYPES.contains(&name) {
            Identity::PredeclaredType
        } else if PREDECLARED_FUNCS.contains(&name) {
            Identity::PredeclaredFunc
        } else {
            Identity::Unknown
        }
    }

    /// What the composite literal around `literal_value` builds: its type, or the element type of
    /// the enclosing literal for an elided one.
    pub(crate) fn literal_shape(&self, literal_value: Node<'_>, source: &[u8]) -> Shape {
        match literal_type(literal_value) {
            Some(ty) => type_shape(ty, source, self),
            None => Shape::Other,
        }
    }
}

/// The type syntax a `literal_value` is built for: the composite literal's type, or, for an
/// elided inner literal, the element (or map key or value) type of the enclosing literal's type.
fn literal_type(literal_value: Node<'_>) -> Option<Node<'_>> {
    let parent = literal_value.parent()?;
    match parent.kind() {
        "composite_literal" => parent.child_by_field_name("type"),
        "literal_element" => {
            let holder = parent.parent()?;
            let (outer, is_key) = match holder.kind() {
                "keyed_element" => (
                    holder.parent()?,
                    holder.child_by_field_name("key").map(|k| k.id()) == Some(parent.id()),
                ),
                "literal_value" => (holder, false),
                _ => return None,
            };
            let mut ty = literal_type(outer)?;
            while matches!(ty.kind(), "parenthesized_type" | "pointer_type") {
                ty = *named(ty).first()?;
            }
            let element = match ty.kind() {
                "array_type" | "slice_type" | "implicit_length_array_type" => {
                    ty.child_by_field_name("element")
                }
                "map_type" => ty.child_by_field_name(if is_key { "key" } else { "value" }),
                _ => None,
            }?;
            Some(element)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::import_name;

    #[test]
    fn import_names_by_convention() {
        assert_eq!(import_name("fmt").as_deref(), Some("fmt"));
        assert_eq!(import_name("math/rand/v2").as_deref(), Some("rand"));
        assert_eq!(import_name("gopkg.in/yaml.v2").as_deref(), Some("yaml"));
        assert_eq!(
            import_name("github.com/go-redis/redis/v8").as_deref(),
            Some("redis")
        );
        assert_eq!(import_name("github.com/x/go-thing"), None);
        assert_eq!(
            import_name("example.com/v2"),
            None,
            "no element names the package"
        );
    }
}
