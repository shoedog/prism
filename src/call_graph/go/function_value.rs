//! The result of a call of a function value (#1257): `s.open().Run()` after
//! `type S struct{ open func() *T }`, `r.Run()` after `r, err := dial(x)` with a parameter, a local or a
//! package variable `dial`.
//!
//! Which function the value holds does not matter: every value of the type `func() *T` gives a `*T`,
//! also after another assignment. So the type is the result that the function type writes, read where
//! it is written: in the struct, the parameter, the `var`, the declaration of a named function type
//! (`type Opener func() *T`), the head of a function literal, or the declaration of the method behind a
//! method value (`get := pool.Get`). A function type is a value of the reader of `element_value.rs`
//! like a collection, so everything before the call and after it is proved there.

use super::element_value::{Reader, Value, Written};
use super::generic_type::is_type_parameter;
use super::method_result_receiver::{complete_package, files_cover_caller};
use super::receiver_results::result_list;
use crate::languages::Language;
use crate::resolution::go::settled_owner::GoSettledOwner;
use tree_sitter::Node;

/// What a callee is that names no function of a package.
pub(super) enum Called<'f> {
    /// The one declaration of a method, and its file.
    Method(&'f str, Node<'f>),
    /// A value, which has to be one of a function type.
    Value(Value),
}

impl<'r, 'f> Reader<'r, 'f> {
    /// The method or the value that `callee` is.
    pub(super) fn called(&mut self, callee: Node<'r>) -> Option<Called<'f>> {
        if callee.kind() == "selector_expression" {
            let operand = callee.child_by_field_name("operand")?;
            let name = callee.child_by_field_name("field")?;
            if operand.kind() != "identifier" || self.imported(operand, name).is_none() {
                let Value::Owner(owner) = self.path(operand, None)? else {
                    return None;
                };
                return self.method_or_field(owner, name);
            }
        }
        self.path(callee, None).map(Called::Value)
    }

    /// `x.name` for an `x` of the type `owner`: the method, which is none if a field hides it, or the
    /// field. A method that the type declares in any build hides the field of an embed, and so may one
    /// that the package declares for an alias.
    fn method_or_field(&mut self, owner: GoSettledOwner, name: Node<'_>) -> Option<Called<'f>> {
        let text = self.ctx.parsed.node_text(&name);
        if let Some((file, decl)) = self.method(&owner, text) {
            return Some(Called::Method(file, decl));
        }
        let graph = self.facts.satisfiers.graph();
        // Go rejects a field and a method of one name that stand on the same type.
        let hidden = self.written_field(&owner, text).is_none() && {
            let generic = graph.go_generic_receivers(owner.owner()).map(|of| of.1);
            let plain = graph.go_method_declarations.get(owner.owner());
            let of_alias = graph.go_alias_receivers(self.facts, owner.owner());
            let mut methods = plain.into_iter().chain(generic).chain(of_alias).flatten();
            methods.any(|method| method.method_name == text)
        };
        (!hidden).then_some(())?;
        self.field(owner, name).map(Called::Value)
    }

    /// The one declaration, and its file, of the method `name` of `owner`.
    fn method(&self, owner: &GoSettledOwner, name: &str) -> Option<(&'f str, Node<'f>)> {
        let (facts, caller) = (self.facts, self.ctx.caller_file);
        let graph = facts.satisfiers.graph();
        if graph.go_is_generic(facts, owner) {
            let (_, declared) = graph.go_generic_method(owner.owner(), name, caller)?;
            let id = &declared.function_id;
            let (file, parsed) = facts.files.get_key_value(&id.file)?;
            return Some((file.as_str(), crate::anon_owner::node_for_id(parsed, id)?));
        }
        let found = graph.go_settled_signatures(facts, caller, owner, name)?;
        let [one] = found.as_slice() else {
            return None;
        };
        Some((one.file, one.decl))
    }

    /// The last name of a path: a field, or a method that is not called there.
    pub(super) fn member(&mut self, owner: GoSettledOwner, name: Node<'_>) -> Option<Value> {
        match self.method_or_field(owner, name)? {
            Called::Value(value) => Some(value),
            Called::Method(file, decl) => {
                let (facts, caller) = (self.facts, self.ctx.caller_file);
                files_cover_caller(facts, caller, file).then_some(())?;
                let parsed = facts.files.get(file)?;
                let head = decl.child_by_field_name("parameters")?.start_byte()
                    ..decl.child_by_field_name("result")?.end_byte();
                let raw = format!("func{}", parsed.source.get(head)?);
                (!is_type_parameter(facts, parsed, decl, &raw)).then_some(())?;
                let (file, at) = (file.to_owned(), None);
                Some(Value::Function(Written { raw, file, at }))
            }
        }
    }

    /// The function type that the head of a function literal writes.
    pub(super) fn literal_function(&self, literal: Node<'_>) -> Option<Value> {
        let head = literal.start_byte()..literal.child_by_field_name("result")?.end_byte();
        Some(Value::Function(Written {
            raw: self.ctx.parsed.source.get(head)?.to_owned(),
            file: self.ctx.caller_file.to_owned(),
            at: (!self.at_package_level()).then_some(literal.start_byte()),
        }))
    }

    /// The result at `slot` (position, number of results) of a call of `value`.
    pub(super) fn function_result(&mut self, value: Value, slot: (usize, usize)) -> Option<Value> {
        let value = match value {
            Value::Owner(owner) => self.behind_name(owner)?,
            value => value,
        };
        let Value::Function(Written { raw, file, at }) = value else {
            return None;
        };
        (self.whole && complete_package(self.facts, &file)).then_some(())?;
        let results = function_results(&raw);
        (results.len() == slot.1).then_some(())?;
        self.note_file(&file);
        self.beyond_fields = true;
        self.function_value = true;
        self.written_in_whole_package(&results[slot.0], &file, at)
    }
}

/// Whether the type `raw` is `func(..)..`.
pub(super) fn is_function_type(raw: &str) -> bool {
    raw.strip_prefix("func")
        .is_some_and(|rest| rest.trim_start().starts_with('('))
}

/// The types of the results of the function type `raw`, by the Go grammar; none if it cannot be read.
pub(super) fn function_results(raw: &str) -> Vec<String> {
    let source = format!("package p\nvar _ {raw}\n");
    let results = || {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&Language::Go.tree_sitter_language())
            .ok()?;
        let tree = parser.parse(&source, None)?;
        let root = tree.root_node();
        (!root.has_error() && root.named_child_count() == 2).then_some(())?;
        let ty = root
            .named_child(1)?
            .named_child(0)?
            .child_by_field_name("type")?;
        (ty.kind() == "function_type").then_some(())?;
        let results = result_list(ty.child_by_field_name("result")?);
        let text = |ty: &Node<'_>| source[ty.byte_range()].to_owned();
        Some(results.iter().map(text).collect())
    };
    results().unwrap_or_default()
}
