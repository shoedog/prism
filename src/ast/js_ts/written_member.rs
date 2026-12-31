//! `export const Q = { m() {} }`, `export class C { static m() {} }`: the function that the
//! source writes as member `m` of a module-level value.
//!
//! One writer only: the member is written once, nothing after it in the literal can replace it
//! (a spread, a computed key), and the file does not write `Q.m`, any `Q[..]`, or `Q` itself.
//! Not looked for: a write from another file or through another name of the object
//! (`r = Q`), or a `Proxy`.
use super::props_keys::{definite_key, is_transparent_wrapper, strip_transparent_wrappers};
use crate::ast::js_binding::{is_class, JsBindingCache};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `(value, member)`. The value is its local name, or `default` for `export default`; the flag
/// says that the declaration itself exports it under that name.
pub(crate) type WrittenMember = ((String, String), bool);

impl ParsedFile {
    pub(crate) fn js_ts_written_member<'a>(
        &'a self,
        function: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<WrittenMember> {
        let mut entry = function;
        while !matches!(
            entry.kind(),
            "method_definition" | "pair" | "public_field_definition" | "field_definition"
        ) {
            entry = entry.parent().filter(|n| {
                is_transparent_wrapper(n.kind())
                    || matches!(
                        n.kind(),
                        "pair" | "public_field_definition" | "field_definition"
                    )
            })?;
        }
        let holder = entry.parent()?;
        let class = holder.kind() == "class_body";
        let mut value = if class { holder.parent()? } else { holder };
        let class_name = value
            .child_by_field_name("name")
            .map(|n| self.node_text(&n));
        let has = |node: Node<'_>, token: &str| {
            let mut cursor = node.walk();
            let found = node.children(&mut cursor).any(|n| n.kind() == token);
            found
        };
        // TypeScript puts method decorators beside the method.
        let preceding = std::iter::successors(entry.prev_named_sibling(), Node::prev_named_sibling)
            .find(|n| !n.is_extra());
        if has(entry, "get")
            || has(entry, "set")
            || class
                && (!has(entry, "static")
                    || has(entry, "decorator")
                    || has(value, "decorator")
                    || preceding.is_some_and(|n| n.kind() == "decorator"))
        {
            return None;
        }
        let member = self.js_ts_entry_name(entry)?;
        let static_method = class && entry.kind() == "method_definition";
        let mut cursor = holder.walk();
        for other in holder.named_children(&mut cursor) {
            if static_method && other.kind() == "class_static_block" {
                return None;
            }
            let counts = !other.is_extra() && !other.kind().ends_with("method_signature");
            if other == entry || !counts || class && !has(other, "static") {
                continue;
            }
            let other_name = self.js_ts_entry_name(other);
            // Static fields run after the methods have been installed.
            if static_method
                && matches!(other.kind(), "field_definition" | "public_field_definition")
                && (other_name.is_none()
                    || other
                        .child_by_field_name("value")
                        .is_some_and(|initializer| {
                            self.js_ts_static_initializer_can_write(initializer, class_name)
                        }))
            {
                return None;
            }
            match other_name {
                Some(name) if name != member => {}
                None if other.end_byte() <= entry.start_byte() => {}
                _ => return None,
            }
        }
        while let Some(parent) = value.parent() {
            if is_transparent_wrapper(parent.kind()) {
                value = parent;
            } else if let Some(call) = self.js_ts_freeze_call(parent, cache) {
                value = call;
            } else {
                break;
            }
        }
        // The declaration: `const Q = <value>`, a class, or the value of `export default`.
        let mut name = value.child_by_field_name("name");
        let mut statement = value;
        if value.parent()?.kind() == "variable_declarator" {
            name = value.parent()?.child_by_field_name("name");
            statement = value.parent()?.parent()?;
            if name?.kind() != "identifier" || !has(statement, "const") {
                return None;
            }
        } else if !is_class(value.kind()) && value.parent()?.kind() != "export_statement" {
            return None;
        }
        let name = name.map(|n| self.node_text(&n));
        let outer = statement.parent()?;
        let exported = outer.kind() == "export_statement";
        if (if exported { outer.parent()? } else { outer }) != self.tree.root_node()
            || class && exported && has(outer, "decorator")
            || name.is_some_and(|name| {
                self.js_ts_module_value_written(name)
                    || self.js_ts_cjs_member_written(name, &member, cache)
            })
        {
            return None;
        }
        // A CommonJS file can write its export again; the export facts keep the first value.
        if !self.js_ts_is_module() {
            return None;
        }
        let default = exported && has(outer, "default");
        let value = if default { "default" } else { name? };
        Some(((value.to_owned(), member), exported))
    }

    fn js_ts_freeze_call<'a>(
        &'a self,
        arguments: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Node<'a>> {
        let call = arguments.parent()?;
        if call.kind() != "call_expression"
            || call.child_by_field_name("arguments") != Some(arguments)
            || arguments.named_child_count() != 1
        {
            return None;
        }
        let callee = call.child_by_field_name("function")?;
        let object = callee.child_by_field_name("object")?;
        if self.node_text(&callee) != "Object.freeze" || !self.js_ts_unshadowed_ambient(object) {
            return None;
        }
        cache
            .object_freeze_unwritten
            .get_or_insert_with(|| self.js_ts_native_unwritten(&["Object", "freeze"]))
            .then_some(call)
    }

    fn js_ts_static_initializer_can_write(
        &self,
        initializer: Node<'_>,
        name: Option<&str>,
    ) -> bool {
        let is_receiver = |n: Node<'_>| {
            n.kind() == "this" || n.kind() == "identifier" && name == Some(self.node_text(&n))
        };
        let mut pending = vec![initializer];
        while let Some(node) = pending.pop() {
            let writes_receiver = self
                .js_ts_write_target(node)
                .and_then(strip_transparent_wrappers)
                .is_some_and(is_receiver);
            let writes_member = matches!(node.kind(), "member_expression" | "subscript_expression")
                && node
                    .child_by_field_name("object")
                    .and_then(strip_transparent_wrappers)
                    .is_some_and(is_receiver)
                && self.member_is_write_target(node);
            if writes_receiver || writes_member {
                return true;
            }
            // Passing the receiver to a call or constructor can change its members.
            if is_receiver(node)
                && std::iter::successors(node.parent(), Node::parent)
                    .take_while(|n| *n != initializer)
                    .any(|n| n.kind() == "arguments")
            {
                return true;
            }
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
        false
    }

    /// The name of an entry of an object literal or a class body; none for a spread, a computed
    /// key and other names that are not plain text.
    fn js_ts_entry_name(&self, entry: Node<'_>) -> Option<String> {
        let name = ["key", "name", "property"]
            .iter()
            .find_map(|field| entry.child_by_field_name(field))
            .or_else(|| (entry.kind() == "shorthand_property_identifier").then_some(entry))?;
        definite_key(self, name)
    }
}
