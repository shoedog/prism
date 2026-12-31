//! The syntax of `this.f.m()` where the source writes the class of the field `f`: the call with
//! the class of its `this`, what a class body writes for `f`, and what it declares as `m`.
//! `resolution::super_calls::js_ts::field` puts these together.

use crate::ast::js_binding::{is_class, JsBindingCache};
use crate::ast::js_ts::super_calls::JsMember;
use crate::ast::ParsedFile;
use crate::languages::Language;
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

impl ParsedFile {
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
            object = object.named_child(0)?;
        }
        let this = object.child_by_field_name("object")?;
        if object.kind() != "member_expression" || this.kind() != "this" {
            return None;
        }
        let (class, member) = self.js_ts_class_of_this(call)?;
        if member.kind() == "class_static_block" || self.js_ts_method_is_static(&member) {
            return None;
        }
        // `m(this: T)` writes another type for `this`.
        let parameters = member.child_by_field_name("parameters");
        let this_parameter = parameters
            .and_then(|p| p.named_child(0))
            .and_then(|p| p.child_by_field_name("pattern"))
            .is_some_and(|n| n.kind() == "this");
        (!this_parameter).then_some(JsFieldCall {
            field: self.node_text(&object.child_by_field_name("property")?),
            name: self.node_text(&callee.child_by_field_name("property")?),
            class,
        })
    }

    /// What `class` itself writes for its instance field `name`.
    pub(crate) fn js_ts_field_class<'a>(
        &'a self,
        class: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> JsFieldClass<'a> {
        if self.js_ts_computed_field(class, cache)
            || !matches!(
                self.js_ts_member(class, name, false, cache),
                JsMember::Absent
            )
        {
            return JsFieldClass::Other;
        }
        let mut declared = self.js_ts_instance_fields(class, name).into_iter();
        let Some(field) = declared.next() else {
            return JsFieldClass::Absent;
        };
        if declared.next().is_some() {
            return JsFieldClass::Other;
        }
        if let Some(annotation) = field.child_by_field_name("type") {
            return annotation
                .named_child(0)
                .and_then(|ty| self.js_ts_class_type_name(ty))
                .map_or(JsFieldClass::Other, JsFieldClass::Type);
        }
        field
            .child_by_field_name("value")
            // Without a type, plain JavaScript gives the field every class written to it.
            .filter(|n| n.kind() == "new_expression" && self.language != Language::JavaScript)
            .and_then(|n| self.js_ts_new_class_name(n))
            .map_or(JsFieldClass::Other, JsFieldClass::New)
    }

    /// The callable that an instance of `class` has as `name` from this class itself.
    /// `None`: something else, or a slot that cannot be read.
    pub(crate) fn js_ts_instance_method<'a>(
        &'a self,
        class: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<JsMember<'a>> {
        if self.js_ts_computed_field(class, cache) {
            return None;
        }
        let member = self.js_ts_member(class, name, false, cache);
        let fields = self.js_ts_instance_fields(class, name);
        match (member, fields.as_slice()) {
            (JsMember::Absent, []) => Some(JsMember::Absent),
            (JsMember::Method(method), []) => Some(JsMember::Method(method)),
            (JsMember::Absent, [field]) => field
                .child_by_field_name("value")
                .filter(|n| n.kind() == "arrow_function")
                .map(JsMember::Method),
            _ => None,
        }
    }

    /// Whether a field of `class` has a computed key, which can be any name: `['m'] = () => 1`.
    fn js_ts_computed_field<'a>(&'a self, class: Node<'a>, cache: &mut JsBindingCache<'a>) -> bool {
        let Some(body) = class.child_by_field_name("body") else {
            return false;
        };
        let mut cursor = body.walk();
        let mut fields = body.named_children(&mut cursor).filter(|member| {
            matches!(
                member.kind(),
                "field_definition" | "public_field_definition"
            )
        });
        fields.any(|field| {
            let key = field
                .child_by_field_name("name")
                .or_else(|| field.child_by_field_name("property"));
            key.is_some_and(|key| {
                key.kind() == "computed_property_name" && !self.js_ts_well_known_symbol(key, cache)
            })
        })
    }

    /// The instance fields and the parameter properties of a class named `name`.
    fn js_ts_instance_fields<'a>(&'a self, class: Node<'a>, name: &str) -> Vec<Node<'a>> {
        let mut out = Vec::new();
        let Some(body) = class.child_by_field_name("body") else {
            return out;
        };
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            let key = member
                .child_by_field_name("name")
                .or_else(|| member.child_by_field_name("property"));
            let key = key.map(|n| self.node_text(&n));
            match member.kind() {
                "field_definition" | "public_field_definition"
                    if key.is_some_and(|key| key.trim_matches(['\'', '"']) == name)
                        && !self.js_ts_method_is_static(&member) =>
                {
                    out.push(member)
                }
                "method_definition" if key == Some("constructor") => {
                    let parameters = member.child_by_field_name("parameters");
                    let count = parameters.map_or(0, |p| p.named_child_count());
                    out.extend(
                        (0..count)
                            .filter_map(|i| parameters?.named_child(i))
                            .filter(|p| self.js_ts_parameter_property(*p) == Some(name)),
                    );
                }
                _ => {}
            }
        }
        out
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
            "parenthesized_type" => self.js_ts_class_type_name(ty.named_child(0)?),
            "union_type" => {
                let empty = |n: &Node<'_>| matches!(self.node_text(n), "null" | "undefined");
                let mut cursor = ty.walk();
                let mut rest = ty.named_children(&mut cursor).filter(|n| !empty(n));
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
        let any = |scope: Node<'_>, test: &dyn Fn(Node<'_>) -> bool| {
            (0..scope.named_child_count())
                .filter_map(|i| scope.named_child(i))
                .any(test)
        };
        std::iter::successors(ident.parent(), |n| n.parent())
            .take_while(|scope| scope.kind() != "program")
            .all(|scope| {
                let parameter = scope
                    .child_by_field_name("type_parameters")
                    .is_some_and(|list| any(list, &named));
                let own_name = scope.kind() == "class" && named(scope);
                let block = matches!(
                    scope.kind(),
                    "statement_block" | "class_static_block" | "switch_case" | "switch_default"
                );
                !parameter && !own_name && !(block && any(scope, &|n| type_declared(n, &named)))
            })
    }

    /// Whether the module declares an interface, a type alias or an enum with one of `names`: it
    /// can add members to the class, or be what the name means as a type.
    pub(crate) fn js_ts_declares_other_type(&self, names: &[&str]) -> bool {
        let root = self.tree.root_node();
        let named = |n: Node<'_>| {
            !is_class(n.kind())
                && n.child_by_field_name("name")
                    .is_some_and(|n| names.contains(&self.node_text(&n)))
        };
        (0..root.named_child_count())
            .filter_map(|i| root.named_child(i))
            .any(|n| type_declared(n, &named))
    }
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
        | "internal_module" => named(statement),
        _ => false,
    }
}

#[cfg(test)]
#[path = "field_class_tests.rs"]
mod tests;
