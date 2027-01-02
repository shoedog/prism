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
    /// An accessor or a signature without a body.
    Other,
    Field,
    /// A computed key that can be the name, or a missing body.
    Unclear,
}

impl ParsedFile {
    /// The class whose constructor runs `call` as `super(..)`.
    pub(crate) fn js_ts_super_constructor_call<'a>(&self, call: Node<'a>) -> Option<Node<'a>> {
        call.child_by_field_name("function")
            .filter(|n| n.kind() == "super")?;
        let (class, member) = self.js_ts_class_of_this(call)?;
        (self.js_ts_own_constructor(class) == Some(member)).then_some(class)
    }

    /// `call` as `super.m(..)` in a class body.
    pub(crate) fn js_ts_super_call<'a>(&'a self, call: Node<'a>) -> Option<JsSuperCall<'a>> {
        let callee = call
            .child_by_field_name("function")
            .filter(|n| n.kind() == "member_expression")?;
        callee
            .child_by_field_name("object")
            .filter(|n| n.kind() == "super")?;
        let name = self.node_text(&callee.child_by_field_name("property")?);
        let (class, member) = self.js_ts_class_of_this(call)?;
        Some(JsSuperCall {
            name,
            class,
            is_static: member.kind() == "class_static_block" || has_static(member),
        })
    }

    /// The class whose `this` and `super` hold at `node`, and the member of it around `node`.
    /// Arrow functions take both from around them; every other function has its own or none.
    pub(crate) fn js_ts_class_of_this<'a>(
        &self,
        mut node: Node<'a>,
    ) -> Option<(Node<'a>, Node<'a>)> {
        while let Some(parent) = node.parent() {
            match parent.kind() {
                "class_body" => return Some((parent.parent()?, node)),
                // A method of an object literal; a key or a decorator runs outside the member.
                "method_definition" if parent.parent()?.kind() != "class_body" => return None,
                "function_declaration"
                | "function_expression"
                | "generator_function"
                | "generator_function_declaration"
                | "computed_property_name"
                | "decorator" => return None,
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

    /// The named module class. Unread export claims permit a possible declaration.
    pub(crate) fn js_ts_module_class<'a>(
        &'a self,
        name: &str,
        cache: &mut JsBindingCache<'a>,
        claims_readable: bool,
    ) -> Option<Node<'a>> {
        let class = self.js_ts_top_level_classes().find(|class| {
            class
                .child_by_field_name("name")
                .is_some_and(|n| self.node_text(&n) == name)
        })?;
        (!claims_readable
            || self.js_ts_module_binding(name, class, cache) == JsBinding::Refused("not_callable"))
        .then_some(class)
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

    pub(crate) fn js_ts_own_methods<'a>(&self, class: Node<'a>) -> impl Iterator<Item = Node<'a>> {
        class
            .child_by_field_name("body")
            .into_iter()
            .flat_map(|body| {
                (0..body.named_child_count())
                    .filter_map(move |i| body.named_child(i))
                    .filter_map(|member| match member.kind() {
                        "method_definition" => Some(member),
                        "field_definition" | "public_field_definition" => {
                            member.child_by_field_name("value").filter(|value| {
                                matches!(
                                    value.kind(),
                                    "arrow_function" | "function_expression" | "generator_function"
                                )
                            })
                        }
                        _ => None,
                    })
            })
    }

    /// What the body of `class` declares as `name`.
    pub(crate) fn js_ts_member<'a>(
        &'a self,
        class: Node<'a>,
        name: &str,
        is_static: bool,
        cache: &mut JsBindingCache<'a>,
    ) -> JsMember<'a> {
        let Some(body) = class.child_by_field_name("body") else {
            return JsMember::Unclear;
        };
        let mut cursor = body.walk();
        let mut found = JsMember::Absent;
        for member in body.named_children(&mut cursor) {
            if is_static && member.kind() == "class_static_block" {
                continue;
            }
            if has_static(member) != is_static {
                continue;
            }
            let field = matches!(
                member.kind(),
                "field_definition" | "public_field_definition"
            );
            // An instance field is no part of the prototype, where `super.m` looks.
            if field && (!is_static || has_token(member, "declare")) {
                continue;
            }
            let key = member
                .child_by_field_name("name")
                .or_else(|| member.child_by_field_name("property"));
            let Some(key) = key else { continue };
            let text = self.node_text(&key);
            if text.contains('\\') {
                return JsMember::Unclear;
            }
            let named = match key.kind() {
                "computed_property_name" if self.js_ts_well_known_symbol(key, cache) => false,
                "computed_property_name" => return JsMember::Unclear,
                "string" => self.js_ts_module_export_name(key).as_deref() == Some(name),
                _ => text == name,
            };
            if !named {
                continue;
            }
            // Static fields run after the methods have been installed.
            if field {
                return JsMember::Field;
            }
            let mut cursor = member.walk();
            let accessor = member
                .children(&mut cursor)
                .any(|n| matches!(n.kind(), "get" | "set"));
            let method = member.kind() == "method_definition"
                && !accessor
                && member.child_by_field_name("body").is_some();
            if method {
                found = JsMember::Method(member);
            } else if accessor || !matches!(found, JsMember::Method(_)) {
                found = JsMember::Other;
            }
        }
        found
    }

    pub(super) fn js_ts_well_known_symbol<'a>(
        &'a self,
        key: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        let Some(member) = key
            .named_child(0)
            .filter(|node| node.kind() == "member_expression")
        else {
            return false;
        };
        let (Some(object), Some(property)) = (
            member.child_by_field_name("object"),
            member.child_by_field_name("property"),
        ) else {
            return false;
        };
        self.node_text(&object) == "Symbol"
            && matches!(
                self.node_text(&property),
                "asyncIterator"
                    | "hasInstance"
                    | "isConcatSpreadable"
                    | "iterator"
                    | "match"
                    | "matchAll"
                    | "replace"
                    | "search"
                    | "species"
                    | "split"
                    | "toPrimitive"
                    | "toStringTag"
                    | "unscopables"
                    | "dispose"
                    | "asyncDispose"
            )
            && self.js_ts_site_binding(object, "Symbol", cache) == JsBinding::Refused("unbound")
    }
}

fn has_static(member: Node<'_>) -> bool {
    has_token(member, "static")
}

fn has_token(member: Node<'_>, token: &str) -> bool {
    let mut cursor = member.walk();
    let found = member.children(&mut cursor).any(|n| n.kind() == token);
    found
}
