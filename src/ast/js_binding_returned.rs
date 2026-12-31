//! Slice V: a `const` binding that takes its value from a call to a bare identifier `H` is a
//! returned-value binding when `H` is proven to be one in-repo function. This is the binder
//! half: it classifies the declarator's form (whole value, object key, array slot) and `H`'s
//! terminal; what `H` returns is the call graph's returned-value fact, read by the resolver.
//!
//! The query is separate from `js_ts_classify`: every declarator it follows is classified
//! `Alias` or `MayCall` there (an admitted React wrapper is `Callable` and never reaches this
//! query), so the outcome of every site it does not follow stays what the base gives.
use super::js_binding::{JsBinding, JsBindingCache};
use super::js_binding_alias::non_comment_child;
use super::js_return_facts::is_async_or_generator;
use super::ParsedFile;
use crate::ast::js_ts::returns::JsReturnPath;
use crate::ast::JsFollow;
use tree_sitter::Node;

impl ParsedFile {
    /// For the identifier `ident` (spelled `name`) whose binding the base classifies `Alias` or
    /// `MayCall`: the terminal of the called `H` and the part of its result `name` takes, when
    /// the declarator is a unique, unwritten `const` of form (a) `x = H(...)`, (b) a flat object
    /// pattern or (c) a flat array pattern over `H(...)`, `H` a bare identifier and the call
    /// neither `new`, optional-chained nor awaited.
    pub(crate) fn js_ts_follow_returned<'a>(
        &'a self,
        ident: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<(JsFollow, JsReturnPath)> {
        if !matches!(
            self.js_ts_site_binding(ident, name, cache),
            JsBinding::Alias | JsBinding::MayCall
        ) {
            return None;
        }
        let (scope, decl) = self.js_ts_alias_declarator(ident, name, cache)?;
        if self.js_ts_scoped_written(scope, name, cache) {
            return None;
        }
        let pattern = decl.child_by_field_name("name")?;
        let call = self.js_ts_unwrap_value(decl.child_by_field_name("value")?)?;
        let hook = self.js_ts_hook_identifier(call)?;
        let path = match pattern.kind() {
            "identifier" => JsReturnPath::Whole,
            "object_pattern" => JsReturnPath::Key(self.js_ts_object_pattern_key(pattern, name)?),
            "array_pattern" => JsReturnPath::Slot(self.js_ts_array_pattern_slot(pattern, name)?),
            _ => return None,
        };
        let hook_name = self.node_text(&hook).to_string();
        let terminal = self.js_ts_terminal_of(hook, &hook_name, cache)?;
        Some((terminal, path))
    }

    /// Whether this call names a local function that returns its first formal unchanged.
    pub(super) fn js_ts_identity_helper<'a>(
        &'a self,
        call: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<()> {
        let hook = self.js_ts_hook_identifier(call)?;
        let (binding, decl) =
            self.js_ts_site_binding_and_declaration(hook, self.node_text(&hook), cache);
        let (_, decl) = decl.filter(|_| matches!(binding, JsBinding::Callable(_)))?;
        let func = if decl.kind() == "variable_declarator" {
            self.js_ts_unwrap_value(decl.child_by_field_name("value")?)?
        } else {
            decl
        };
        if func.has_error() || is_async_or_generator(func) {
            return None;
        }
        let params = self.parameter_binding_region(&func)?;
        let first = non_comment_child(params, false).unwrap_or(params);
        let param = match first.kind() {
            "identifier" => first,
            "required_parameter" if first.child_by_field_name("value").is_none() => {
                first.child_by_field_name("pattern")?
            }
            _ => return None,
        };
        let body = func.child_by_field_name("body")?;
        let value = if body.kind() == "statement_block" {
            let ret = non_comment_child(body, false)?;
            if ret.kind() != "return_statement" || non_comment_child(body, true) != Some(ret) {
                return None;
            }
            non_comment_child(ret, false)?
        } else {
            body
        };
        let name = self.node_text(&param);
        let mut names = Vec::new();
        self.js_ts_pattern_bound_names(params, &mut names);
        (param.kind() == "identifier"
            && value.kind() == "identifier"
            && self.node_text(&value) == name
            && names.iter().filter(|n| n.as_str() == name).count() == 1
            // A later default can change the first parameter.
            && !self
                .node_text(&params)
                .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                .any(|word| word == "eval")
            && !self.js_ts_scoped_written(func, name, cache))
        .then_some(())
    }

    /// The bare identifier `H` of a plain call `H(...)`: not `new`, not a tagged template, not
    /// optional-chained (`H?.()` is an `optional_chain` child in JavaScript and a `?.` token in
    /// TypeScript).
    fn js_ts_hook_identifier<'a>(&self, call: Node<'a>) -> Option<Node<'a>> {
        if call.kind() != "call_expression"
            || call
                .child_by_field_name("arguments")
                .is_none_or(|a| a.kind() != "arguments")
        {
            return None;
        }
        let mut cursor = call.walk();
        let optional = call
            .children(&mut cursor)
            .any(|c| matches!(c.kind(), "optional_chain" | "?."));
        call.child_by_field_name("function")
            .filter(|f| f.kind() == "identifier" && !optional)
    }

    /// The slot `name` takes in a flat array pattern: every element anywhere in the pattern is a
    /// plain identifier or a hole (no rest, default or nested pattern), no name is bound twice,
    /// and exactly one element is `name`.
    pub(super) fn js_ts_array_pattern_slot(&self, pattern: Node<'_>, name: &str) -> Option<usize> {
        let mut slots = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut index = 0;
        let mut cursor = pattern.walk();
        for child in pattern.children(&mut cursor) {
            match child.kind() {
                "[" | "]" | "comment" => {}
                "," => index += 1,
                "identifier" => {
                    // Every bound name must be unique in the pattern (a repeat is an early
                    // SyntaxError, whichever name is being looked up), as for object patterns.
                    if !seen.insert(self.node_text(&child)) {
                        return None;
                    }
                    if self.node_text(&child) == name {
                        slots.push(index);
                    }
                }
                _ => return None,
            }
        }
        match slots.as_slice() {
            [slot] => Some(*slot),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "js_binding_returned_tests.rs"]
mod tests;
