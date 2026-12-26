//! Rule R, slice R1 (#1090): a positive certificate for REMOVING a named JS/TS/TSX pair.
//!
//! R is a source-level model: a pair `D -> (N, line L)` is dropped when the source text of L holds
//! no lexical read of N. It runs at pair admission, after rule D's `keep_def` and before
//! `Emission`, so U, S, O and D see the base's pairs and keep their counters, and every Def and
//! Use node (real span or anchor) is already the base's: only the edge goes. A dropped pair is
//! still counted toward the fallback pair cap (`Emission::admit`), and its emission closure still
//! runs, so relocation records are the base's.
//!
//! Inventory: one walk of the owner's whole subtree records every leaf whose kind the write
//! census marks NAME (`js_write_census/data/leaves.tsv`: identifiers, shorthands, property and
//! private names, labels, type identifiers, `undefined`), keyed by (spelling, line).
//!
//! A pair is dropped only when all of these hold (otherwise R abstains and the pair keeps):
//! * the owner is a named, non-synthetic JS-family owner and `js_prune::owner_enabled` holds (no
//!   parse error, direct eval, mapped `arguments`, `with`, or escaped identifier spelling);
//! * the base is not `this` or `super`, and N is not `React` (the default classic-runtime JSX
//!   factory root) in a file that holds JSX; in a file that holds JSX and has a comment holding
//!   `@jsx` (ASCII case-insensitive, so every `@jsx`/`@jsxFrag` pragma spelling) or an
//!   identifier spelled `React` (a possible factory binding), R abstains for every pair;
//! * L has an inventoried occurrence of N, none of them inside a nested callable or a class
//!   field (R4 decides those lines), and no member expression starting on L has receiver N (the
//!   producer keys a multi-line member read to the line of its first byte);
//! * every occurrence of N on L has a non-read role (`role`).
//!
//! R1's non-read roles: property name, object key, method or field name, private name, label,
//! JSX attribute name, the remote name of an aliased import (`mx` in `import { mx as mw }`; the
//! local `mw` is a read), the exported name of an export specifier, either name of a re-export;
//! a `variable_declarator` name and the left side of a plain `=` whose assignment is the whole
//! expression statement (wrappers may wrap the target, `(x) = 1;`, not the assignment, so
//! `(x = 1);` keeps; the writes rule U itself proves); any position under an erased TypeScript type
//! boundary (`ERASED`, plus the `as`/`satisfies` type operand). Anything else is a read; the list
//! is closed and fails open. Decorator metadata (legacy `emitDecoratorMetadata`) can turn a
//! signature annotation into a value read, so an annotation outside the body of a decorated class
//! member, of a member with a decorated parameter, of either accessor of a pair when one is
//! decorated, or of the constructor of a decorated class, is a read. A JSX factory named only in
//! build configuration is out of model.
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// Erased TypeScript subtrees beyond `Language::is_erased_type_boundary` (which covers type
/// queries, annotations, arguments, parameters, aliases and the `as`/`satisfies` type operand).
const ERASED: [&str; 12] = [
    "opting_type_annotation",
    "omitting_type_annotation",
    "adding_type_annotation",
    "asserts_annotation",
    "type_predicate_annotation",
    "interface_declaration",
    "implements_clause",
    "ambient_declaration",
    "function_signature",
    "method_signature",
    "abstract_method_signature",
    "index_signature",
];

/// Wrappers a plain `=` target may sit in: parentheses and erased TS wrappers.
const TARGET_WRAPPERS: [&str; 5] = [
    "parenthesized_expression",
    "non_null_expression",
    "as_expression",
    "satisfies_expression",
    "type_assertion",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    NotReference,
    Declaration,
    WriteOnly,
    Erased,
    Read,
}

/// The default classic-runtime factory root.
const DEFAULT_FACTORY: &str = "React";

/// Per-file facts. In a file that holds JSX, R abstains for the whole file when a comment holds
/// `@jsx` (ASCII case-insensitive, whatever follows: `@JSX`, `@jsxFrag`, `@jsxfrag ..`) or the
/// default factory root occurs as an identifier (a possible binding of the factory); otherwise it
/// abstains for the default factory name only. A file without JSX has no factory read.
#[derive(Default)]
pub(super) struct FileFacts {
    abstain: bool,
    factories: BTreeSet<String>,
}

