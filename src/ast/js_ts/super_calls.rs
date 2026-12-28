//! The syntax of `super.m()` in JavaScript and TypeScript (#1331): the calls with the class
//! that holds them, what the name after `extends` is bound to, and what a class declares under
//! a name. `resolution::super_calls` puts these together.

use crate::ast::js_binding::{is_class, JsBinding, JsBindingCache};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `super.m(..)` in a class body. In an object literal `super` is the literal's prototype, and
/// such a call has no answer here.
pub(crate) struct JsSuperCall<'a> {
    pub name: &'a str,
    pub class: Node<'a>,
    /// In a static method, field or block `super` is the base class itself.
    pub is_static: bool,
}

/// The class after `extends`.
pub(crate) enum JsBase<'a> {
    /// No `extends`.
    None,
    /// A class of the same file that nothing else is bound to.
    Local(Node<'a>),
    /// The name of an `import` statement.
    Import(&'a str),
    /// A call, a member, a written name or a name without a declaration.
    Unknown,
}

/// What a class body declares under a name, on the side (static or not) that was asked.
pub(crate) enum JsMember<'a> {
    Absent,
    Method(Node<'a>),
    /// An accessor, a signature without a body, or a static field: no method to call.
    Other,
    /// Two methods, or a computed key that can be the name.
    Unclear,
}

impl ParsedFile {
    /// `call` as `super.m(..)` in a class body.
    pub(crate) fn js_ts_super_call<'a>(&'a self, call: Node<'a>) -> Option<JsSuperCall<'a>> {
        let callee = call
            .child_by_field_name("function")
            .filter(|n| n.kind() == "member_expression")?;
        callee
            .child_by_field_name("object")
            .filter(|n| n.kind() == "super")?;
        let name = self.node_text(&callee.child_by_field_name("property")?);
        // Arrow functions take `super` from around them; every other function has none.
        let mut node = call;
        while let Some(parent) = node.parent() {
            match parent.kind() {
                "class_body" => {
                    return Some(JsSuperCall {
                        name,
                        class: parent.parent()?,
                        is_static: node.kind() == "class_static_block" || has_static(node),
                    })
                }
                // A method of an object literal; a key or a decorator runs outside the member.
                "method_definition" if parent.parent()?.kind() != "class_body" => return None,
                "function_declaration"
                | "function_expression"
                | "generator_function"
                | "generator_function_declaration"
                | "computed_property_name"
                | "decorator"
                | "class_heritage" => return None,
                _ => node = parent,
            }
        }
        None
    }

    /// What `extends` names. The binding is looked up where the name stands.
    pub(crate) fn js_ts_base<'a>(
        &'a self,
        class: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> JsBase<'a> {
        let mut cursor = class.walk();
        let Some(heritage) = class
            .children(&mut cursor)
            .find(|n| n.kind() == "class_heritage")
        else {
            return JsBase::None;
        };
        // JavaScript puts the expression here, TypeScript puts an `extends_clause` around it.
        let mut cursor = heritage.walk();
        let clause = heritage
            .children(&mut cursor)
            .find(|n| n.kind() == "extends_clause");
        let value = match clause {
            Some(clause) => clause.child_by_field_name("value"),
            None if heritage.child(0).is_some_and(|n| n.kind() == "extends") => {
                heritage.named_child(0)
            }
            // Only `implements`.
            None => return JsBase::None,
        };
        let Some(ident) = value.filter(|n| n.kind() == "identifier") else {
            return JsBase::Unknown;
        };
        let name = self.node_text(&ident);
        let (binding, declaration) = self.js_ts_site_binding_and_declaration(ident, name, cache);
        match (binding, declaration.map(|(_, d)| d)) {
            (JsBinding::Refused("not_callable"), Some(d))
                if is_class(d.kind()) && d.kind() != "class" =>
            {
                JsBase::Local(d)
            }
            (JsBinding::Import, Some(d)) if d.kind() == "import_statement" => JsBase::Import(name),
            _ => JsBase::Unknown,
        }
    }

    /// The class that the module declares once under `name` and never writes.
    pub(crate) fn js_ts_module_class<'a>(
        &'a self,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Node<'a>> {
        let class = self.js_ts_top_level_classes().find(|class| {
            class
                .child_by_field_name("name")
                .is_some_and(|n| self.node_text(&n) == name)
        })?;
        (self.js_ts_module_binding(name, class, cache) == JsBinding::Refused("not_callable"))
            .then_some(class)
    }

    /// The local name of the class that an `export` statement declares as `exported`. The export
    /// facts leave out abstract and decorated classes.
    pub(crate) fn js_ts_exported_class_name(&self, exported: &str) -> Option<&str> {
        self.js_ts_top_level_classes().find_map(|class| {
            let statement = class.parent()?;
            if statement.kind() != "export_statement" {
                return None;
            }
            let name = self.node_text(&class.child_by_field_name("name")?);
            let mut cursor = statement.walk();
            let default = statement
                .children(&mut cursor)
                .any(|n| n.kind() == "default");
            (exported == if default { "default" } else { name }).then_some(name)
        })
    }

    fn js_ts_top_level_classes(&self) -> impl Iterator<Item = Node<'_>> {
        let root = self.tree.root_node();
        (0..root.named_child_count()).filter_map(move |i| {
            let node = root.named_child(i)?;
            let node = match node.kind() {
                "export_statement" => node.child_by_field_name("declaration")?,
                _ => node,
            };
            (is_class(node.kind()) && node.kind() != "class").then_some(node)
        })
    }

    /// What the body of `class` declares as `name`.
    pub(crate) fn js_ts_member<'a>(
        &self,
        class: Node<'a>,
        name: &str,
        is_static: bool,
    ) -> JsMember<'a> {
        let Some(body) = class.child_by_field_name("body") else {
            return JsMember::Unclear;
        };
        let mut cursor = body.walk();
        let mut found = JsMember::Absent;
        for member in body.named_children(&mut cursor) {
            if has_static(member) != is_static {
                continue;
            }
            let field = matches!(
                member.kind(),
                "field_definition" | "public_field_definition"
            );
            // An instance field is no part of the prototype, where `super.m` looks.
            if field && !is_static {
                continue;
            }
            let key = member
                .child_by_field_name("name")
                .or_else(|| member.child_by_field_name("property"));
            let Some(key) = key else { continue };
            let text = self.node_text(&key);
            let named = match key.kind() {
                "computed_property_name" if text.starts_with("[Symbol.") => false,
                "computed_property_name" => return JsMember::Unclear,
                "string" => text.get(1..text.len() - 1) == Some(name),
                _ => text == name,
            };
            if !named {
                continue;
            }
            let mut cursor = member.walk();
            let accessor = member
                .children(&mut cursor)
                .any(|n| matches!(n.kind(), "get" | "set"));
            let method = member.kind() == "method_definition"
                && !accessor
                && member.child_by_field_name("body").is_some();
            found = match (found, method) {
                (JsMember::Absent | JsMember::Other, true) => JsMember::Method(member),
                (JsMember::Method(first), false) if !field && !accessor => JsMember::Method(first),
                (JsMember::Absent | JsMember::Other, false) => JsMember::Other,
                _ => return JsMember::Unclear,
            };
        }
        found
    }
}

fn has_static(member: Node<'_>) -> bool {
    let mut cursor = member.walk();
    let found = member.children(&mut cursor).any(|n| n.kind() == "static");
    found
}
