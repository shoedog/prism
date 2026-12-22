//! The binding census of one Python file (#1087): every spelling any binding form in any scope
//! names.
//!
//! Binding forms: assignment, annotated and augmented targets (with unpacking), `for` and
//! comprehension targets, `with`/`except`/`case` `as` aliases, walrus, `import` and `from`
//! imports and their aliases (`from __future__` too), `def` and `class` names, function and
//! lambda parameters, `global` and `nonlocal` names, `del` targets, type aliases and type
//! parameters, and every identifier of a `case` pattern (a superset of its captures). The
//! census over-approximates where a form is unclear, which only keeps more sites. A private
//! name (`__x`) bound inside a class is also recorded under its mangled spelling for every
//! enclosing class (`_Class__x`), a superset of the one the compiler uses.

use super::{private, FileBindings};
use crate::ast::ParsedFile;
use tree_sitter::Node;

pub(super) fn file(parsed: &ParsedFile) -> FileBindings {
    let root = parsed.tree.root_node();
    let mut out = FileBindings {
        read: true,
        ..FileBindings::default()
    };
    if root.has_error() {
        out.opaque = true;
        return out;
    }
    let mut census = Census {
        src: parsed.source.as_bytes(),
        out: &mut out,
        classes: Vec::new(),
    };
    census.visit(root);
    out
}

/// Builtins that read or write a namespace by name: a call of one hides bindings (`vars` only
/// without arguments; a Python 2 `exec` statement too).
const NAMESPACE_CALLS: &[&str] = &["exec", "execfile", "globals", "locals", "vars"];

struct Census<'a> {
    src: &'a [u8],
    out: &'a mut FileBindings,
    /// The names of the class definitions around the node being visited.
    classes: Vec<String>,
}