impl FileFacts {
    fn of(parsed: &ParsedFile) -> Self {
        let (mut jsx, mut pragma, mut factory_name) = (false, false, false);
        let mut stack = vec![parsed.tree.root_node()];
        while let Some(node) = stack.pop() {
            let kind = node.kind();
            if matches!(
                kind,
                "jsx_element" | "jsx_self_closing_element" | "jsx_fragment"
            ) {
                jsx = true;
            } else if kind.ends_with("comment") {
                pragma |= pragma_comment(parsed.node_text(&node));
            } else if node.child_count() == 0
                && !matches!(
                    kind,
                    "property_identifier" | "private_property_identifier" | "statement_identifier"
                )
                && kind.ends_with("identifier")
                && parsed.node_text(&node) == DEFAULT_FACTORY
            {
                factory_name = true;
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        if !jsx {
            return Self::default();
        }
        Self {
            abstain: pragma || factory_name,
            factories: BTreeSet::from([DEFAULT_FACTORY.to_owned()]),
        }
    }

    fn abstains_for(&self, name: &str) -> bool {
        self.abstain || self.factories.contains(name)
    }
}

/// A comment that holds `@jsx` under ASCII case folding. Any comment with that text may be a
/// factory pragma (`@jsx`, `@jsxFrag`, any case, any separator and root spelling), so it is not
/// parsed: the file abstains.
fn pragma_comment(text: &str) -> bool {
    text.as_bytes()
        .windows(4)
        .any(|w| w[0] == b'@' && w[1..].eq_ignore_ascii_case(b"jsx"))
}

struct Inventory<'a> {
    /// (spelling, line) -> every NAME leaf of the owner's subtree.
    names: BTreeMap<(String, usize), Vec<Node<'a>>>,
    /// Nested callables and class fields (byte ranges), the owner excluded.
    nested: Vec<(usize, usize)>,
    /// line -> receiver spellings of member expressions starting on that line.
    receivers: BTreeMap<usize, BTreeSet<String>>,
}

pub(super) struct JsRoles<'a> {
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    active: bool,
    file: &'a OnceCell<FileFacts>,
    enabled: OnceCell<bool>,
    inventory: OnceCell<Inventory<'a>>,
    cache: RefCell<BTreeMap<(String, usize), bool>>,
}

impl<'a> JsRoles<'a> {
    pub(super) fn new(
        parsed: &'a ParsedFile,
        owner: Node<'a>,
        synthetic: bool,
        file: &'a OnceCell<FileFacts>,
    ) -> Self {
        Self {
            parsed,
            owner,
            active: parsed.language.is_js_family() && !synthetic && !disabled(),
            file,
            enabled: OnceCell::new(),
            inventory: OnceCell::new(),
            cache: RefCell::new(BTreeMap::new()),
        }
    }

    /// Whether the pair `D -> (path, line)` is emitted. Only `false` is a certificate.
    pub(super) fn keep(&self, path: &AccessPath, line: usize) -> bool {
        if !self.active || matches!(path.base.as_str(), "this" | "super") {
            return true;
        }
        let key = (path.base.clone(), line);
        if let Some(keep) = self.cache.borrow().get(&key) {
            return *keep;
        }
        let keep = self.decide(&path.base, line);
        self.cache.borrow_mut().insert(key, keep);
        keep
    }

    fn decide(&self, name: &str, line: usize) -> bool {
        if !*self
            .enabled
            .get_or_init(|| super::js_prune::owner_enabled(self.parsed, self.owner))
        {
            return true;
        }
        if self
            .file
            .get_or_init(|| FileFacts::of(self.parsed))
            .abstains_for(name)
        {
            return true;
        }
        let inventory = self.inventory.get_or_init(|| self.build());
        let Some(occurrences) = inventory.names.get(&(name.to_owned(), line)) else {
            return true;
        };
        if occurrences.iter().any(|n| {
            inventory
                .nested
                .iter()
                .any(|(s, e)| *s <= n.start_byte() && n.start_byte() < *e)
        }) {
            return true;
        }
        if inventory
            .receivers
            .get(&line)
            .is_some_and(|names| names.contains(name))
        {
            return true;
        }
        occurrences
            .iter()
            .any(|n| role(self.parsed, *n, self.owner) == Role::Read)
    }

