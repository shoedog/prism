//! A Go parameter list declares its names, it does not read them (#1310).
//!
//! The reference search returns every line that spells a name. For a write in the body that
//! includes the lines of the signature, where the producer made a Use without width; the walks
//! went on from it to every other parameter of the line. This module only says where such a Use
//! is withheld: the producer still runs the pair through every other rule and counts it toward
//! the fallback cap.
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use tree_sitter::Node;

struct Signature<'a> {
    body: Node<'a>,
    /// Line of the first statement of the body.
    body_line: usize,
    /// Names that the signature spells only where it declares them.
    declared: BTreeSet<&'a str>,
}

/// The signature of one owner, read when first asked.
pub(super) struct GoSignatureNames<'a> {
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    signature: OnceCell<Option<Signature<'a>>>,
}

impl<'a> GoSignatureNames<'a> {
    pub(super) fn new(parsed: &'a ParsedFile, owner: Node<'a>) -> Self {
        Self {
            parsed,
            owner,
            signature: OnceCell::new(),
        }
    }

    /// True if the write of `path` at `write` is in the owner's own body and `line` belongs to
    /// the signature alone, which only declares the name. No expression of a Go signature can
    /// read a parameter, so such a line holds no read of it.
    pub(super) fn only_declares(&self, path: &AccessPath, write: usize, line: usize) -> bool {
        path.is_simple()
            && self
                .signature
                .get_or_init(|| self.read())
                .as_ref()
                .is_some_and(|signature| {
                    line < signature.body_line
                        && signature.declared.contains(path.base.as_str())
                        && in_own_body(signature.body, write)
                })
    }

    /// `None` for an owner that the rule does not judge: another language, a tree with an error
    /// or a missing node, or a body without a statement.
    fn read(&self) -> Option<Signature<'a>> {
        if self.parsed.language != Language::Go
            || !matches!(
                self.owner.kind(),
                "function_declaration" | "method_declaration"
            )
            || self.owner.has_error()
            || !enabled()
        {
            return None;
        }
        let body = self.owner.child_by_field_name("body")?;
        let mut cursor = body.walk();
        let first = body.named_children(&mut cursor).find(|c| !c.is_extra())?;
        Some(Signature {
            body,
            body_line: first.start_position().row + 1,
            declared: self.declared_only(body),
        })
    }

    /// The identifiers of the signature that are the `name` of the function, of a parameter, a
    /// receiver or a result, and stand nowhere else in it.
    fn declared_only(&self, body: Node<'a>) -> BTreeSet<&'a str> {
        let (mut declared, mut other) = (BTreeSet::new(), BTreeSet::new());
        let mut stack = vec![self.owner];
        while let Some(node) = stack.pop() {
            let mut cursor = node.walk();
            let names: Vec<_> = match node.kind() {
                "function_declaration"
                | "parameter_declaration"
                | "variadic_parameter_declaration" => {
                    node.children_by_field_name("name", &mut cursor).collect()
                }
                _ => Vec::new(),
            };
            let mut cursor = node.walk();
            for child in node.children(&mut cursor).filter(|c| c.id() != body.id()) {
                if child.kind() == "identifier" {
                    let set = if names.contains(&child) {
                        &mut declared
                    } else {
                        &mut other
                    };
                    set.insert(&self.parsed.source[child.byte_range()]);
                }
                stack.push(child);
            }
        }
        declared.difference(&other).copied().collect()
    }
}

/// True if `write` lies in `body` and in no function literal of it.
fn in_own_body(body: Node<'_>, write: usize) -> bool {
    if !(body.start_byte() < write && write < body.end_byte()) {
        return false;
    }
    let mut node = body.descendant_for_byte_range(write, write);
    while let Some(n) = node.filter(|n| n.id() != body.id()) {
        if n.kind() == "func_literal" {
            return false;
        }
        node = n.parent();
    }
    true
}

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Builds of `f` on this thread go without the rule.
#[cfg(test)]
pub(super) fn with_rule_disabled<T>(f: impl FnOnce() -> T) -> T {
    DISABLED.with(|disabled| disabled.set(true));
    let out = f();
    DISABLED.with(|disabled| disabled.set(false));
    out
}

#[cfg(test)]
fn enabled() -> bool {
    !DISABLED.with(std::cell::Cell::get)
}

#[cfg(not(test))]
fn enabled() -> bool {
    true
}