impl Census<'_> {
    fn visit(&mut self, node: Node<'_>) {
        if self.out.opaque {
            return;
        }
        match node.kind() {
            "identifier" => {
                // Python NFKC-normalizes identifiers; the census compares raw spelling.
                if !self.src[node.byte_range()].is_ascii() {
                    self.out.opaque = true;
                }
                return;
            }
            // A Python 2 `exec` statement binds what its code binds.
            "exec_statement" => {
                self.out.opaque = true;
                return;
            }
            "import_from_statement" => self.import_from(node),
            "import_statement" | "future_import_statement" => self.import(node),
            "function_definition" => self.field(node, "name"),
            "class_definition" => return self.class(node),
            "parameters" | "lambda_parameters" => self.parameters(node),
            "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => {
                self.field(node, "left")
            }
            "named_expression" => self.field(node, "name"),
            "as_pattern" | "except_clause" | "except_group_clause" => self.alias(node),
            "global_statement" | "nonlocal_statement" | "delete_statement" => self.children(node),
            "type_alias_statement" => self.field_identifiers(node, "left"),
            "type_parameter" | "case_pattern" => self.identifiers(node),
            "call" => self.namespace_call(node),
            "subscript" => self.module_self_access(node),
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
    }

    fn text(&self, node: Node<'_>) -> String {
        node.utf8_text(self.src).unwrap_or_default().to_string()
    }

    fn bind(&mut self, name: String) {
        if private(&name) {
            for class in &self.classes {
                let class = class.trim_start_matches('_');
                if !class.is_empty() {
                    self.out.bound.insert(format!("_{class}{name}"));
                }
            }
        }
        self.out.bound.insert(name);
    }

    /// A class binds its name where it stands; inside it private names are mangled.
    fn class(&mut self, node: Node<'_>) {
        self.field(node, "name");
        if self.classes.is_empty() {
            self.out.classes.push((node.start_byte(), node.end_byte()));
        }
        let name = node
            .child_by_field_name("name")
            .map(|n| self.text(n))
            .unwrap_or_default();
        self.classes.push(name);
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
        self.classes.pop();
    }

    fn field(&mut self, node: Node<'_>, field: &str) {
        if let Some(target) = node.child_by_field_name(field) {
            self.targets(target);
        }
    }

    fn field_identifiers(&mut self, node: Node<'_>, field: &str) {
        if let Some(target) = node.child_by_field_name(field) {
            self.identifiers(target);
        }
    }

    fn children(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.targets(child);
        }
    }

    /// Names a target binds: identifiers through tuple, list, star and parenthesized forms,
    /// never an attribute or a subscript.
    fn targets(&mut self, node: Node<'_>) {
        match node.kind() {
            "identifier" => {
                let name = self.text(node);
                self.bind(name);
            }
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "splat_pattern"
            | "dictionary_splat_pattern"
            | "as_pattern_target"
            | "tuple"
            | "list"
            | "list_splat"
            | "expression_list"
            | "parenthesized_expression" => self.children(node),
            _ => {}
        }
    }

    /// Every identifier under `node` (a superset of the names it binds).
    fn identifiers(&mut self, node: Node<'_>) {
        if node.kind() == "identifier" {
            let name = self.text(node);
            self.bind(name);
            return;
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.identifiers(child);
        }
    }

    fn alias(&mut self, node: Node<'_>) {
        if let Some(alias) = node.child_by_field_name("alias") {
            self.targets(alias);
            return;
        }
        // Some grammar forms expose the alias only as the child after `as`.
        let mut cursor = node.walk();
        let aliases: Vec<_> = node
            .named_children(&mut cursor)
            .filter(|child| child.prev_sibling().is_some_and(|prev| prev.kind() == "as"))
            .collect();
        for alias in aliases {
            self.targets(alias);
        }
    }

    fn parameters(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        for param in node.named_children(&mut cursor) {
            match param.kind() {
                "default_parameter" | "typed_default_parameter" => self.field(param, "name"),
                // `name: type`: the first child is the name, the rest the annotation.
                "typed_parameter" => {
                    if let Some(first) = param.named_child(0) {
                        self.targets(first);
                    }
                }
                _ => self.targets(param),
            }
        }
    }

    /// `import a.b` binds `a`, `import a.b as c` binds `c`; `from __future__ import x` binds `x`.
    fn import(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        for name in node.children_by_field_name("name", &mut cursor) {
            let bound = match name.kind() {
                "aliased_import" => name.child_by_field_name("alias"),
                _ => name.named_child(0),
            };
            if let Some(bound) = bound.filter(|b| b.kind() == "identifier") {
                let bound = self.text(bound);
                self.bind(bound);
            }
        }
    }

    fn import_from(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        if node
            .named_children(&mut cursor)
            .any(|c| c.kind() == "wildcard_import")
        {
            self.out.opaque = true; // A star import can bind any name.
            return;
        }
        let mut cursor = node.walk();
        let names: Vec<_> = node.children_by_field_name("name", &mut cursor).collect();
        for name in names {
            match name.kind() {
                "aliased_import" => self.field(name, "alias"),
                // `from m import a`; an unreadable name binds all its identifiers.
                _ => self.identifiers(name),
            }
        }
    }

    fn namespace_call(&mut self, node: Node<'_>) {
        let function = node.child_by_field_name("function");
        let Some(name) = function
            .filter(|f| f.kind() == "identifier")
            .map(|f| self.text(f))
            .filter(|name| NAMESPACE_CALLS.contains(&name.as_str()))
        else {
            return;
        };
        // `vars(x)` reads `x`'s attributes; only `vars()` is the calling namespace.
        let no_arguments = node
            .child_by_field_name("arguments")
            .is_some_and(|a| a.named_child_count() == 0);
        if name != "vars" || no_arguments {
            self.out.opaque = true;
        }
    }

    /// `sys.modules[__name__]`: the module's own namespace, written by attribute or `setattr`.
    fn module_self_access(&mut self, node: Node<'_>) {
        let value = node.child_by_field_name("value");
        let key = node.child_by_field_name("subscript");
        if value.is_some_and(|v| self.text(v).replace(char::is_whitespace, "") == "sys.modules")
            && key.is_some_and(|k| self.text(k) == "__name__")
        {
            self.out.opaque = true;
        }
    }
}