    fn build(&self) -> Inventory<'a> {
        let tables = crate::js_write_census::tables::Tables::shared();
        let mut boundaries = self.parsed.language.callable_boundary_node_types();
        boundaries.extend(super::js_prune::EXTRA_BOUNDARIES);
        let mut inventory = Inventory {
            names: BTreeMap::new(),
            nested: Vec::new(),
            receivers: BTreeMap::new(),
        };
        let mut stack = vec![self.owner];
        while let Some(node) = stack.pop() {
            let kind = node.kind();
            if node.id() != self.owner.id() && boundaries.contains(&kind) {
                inventory.nested.push((node.start_byte(), node.end_byte()));
            }
            let line = node.start_position().row + 1;
            if node.child_count() == 0 && tables.is_name_token(kind) {
                inventory
                    .names
                    .entry((self.parsed.node_text(&node).to_owned(), line))
                    .or_default()
                    .push(node);
            }
            if kind == "member_expression" {
                let entry = inventory.receivers.entry(line).or_default();
                entry.insert(AccessPath::from_expr(self.parsed.node_text(&node)).base);
                if let Some(root) = receiver_root(node) {
                    entry.insert(self.parsed.node_text(&root).to_owned());
                }
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        inventory
    }
}

/// The innermost receiver of a member chain, through parentheses and erased TS wrappers.
fn receiver_root(member: Node<'_>) -> Option<Node<'_>> {
    let mut node = member.child_by_field_name("object")?;
    loop {
        node = match node.kind() {
            "member_expression" | "subscript_expression" => node.child_by_field_name("object")?,
            k if TARGET_WRAPPERS.contains(&k) => value_operand(node)?,
            _ => return Some(node),
        };
    }
}

/// The value operand of a wrapper: the named child before an `as`/`satisfies` token, the
/// expression of a `<T>x` assertion, the only expression of parentheses or `!`.
fn value_operand(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).collect();
    let stop = children
        .iter()
        .find(|c| matches!(c.kind(), "as" | "satisfies"))
        .map_or(node.end_byte(), |t| t.start_byte());
    children.into_iter().find(|c| {
        c.is_named() && !c.is_extra() && c.end_byte() <= stop && c.kind() != "type_arguments"
    })
}

/// The role of one inventoried NAME leaf inside `owner` (closed list; anything else is a read).
pub(super) fn role(parsed: &ParsedFile, node: Node<'_>, owner: Node<'_>) -> Role {
    if matches!(
        node.kind(),
        "property_identifier" | "private_property_identifier" | "statement_identifier"
    ) {
        return Role::NotReference;
    }
    if erased(parsed, node, owner) {
        return Role::Erased;
    }
    let Some(parent) = node.parent() else {
        return Role::Read;
    };
    let is = |field: &str| parent.child_by_field_name(field) == Some(node);
    match parent.kind() {
        // `import { a as b }`: `a` names the remote export.
        "import_specifier" if is("name") && parent.child_by_field_name("alias").is_some() => {
            Role::NotReference
        }
        // `export { a as b }`: `b` is an export name; with `from "m"` both name the remote module.
        "export_specifier" => {
            let reexport = parent
                .parent()
                .and_then(|clause| clause.parent())
                .is_some_and(|stmt| stmt.child_by_field_name("source").is_some());
            if reexport || is("alias") {
                Role::NotReference
            } else {
                Role::Read
            }
        }
        // `<a xlink:href="..">`: a namespaced attribute name.
        "jsx_namespace_name" if parent.parent().is_some_and(|p| p.kind() == "jsx_attribute") => {
            Role::NotReference
        }
        "variable_declarator" if is("name") => Role::Declaration,
        _ if statement_target(node) => Role::WriteOnly,
        _ => Role::Read,
    }
}

/// The left side of a plain `=` that is a whole expression statement, through wrappers.
fn statement_target(node: Node<'_>) -> bool {
    let mut child = node;
    while let Some(parent) = child.parent() {
        match parent.kind() {
            k if TARGET_WRAPPERS.contains(&k) => {
                if value_operand(parent) != Some(child) {
                    return false;
                }
            }
            "assignment_expression" => {
                return parent.child_by_field_name("left") == Some(child)
                    && parent
                        .parent()
                        .is_some_and(|s| s.kind() == "expression_statement");
            }
            _ => return false,
        }
        child = parent;
    }
    false
}

/// Whether the NAME leaf stands for a value: no property, label or erased type position.
pub(crate) fn is_reference(parsed: &ParsedFile, node: Node<'_>, owner: Node<'_>) -> bool {
    !matches!(role(parsed, node, owner), Role::NotReference | Role::Erased)
}

/// Under an erased type boundary below `owner`, and not a decorator-metadata annotation.
fn erased(parsed: &ParsedFile, node: Node<'_>, owner: Node<'_>) -> bool {
    let mut current = node;
    while current.id() != owner.id() {
        if parsed.language.is_erased_type_boundary(current) || ERASED.contains(&current.kind()) {
            return !metadata_annotation(parsed, node, owner);
        }
        let Some(parent) = current.parent() else {
            return false;
        };
        current = parent;
    }
    false
}

/// A type position outside the body of a class member whose annotations legacy decorator
/// metadata emits as values.
fn metadata_annotation(parsed: &ParsedFile, node: Node<'_>, owner: Node<'_>) -> bool {
    let mut current = node;
    let member = loop {
        let Some(parent) = current.parent() else {
            return false;
        };
        if parent.kind() == "class_body" {
            break current;
        }
        if current.id() == owner.id() {
            return false;
        }
        current = parent;
    };
    if member
        .child_by_field_name("body")
        .is_some_and(|b| b.start_byte() <= node.start_byte() && node.end_byte() <= b.end_byte())
    {
        return false;
    }
    if decorated(member) || has_decorated_parameter(member) {
        return true;
    }
    let body = member.parent().expect("class_body parent");
    if let Some(accessor) = accessor_key(parsed, member) {
        let mut cursor = body.walk();
        let partner_decorated = body.named_children(&mut cursor).any(|m| {
            m.id() != member.id()
                && accessor_key(parsed, m).as_ref() == Some(&accessor)
                && decorated(m)
        });
        if partner_decorated {
            return true;
        }
    }
    let constructor = member.kind() == "method_definition"
        && member
            .child_by_field_name("name")
            .is_some_and(|n| parsed.node_text(&n) == "constructor");
    constructor
        && body.parent().is_some_and(|class| {
            decorated(class)
                || class
                    .parent()
                    .is_some_and(|p| p.kind() == "export_statement" && decorated(p))
        })
}

/// A member or class with a decorator child, or decorators immediately before it in a class body.
fn decorated(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    if node.children(&mut cursor).any(|c| c.kind() == "decorator") {
        return true;
    }
    let mut previous = node.prev_named_sibling();
    while let Some(p) = previous {
        match p.kind() {
            "decorator" => return true,
            "comment" => previous = p.prev_named_sibling(),
            _ => return false,
        }
    }
    false
}

fn has_decorated_parameter(member: Node<'_>) -> bool {
    let Some(params) = member.child_by_field_name("parameters") else {
        return false;
    };
    let mut cursor = params.walk();
    let found = params.named_children(&mut cursor).any(|p| {
        let mut c = p.walk();
        let decorated = p.children(&mut c).any(|d| d.kind() == "decorator");
        decorated
    });
    found
}

/// `(static, name)` of a getter or setter.
fn accessor_key(parsed: &ParsedFile, member: Node<'_>) -> Option<(bool, String)> {
    if member.kind() != "method_definition" {
        return None;
    }
    let mut cursor = member.walk();
    let children: Vec<_> = member.children(&mut cursor).collect();
    if !children.iter().any(|c| matches!(c.kind(), "get" | "set")) {
        return None;
    }
    let is_static = children.iter().any(|c| c.kind() == "static");
    let name = member.child_by_field_name("name")?;
    Some((is_static, parsed.node_text(&name).to_owned()))
}

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn disabled() -> bool {
    #[cfg(test)]
    return DISABLED.with(|d| d.get());
    #[cfg(not(test))]
    false
}

/// Test seam: run `f` with rule R off (the base behaviour), restoring the previous state.
#[cfg(test)]
pub(super) fn without_rule<T>(f: impl FnOnce() -> T) -> T {
    let previous = DISABLED.with(|d| d.replace(true));
    let out = f();
    DISABLED.with(|d| d.set(previous));
    out
}
