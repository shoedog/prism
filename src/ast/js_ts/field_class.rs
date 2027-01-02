//! The syntax of `this.f.m()` where the source writes the class of the field `f`: the call with
//! the class of its `this`, what a class body writes for `f`, and what it declares as `m`.
//! `resolution::super_calls::js_ts::field` puts these together.

use crate::ast::js_binding::{is_class, JsBindingCache};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// `this.f.m(..)` where `this` is an instance of `class`.
pub(crate) struct JsFieldCall<'a> {
    pub field: &'a str,
    pub name: &'a str,
    pub class: Node<'a>,
}

/// What a class body writes for an instance field.
pub(crate) enum JsFieldClass<'a> {
    Absent,
    /// A type name: `f: C`, `private f?: C | null` or `f: C<T>`.
    Type(Node<'a>),
    /// `f = new C()` without a type.
    New(Node<'a>),
    /// Another type or value, two declarations, an accessor or a computed key.
    Other,
}

#[derive(Clone, Copy)]
enum Slot<'a> {
    Field(Node<'a>),
    Method(Node<'a>),
    Other,
}

#[derive(Default)]
pub(crate) struct JsFieldMembers<'a> {
    slots: BTreeMap<&'a str, Slot<'a>>,
    pub has_static_block: bool,
    computed_instance_key: bool,
    writes: Option<BTreeSet<Option<&'a str>>>,
}

impl<'a> JsFieldMembers<'a> {
    fn add(&mut self, name: &'a str, slot: Slot<'a>) -> Option<()> {
        if name.contains('\\') {
            return None;
        }
        self.slots
            .entry(name)
            .and_modify(|old| *old = Slot::Other)
            .or_insert(slot);
        Some(())
    }

    pub(crate) fn field_class(&self, parsed: &'a ParsedFile, name: &str) -> JsFieldClass<'a> {
        let field = match self.slots.get(name) {
            None => return JsFieldClass::Absent,
            Some(Slot::Field(field)) => *field,
            _ => return JsFieldClass::Other,
        };
        if let Some(annotation) = field.child_by_field_name("type") {
            return first_syntax_child(annotation)
                .and_then(|ty| parsed.js_ts_class_type_name(ty))
                .map_or(JsFieldClass::Other, JsFieldClass::Type);
        }
        field
            .child_by_field_name("value")
            .filter(|n| n.kind() == "new_expression")
            .and_then(|n| parsed.js_ts_new_class_name(n))
            .map_or(JsFieldClass::Other, JsFieldClass::New)
    }

    /// The outer option is absent when a slot exists but cannot be called.
    pub(crate) fn method(&self, name: &str) -> Option<Option<Node<'a>>> {
        match self.slots.get(name) {
            None => Some(None),
            Some(Slot::Method(method)) => Some(Some(*method)),
            Some(Slot::Field(field)) => field
                .child_by_field_name("value")
                .filter(|n| n.kind() == "arrow_function")
                .map(Some),
            Some(Slot::Other) => None,
        }
    }

    pub(crate) fn proves_arrow(
        &mut self,
        parsed: &'a ParsedFile,
        arrow: Node<'a>,
        name: &str,
    ) -> bool {
        let Some(slot) = arrow.parent() else {
            return false;
        };
        let Some(body) = slot.parent() else {
            return false;
        };
        let Some(key) = slot
            .child_by_field_name("name")
            .or_else(|| slot.child_by_field_name("property"))
        else {
            return false;
        };
        if self.computed_instance_key || parsed.js_ts_arrow_slot_unproven(arrow, slot, key) {
            return false;
        }
        let writes = self
            .writes
            .get_or_insert_with(|| parsed.js_ts_field_write_keys(body));
        !writes.contains(&None) && !writes.contains(&Some(name))
    }
}

impl ParsedFile {
    /// A direct `this.m()` call on the enclosing instance, including in a lexical arrow.
    pub(crate) fn js_ts_this_call<'a>(&'a self, call: Node<'a>) -> Option<(Node<'a>, &'a str)> {
        let callee = call
            .child_by_field_name("function")
            .filter(|n| n.kind() == "member_expression")?;
        callee
            .child_by_field_name("object")
            .filter(|n| n.kind() == "this")?;
        let name = callee
            .child_by_field_name("property")
            .filter(|n| n.kind() == "property_identifier")?;
        Some((
            self.js_ts_instance_class_of_this(call)?,
            self.node_text(&name),
        ))
    }

    pub(crate) fn js_ts_field_call<'a>(&'a self, call: Node<'a>) -> Option<JsFieldCall<'a>> {
        let callee = call
            .child_by_field_name("function")
            .filter(|n| n.kind() == "member_expression")?;
        let mut object = callee.child_by_field_name("object")?;
        // `this.f!.m()` and `(this.f).m()` have the type of the field; a cast has its own.
        while matches!(
            object.kind(),
            "non_null_expression" | "parenthesized_expression"
        ) {
            object = first_syntax_child(object)?;
        }
        let this = object.child_by_field_name("object")?;
        if object.kind() != "member_expression" || this.kind() != "this" {
            return None;
        }
        let class = self.js_ts_instance_class_of_this(call)?;
        let name = callee.child_by_field_name("property")?;
        if name.kind() == "private_property_identifier" {
            return None;
        }
        Some(JsFieldCall {
            field: self.node_text(&object.child_by_field_name("property")?),
            name: self.node_text(&name),
            class,
        })
    }

    fn js_ts_instance_class_of_this<'a>(&self, call: Node<'a>) -> Option<Node<'a>> {
        let (class, member) = self.js_ts_class_of_this(call)?;
        (member.kind() != "class_static_block"
            && !self.js_ts_method_is_static(&member)
            && !self.js_ts_has_explicit_this(member))
        .then_some(class)
    }

    pub(crate) fn js_ts_field_members<'a>(
        &'a self,
        class: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<JsFieldMembers<'a>> {
        let body = class
            .child_by_field_name("body")
            .filter(|_| !class.has_error())?;
        let mut members = JsFieldMembers::default();
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            members.has_static_block |= member.kind() == "class_static_block";
            let Some(key) = member
                .child_by_field_name("name")
                .or_else(|| member.child_by_field_name("property"))
            else {
                continue;
            };
            let text = self.node_text(&key);
            if text.contains('\\') {
                return None;
            }
            let field = matches!(
                member.kind(),
                "field_definition" | "public_field_definition"
            );
            let is_static = self.js_ts_method_is_static(&member);
            if key.kind() == "computed_property_name" && (field || !is_static) {
                members.computed_instance_key |= !is_static;
                if !self.js_ts_well_known_symbol(key, cache) {
                    return None;
                }
                continue;
            }
            if is_static {
                continue;
            }
            let mut cursor = member.walk();
            let method = member.kind() == "method_definition"
                && member.child_by_field_name("body").is_some()
                && !member
                    .children(&mut cursor)
                    .any(|n| matches!(n.kind(), "get" | "set"));
            let slot = if field {
                Slot::Field(member)
            } else if method {
                Slot::Method(member)
            } else {
                Slot::Other
            };
            let name = if key.kind() == "string" {
                let name = &text[1..text.len() - 1];
                // A quoted "#f" is a public key and cannot match dot syntax.
                if name.starts_with('#') {
                    continue;
                }
                name
            } else {
                text
            };
            members.add(name, slot)?;
            if method && name == "constructor" {
                if let Some(parameters) = member.child_by_field_name("parameters") {
                    let mut cursor = parameters.walk();
                    for parameter in parameters.named_children(&mut cursor) {
                        if let Some(name) = self.js_ts_parameter_property(parameter) {
                            members.add(name, Slot::Field(parameter))?;
                        }
                    }
                }
            }
        }
        Some(members)
    }

    /// The field that `constructor(private f: C)` declares.
    fn js_ts_parameter_property(&self, parameter: Node<'_>) -> Option<&str> {
        let mut cursor = parameter.walk();
        parameter.children(&mut cursor).find(|n| {
            matches!(
                n.kind(),
                "accessibility_modifier" | "override_modifier" | "readonly"
            )
        })?;
        Some(self.node_text(&parameter.child_by_field_name("pattern")?))
    }

    /// The one name in `C`, `C<T>`, `C | null` and `C | undefined`.
    fn js_ts_class_type_name<'a>(&self, ty: Node<'a>) -> Option<Node<'a>> {
        match ty.kind() {
            "type_identifier" => Some(ty),
            "generic_type" => ty
                .child_by_field_name("name")
                .filter(|n| n.kind() == "type_identifier"),
            "parenthesized_type" => self.js_ts_class_type_name(first_syntax_child(ty)?),
            "union_type" => {
                let empty = |n: &Node<'_>| matches!(self.node_text(n), "null" | "undefined");
                let mut cursor = ty.walk();
                let mut rest = ty
                    .named_children(&mut cursor)
                    .filter(|n| !n.is_extra() && !empty(n));
                let one = rest.next()?;
                rest.next()
                    .is_none()
                    .then(|| self.js_ts_class_type_name(one))?
            }
            _ => None,
        }
    }

    /// Whether the type name at `ident` means what the module declares or imports under it: no
    /// type parameter and no declaration of a nearer scope has the name.
    pub(crate) fn js_ts_is_module_type(&self, ident: Node<'_>) -> bool {
        let name = self.node_text(&ident);
        let named = |n: Node<'_>| {
            n.child_by_field_name("name")
                .is_some_and(|n| self.node_text(&n) == name)
        };
        let declares_name = |n: Node<'_>| {
            named(n)
                || (n.kind() == "import_alias"
                    && first_syntax_child(n).is_some_and(|id| self.node_text(&id) == name))
        };
        std::iter::successors(ident.parent(), |n| n.parent())
            .take_while(|scope| scope.kind() != "program")
            .all(|scope| {
                let parameter = scope
                    .child_by_field_name("type_parameters")
                    .is_some_and(|list| any_child(list, &named));
                let own_name = scope.kind() == "class" && named(scope);
                !parameter
                    && !own_name
                    && self.js_ts_namespace_is_closed(scope)
                    && !(local_type_scope(scope) && scope_declares(scope, &declares_name))
            })
    }

    fn js_ts_namespace_is_closed(&self, namespace: Node<'_>) -> bool {
        let Some(name) = self.js_ts_namespace_root_name(namespace) else {
            return true;
        };
        let Some(scope) = std::iter::successors(namespace.parent(), |n| n.parent())
            .find(|&n| n.kind() == "program" || local_type_scope(n))
        else {
            return false;
        };
        (scope.kind() != "program" || self.js_ts_is_module())
            && !scope_declares(scope, &|other| {
                other != namespace
                    && self.js_ts_namespace_root_name(other).as_deref() == Some(&name)
            })
    }

    fn js_ts_namespace_root_name(&self, node: Node<'_>) -> Option<std::borrow::Cow<'_, str>> {
        if !matches!(node.kind(), "internal_module" | "module") {
            return None;
        }
        let mut name = node.child_by_field_name("name")?;
        while let Some(object) = name.child_by_field_name("object") {
            name = object;
        }
        if name.kind() != "identifier" {
            return None;
        }
        let text = self.node_text(&name);
        if text.contains('\\') {
            Self::js_ts_decoded_identifier(text).map(Into::into)
        } else {
            Some(text.into())
        }
    }

    /// Whether the module declares another type with one of these names.
    pub(crate) fn js_ts_declares_other_type(&self, names: &[&str]) -> bool {
        self.js_ts_scope_declares_other_type(self.tree.root_node(), names)
    }

    pub(crate) fn js_ts_has_local_class_merge(&self, class: Node<'_>, name: &str) -> bool {
        if !matches!(
            class.kind(),
            "class_declaration" | "abstract_class_declaration"
        ) {
            return false;
        }
        let scope =
            std::iter::successors(class.parent(), |n| n.parent()).find(|&n| local_type_scope(n));
        scope.is_some_and(|n| self.js_ts_scope_declares_other_type(n, &[name]))
    }

    fn js_ts_scope_declares_other_type(&self, scope: Node<'_>, names: &[&str]) -> bool {
        let named = |n: Node<'_>| {
            !is_class(n.kind())
                && n.child_by_field_name("name")
                    .is_some_and(|n| names.contains(&self.node_text(&n)))
        };
        scope_declares(scope, &named)
    }
}

