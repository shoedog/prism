//! The single-site certificate of a handler (lane 6 port, S2 design K; Refs #845).
//!
//! The pilot script ranks a handler's registration sites by position (`_hp_registrations`,
//! `_hp_certificates`), and a consumer selects the first. Instead of reproducing that order, the
//! reader certifies that there is nothing to order: a module-level function has rows only when
//! the WIDEST syntactic reading of its registration sites holds exactly one site (K1), and the
//! reader's own sites are drawn from that list by filtering, so it never holds a site the list
//! lacks. Every row therefore has rank (`order`) 0. The widest reading counts:
//!
//! - (a) every decorator of the function whose expression, parentheses peeled, is a call whose
//!   callee (parentheses peeled) is an attribute named by one of the script's verbs for either
//!   library (`get post put delete patch api_route websocket route add_api_route`), whatever the
//!   receiver;
//! - (b) every call anywhere in the module, at any depth and in any statement shape, whose callee
//!   is an attribute named `add_api_route` and whose arguments spell the function's name as an
//!   identifier at any depth.
//!
//! An install is a script site only in the script's shape (K2): an expression statement directly
//! in the module body whose expression, parentheses peeled, is the call. A one-element tuple, an
//! assignment, a nested or a conditional call still counts toward (b), and is no site.
//!
//! The script positions a decorator site at the `@` token it finds at column 0 (`decorator_site`,
//! a tokenizer scan); a decorator whose `@` is not at column 0 of its line (a form feed before
//! it) makes the script take another position, so the handler has no row (K3).
use super::rows::PythonLines;
use super::syntax::{children, field, identifier, preorder, ungroup};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The verbs of the script's two libraries (`_HP_FAST_VERBS` plus `api_route`, `websocket`,
/// `route` and `add_api_route`, `_hp_route`).
const VERBS: &[&str] = &[
    "get",
    "post",
    "put",
    "delete",
    "patch",
    "api_route",
    "websocket",
    "route",
    "add_api_route",
];

/// The install methods the reader enumerates.
const INSTALLS: &[&str] = &["add_api_route"];

/// One site of the widest reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Site<'t> {
    /// A `decorator` node of the function.
    Decorator(Node<'t>),
    /// An install `call` node anywhere in the module.
    Install(Node<'t>),
}

/// Every install call of a module, keyed by each identifier its arguments spell.
pub(super) struct Installs<'t> {
    by_name: BTreeMap<String, Vec<Node<'t>>>,
}

impl<'t> Installs<'t> {
    pub fn new(file: &ParsedFile, root: Node<'t>) -> Self {
        let mut by_name: BTreeMap<String, Vec<Node<'t>>> = BTreeMap::new();
        preorder(root, |node| {
            if node.kind() == "call"
                && method(file, node).is_some_and(|m| INSTALLS.contains(&m.as_str()))
            {
                let mut names = BTreeSet::new();
                if let Some(arguments) = field(node, "arguments") {
                    preorder(arguments, |inner| {
                        if inner.kind() == "identifier" {
                            names.insert(identifier(file, inner));
                        }
                        true
                    });
                }
                for name in names {
                    by_name.entry(name).or_default().push(node);
                }
            }
            true
        });
        Self { by_name }
    }
}

/// The attribute name of a call's callee (`x.m(..)`, parentheses peeled), NFKC-normalized.
fn method(file: &ParsedFile, call: Node<'_>) -> Option<String> {
    let function = ungroup(field(call, "function")?);
    (function.kind() == "attribute")
        .then(|| field(function, "attribute"))
        .flatten()
        .map(|attribute| identifier(file, attribute))
}

/// The widest reading of the sites of the module-level function `name` with `decorators` (K1).
pub(super) fn widest<'t>(
    file: &ParsedFile,
    decorators: &[Node<'t>],
    name: &str,
    installs: &Installs<'t>,
) -> Vec<Site<'t>> {
    let mut out: Vec<Site<'t>> = (decorators.iter().copied())
        .filter(|&decorator| {
            let call = children(decorator).first().map(|&e| ungroup(e));
            call.filter(|call| call.kind() == "call")
                .and_then(|call| method(file, call))
                .is_some_and(|m| VERBS.contains(&m.as_str()))
        })
        .map(Site::Decorator)
        .collect();
    let calls = installs.by_name.get(name).into_iter().flatten();
    out.extend(calls.map(|&call| Site::Install(call)));
    out
}

/// K2: the install call is the whole expression (parentheses peeled) of an expression statement
/// directly in the module body.
pub(super) fn install_statement(call: Node<'_>) -> bool {
    let mut node = call;
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "parenthesized_expression" => node = parent,
            "expression_statement" => {
                let mut cursor = parent.walk();
                let mut parts = (parent.children(&mut cursor))
                    .filter(|child| !matches!(child.kind(), "comment" | "line_continuation"));
                let whole = parts.next().is_some_and(|only| only.id() == node.id())
                    && parts.next().is_none();
                return whole && parent.parent().is_some_and(|p| p.kind() == "module");
            }
            _ => return false,
        }
    }
    false
}

/// K3: the decorator's `@` is at column 0 of its line (the reader's lines are the tokenizer's:
/// CR, LF and CRLF breaks, a leading byte order mark skipped).
pub(super) fn column_zero(lines: &PythonLines, decorator: Node<'_>) -> bool {
    lines.position(decorator.start_byte()).1 == 0
}
