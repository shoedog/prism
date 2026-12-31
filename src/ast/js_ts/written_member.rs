//! `export const Q = { m() {} }`, `export class C { static m() {} }`: the function that the
//! source writes as member `m` of a module-level value.
//!
//! One writer only: the member is written once, nothing after it in the literal can replace it
//! (a spread, a computed key), and the file does not write `Q.m`, any `Q[..]`, or `Q` itself.
//! Not looked for: a write from another file or through another name of the object
//! (`this.m = ..`, `r = Q`), a `Proxy`, and a decorator that returns another function.
use super::props_keys::{definite_key, is_transparent_wrapper};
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
        let has = |node: Node<'_>, token: &str| {
            let mut cursor = node.walk();
            let found = node.children(&mut cursor).any(|n| n.kind() == token);
            found
        };
        if has(entry, "get") || has(entry, "set") || class && !has(entry, "static") {
            return None;
        }
        let member = self.js_ts_entry_name(entry)?;
        let mut cursor = holder.walk();
        for other in holder.named_children(&mut cursor) {
            let counts = !other.is_extra() && !other.kind().ends_with("method_signature");
            if other == entry || !counts || class && !has(other, "static") {
                continue;
            }
            match self.js_ts_entry_name(other) {
                Some(name) if name != member => {}
                None if other.end_byte() <= entry.start_byte() => {}
                _ => return None,
            }
        }
        let mut value = if class { holder.parent()? } else { holder };
        while let Some(parent) = value.parent() {
            let frozen = parent.kind() == "arguments"
                && parent.named_child_count() == 1
                && parent
                    .prev_named_sibling()
                    .is_some_and(|callee| self.node_text(&callee) == "Object.freeze");
            if !frozen && !is_transparent_wrapper(parent.kind()) {
                break;
            }
            value = if frozen { parent.parent()? } else { parent };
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