fn local_type_scope(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "statement_block" | "class_static_block" | "switch_body"
    )
}

fn any_child(node: Node<'_>, test: &dyn Fn(Node<'_>) -> bool) -> bool {
    (0..node.named_child_count())
        .filter_map(|i| node.named_child(i))
        .any(test)
}

fn scope_declares(scope: Node<'_>, named: &dyn Fn(Node<'_>) -> bool) -> bool {
    if scope.kind() == "switch_body" {
        return any_child(scope, &|arm| {
            let mut cursor = arm.walk();
            let found = arm
                .children_by_field_name("body", &mut cursor)
                .any(|n| type_declared(n, named));
            found
        });
    }
    any_child(scope, &|n| type_declared(n, named))
}

fn first_syntax_child(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let child = node.named_children(&mut cursor).find(|n| !n.is_extra());
    child
}

/// Whether a statement declares a type that `named` accepts.
fn type_declared(statement: Node<'_>, named: &dyn Fn(Node<'_>) -> bool) -> bool {
    match statement.kind() {
        "export_statement" | "ambient_declaration" | "expression_statement" => (0..statement
            .named_child_count())
            .filter_map(|i| statement.named_child(i))
            .any(|n| type_declared(n, named)),
        "class_declaration"
        | "abstract_class_declaration"
        | "interface_declaration"
        | "type_alias_declaration"
        | "enum_declaration"
        | "internal_module"
        | "module"
        | "import_alias" => named(statement),
        _ => false,
    }
}

#[cfg(test)]
#[path = "field_class_tests.rs"]
mod tests;
