use super::{Binding, FileScopes, Imported, Scope, ScopeId};
use crate::ast::ParsedFile;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use tree_sitter::Node;

pub(super) fn file(path: &str, parsed: &ParsedFile) -> Option<FileScopes> {
    let src = parsed.source.as_bytes();
    let root = parsed.tree.root_node();
    // Python NFKC-normalizes identifiers while the extractor compares raw spelling.
    if !src.is_ascii() && has_unstable_identifier(&root, src) {
        return None;
    }
    let mut walk = Walk {
        path,
        parsed,
        src,
        facts: FileScopes {
            non_ascii_identifiers: !src.is_ascii() && has_identifier(&root, src, str::is_ascii),
            ..FileScopes::default()
        },
        class_nonlocals: Vec::new(),
    };
    walk.visit(root, Context::default());
    withdraw_written_definitions(&mut walk.facts, &walk.class_nonlocals);
    (!walk.facts.scopes.is_empty()).then_some(walk.facts)
}

#[derive(Clone, Copy, Default)]
struct Context {
    scope: Option<ScopeId>,
    // The enclosing function survives a class body for use by methods.
    function: Option<ScopeId>,
    // Comprehensions inherit the surrounding function or lambda's walrus scope.
    walrus: Option<ScopeId>,
    in_class: bool,
}

struct Walk<'a> {
    path: &'a str,
    parsed: &'a ParsedFile,
    src: &'a [u8],
    facts: FileScopes,
    // `nonlocal` names declared directly in a class suite, with the function around the class.
    class_nonlocals: Vec<(Option<ScopeId>, String)>,
}

impl Walk<'_> {
    fn new_scope(&mut self, parent: Option<ScopeId>, in_class: bool) -> ScopeId {
        let id = self.facts.scopes.len();
        self.facts.scopes.push(Scope {
            parent,
            in_class,
            bindings: BTreeMap::new(),
        });
        id
    }

    fn boundary(&mut self, at: usize, scope: Option<ScopeId>) {
        let positions = &mut self.facts.positions;
        if let Some(&(last, _)) = positions.last() {
            debug_assert!(last <= at);
            // An enclosing region can end at the same byte as its final child.
            if last == at {
                positions.pop();
            }
        }
        if positions.last().and_then(|&(_, previous)| previous) != scope {
            positions.push((at, scope));
        }
    }

    fn region(&mut self, node: Node<'_>, own: Context, outer: Context) {
        self.boundary(node.start_byte(), own.scope);
        self.visit(node, own);
        self.boundary(node.end_byte(), outer.scope);
    }

    fn walk(&mut self, node: Node<'_>, ctx: Context) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child, ctx);
        }
    }

    fn visit(&mut self, node: Node<'_>, ctx: Context) {
        match node.kind() {
            "function_definition" | "class_definition" => self.definition(node, ctx),
            "lambda" if ctx.scope.is_some() => self.lambda(node, ctx),
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
                if ctx.scope.is_some() =>
            {
                self.comprehension(node, ctx)
            }
            _ => {
                if let Some(scope) = ctx.scope {
                    self.record_statement(node, scope, ctx.walrus);
                } else if ctx.in_class && node.kind() == "nonlocal_statement" {
                    let mut cursor = node.walk();
                    for name in node
                        .named_children(&mut cursor)
                        .filter(|n| n.kind() == "identifier")
                    {
                        self.class_nonlocals
                            .push((ctx.function, text(&name, self.src)));
                    }
                }
                self.walk(node, ctx);
            }
        }
    }

    fn definition(&mut self, node: Node<'_>, ctx: Context) {
        let is_class = node.kind() == "class_definition";
        if let Some(scope) = ctx.scope {
            if let Some(name) = node.child_by_field_name("name") {
                let binding = if is_class {
                    // A decorator or a class keyword (`metaclass=`) can make the statement bind
                    // anything, a function included: only a plain class certifies "builds a class".
                    if plain_class(node) {
                        Binding::Class
                    } else {
                        Binding::Keep
                    }
                } else {
                    let owner = node
                        .parent()
                        .filter(|p| p.kind() == "decorated_definition")
                        .unwrap_or(node);
                    crate::anon_owner::emitted_identity(self.parsed, &owner, self.path)
                        .map_or(Binding::Keep, Binding::Def)
                };
                self.facts.scopes[scope].bind(text(&name, self.src), binding);
            }
        }
        let Some(body) = node.child_by_field_name("body") else {
            self.walk(node, ctx);
            return;
        };
        let own = if is_class {
            Context {
                scope: None,
                walrus: None,
                in_class: true,
                ..ctx
            }
        } else {
            let id = self.new_scope(ctx.function, ctx.in_class);
            self.record_parameters(node, id);
            Context {
                scope: Some(id),
                function: Some(id),
                walrus: Some(id),
                ..ctx
            }
        };
        self.visit_body(node, body, own, ctx);
    }

    fn lambda(&mut self, node: Node<'_>, ctx: Context) {
        let Some(body) = node.child_by_field_name("body") else {
            self.walk(node, ctx);
            return;
        };
        let id = self.new_scope(ctx.scope, ctx.in_class);
        self.record_parameters(node, id);
        let own = Context {
            scope: Some(id),
            walrus: Some(id),
            ..ctx
        };
        self.visit_body(node, body, own, ctx);
    }

    fn record_parameters(&mut self, node: Node<'_>, id: ScopeId) {
        if let Some(params) = node.child_by_field_name("parameters") {
            let scope = &mut self.facts.scopes[id];
            parameters(&params, self.src, &mut |name| {
                scope.bind(name, Binding::Local)
            });
        }
    }

    fn visit_body(&mut self, node: Node<'_>, body: Node<'_>, own: Context, outer: Context) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child == body {
                self.region(child, own, outer);
            } else {
                self.visit(child, outer);
            }
        }
    }

    fn comprehension(&mut self, node: Node<'_>, outer: Context) {
        let id = self.new_scope(outer.scope, outer.in_class);
        let own = Context {
            scope: Some(id),
            ..outer
        };
        let mut cursor = node.walk();
        let mut clauses = node
            .named_children(&mut cursor)
            .filter(|n| n.kind() == "for_in_clause");
        let first = clauses.next();
        for clause in first.into_iter().chain(clauses) {
            if let Some(target) = clause.child_by_field_name("left") {
                let scope = &mut self.facts.scopes[id];
                targets(&target, self.src, &mut |name| {
                    scope.bind(name, Binding::Local)
                });
            }
        }
        self.boundary(node.start_byte(), own.scope);
        for child in node.named_children(&mut cursor) {
            if Some(child) == first {
                // Only the first iterable sees the surrounding scope. The element, all
                // targets and all later clauses see the comprehension's bindings.
                let mut parts = child.walk();
                for (idx, part) in child.children(&mut parts).enumerate() {
                    if child.field_name_for_child(idx as u32) == Some("right") {
                        self.region(part, outer, own);
                    } else if part.is_named() {
                        self.visit(part, own);
                    }
                }
            } else {
                self.visit(child, own);
            }
        }
        self.boundary(node.end_byte(), outer.scope);
    }

    fn record_statement(&mut self, node: Node<'_>, id: ScopeId, walrus: Option<ScopeId>) {
        let src = self.src;
        let scope = &mut self.facts.scopes[id];
        match node.kind() {
            "assignment" | "augmented_assignment" | "for_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    targets(&left, src, &mut |name| scope.bind(name, Binding::Local));
                }
            }
            "named_expression" => {
                if let (Some(walrus), Some(name)) = (walrus, node.child_by_field_name("name")) {
                    let scope = &mut self.facts.scopes[walrus];
                    targets(&name, src, &mut |name| scope.bind(name, Binding::Local));
                }
            }
            "as_pattern" | "except_clause" | "except_group_clause" => {
                if let Some(alias) = node.child_by_field_name("alias") {
                    targets(&alias, src, &mut |name| scope.bind(name, Binding::Local));
                } else if node.kind() == "except_group_clause" {
                    // The except* grammar can expose the alias without a field name.
                    let mut cursor = node.walk();
                    for alias in node.named_children(&mut cursor).filter(|child| {
                        child.prev_sibling().is_some_and(|prev| prev.kind() == "as")
                    }) {
                        targets(&alias, src, &mut |name| scope.bind(name, Binding::Local));
                    }
                }
            }
            "case_pattern" if node.parent().is_some_and(|p| p.kind() == "case_clause") => {
                captures(&node, src, &mut |name| scope.bind(name, Binding::Local));
            }
            "global_statement" | "nonlocal_statement" => {
                let mut cursor = node.walk();
                for name in node
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() == "identifier")
                {
                    let binding = if node.kind() == "global_statement" {
                        Binding::Global
                    } else {
                        Binding::Nonlocal
                    };
                    scope.bindings.insert(text(&name, src), binding);
                }
            }
            "import_statement" | "import_from_statement" => {
                imports(&node, src, &mut |name, imported| {
                    scope.bind(name, Binding::Import(vec![imported]))
                });
            }
            "delete_statement" => {
                let mut cursor = node.walk();
                for target in node.named_children(&mut cursor) {
                    targets(&target, src, &mut |name| scope.bind(name, Binding::Keep));
                }
            }
            "type_alias_statement" => {
                let name = node
                    .child_by_field_name("left")
                    .and_then(|left| left.named_child(0))
                    .and_then(|name| match name.kind() {
                        "generic_type" => name.named_child(0),
                        _ => Some(name),
                    });
                if let Some(name) = name {
                    targets(&name, src, &mut |name| scope.bind(name, Binding::Keep));
                }
            }
            _ => {}
        }
    }
}

impl Scope {
    fn bind(&mut self, name: String, binding: Binding) {
        match self.bindings.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(binding);
            }
            Entry::Occupied(mut entry) => {
                if let (Binding::Import(names), Binding::Import(more)) = (entry.get_mut(), &binding)
                {
                    names.extend(more.iter().cloned());
                    return;
                }
                let next = match (entry.get(), &binding) {
                    (Binding::Keep | Binding::Global | Binding::NonlocalKeep, _)
                    | (Binding::Local, Binding::Local)
                    | (Binding::NonlocalWrite, Binding::Local) => return,
                    // `nonlocal n` then a plain write defers, and marks the cell as stored to.
                    (Binding::Nonlocal, Binding::Local) => Binding::NonlocalWrite,
                    // A def, class, import or del under `nonlocal` rebinds the enclosing cell.
                    (Binding::Nonlocal | Binding::NonlocalWrite, _) => Binding::NonlocalKeep,
                    _ => Binding::Keep,
                };
                entry.insert(next);
            }
        }
    }
}

/// A `nonlocal n` in a descendant (a function, or a class suite inside a function) can store into
/// the enclosing function's `n`, so that scope's single `def` or `class` of `n` no longer proves
/// what a call of `n` means: it keeps the route.
fn withdraw_written_definitions(
    facts: &mut FileScopes,
    class_nonlocals: &[(Option<ScopeId>, String)],
) {
    let mut withdraw = Vec::new();
    for scope in &facts.scopes {
        for (name, binding) in &scope.bindings {
            if matches!(binding, Binding::NonlocalWrite | Binding::NonlocalKeep) {
                find_cell(facts, scope.parent, name, &mut withdraw);
            }
        }
    }
    for (function, name) in class_nonlocals {
        find_cell(facts, *function, name, &mut withdraw);
    }
    for (scope, name) in withdraw {
        facts.scopes[scope].bindings.insert(name, Binding::Keep);
    }
}

/// The scope owning the cell of `name`, looked up from `start` outwards: a def or class there is
/// queued for withdrawal.
fn find_cell(
    facts: &FileScopes,
    start: Option<ScopeId>,
    name: &str,
    out: &mut Vec<(ScopeId, String)>,
) {
    let mut up = start;
    while let Some(id) = up {
        match facts.scopes[id].bindings.get(name) {
            Some(Binding::Nonlocal | Binding::NonlocalWrite) | None => up = facts.scopes[id].parent,
            Some(Binding::Def(_) | Binding::Class | Binding::Import(_)) => {
                out.push((id, name.to_string()));
                return;
            }
            Some(_) => return,
        }
    }
}

/// Python compares identifiers after NFKC. ASCII and the letters of Latin-1 from U+00C0 on are
/// their own NFKC form, so such a name is compared as written; any other one is not read.
pub(in crate::resolution::python) fn stable_identifier(name: &str) -> bool {
    name.chars()
        .all(|c| c.is_ascii() || ('\u{c0}'..='\u{ff}').contains(&c))
}

pub(in crate::resolution::python) fn has_unstable_identifier(n: &Node<'_>, src: &[u8]) -> bool {
    has_identifier(n, src, stable_identifier)
}

fn has_identifier(n: &Node<'_>, src: &[u8], accepted: fn(&str) -> bool) -> bool {
    if n.kind() == "identifier" && !accepted(n.utf8_text(src).unwrap_or("\u{fffd}")) {
        return true;
    }
    let mut cursor = n.walk();
    let found = n
        .named_children(&mut cursor)
        .any(|c| has_identifier(&c, src, accepted));
    found
}

/// Comprehensions and lambda defaults keep the surrounding walrus scope.
pub(in crate::resolution::python) fn binds_walrus(node: Node<'_>, src: &[u8], name: &str) -> bool {
    if node.kind() == "named_expression"
        && node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(src).ok())
            == Some(name)
    {
        return true;
    }
    let nested_body = (node.kind() == "lambda")
        .then(|| node.child_by_field_name("body"))
        .flatten();
    let mut cursor = node.walk();
    let binds = node
        .named_children(&mut cursor)
        .any(|child| Some(child) != nested_body && binds_walrus(child, src, name));
    binds
}

fn text(n: &Node<'_>, src: &[u8]) -> String {
    n.utf8_text(src).unwrap_or_default().to_string()
}

/// Names a pattern, tuple, list or starred target binds (never an attribute or subscript).
pub(in crate::resolution::python) fn targets(
    n: &Node<'_>,
    src: &[u8],
    out: &mut impl FnMut(String),
) {
    match n.kind() {
        "identifier" => {
            out(text(n, src));
        }
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "splat_pattern"
        | "dictionary_splat_pattern"
        | "as_pattern_target"
        | "tuple"
        | "list"
        | "list_splat"
        | "expression_list"
        | "parenthesized_expression" => {
            let mut cursor = n.walk();
            for c in n.named_children(&mut cursor) {
                targets(&c, src, out);
            }
        }
        _ => {}
    }
}

pub(in crate::resolution::python) fn parameters(
    params: &Node<'_>,
    src: &[u8],
    out: &mut impl FnMut(String),
) {
    let mut cursor = params.walk();
    for p in params.named_children(&mut cursor) {
        match p.kind() {
            "default_parameter" | "typed_default_parameter" => {
                if let Some(name) = p.child_by_field_name("name") {
                    targets(&name, src, out);
                }
            }
            // `name: type`: the first child is the name, the rest is the annotation.
            "typed_parameter" => {
                if let Some(first) = p.named_child(0) {
                    targets(&first, src, out);
                }
            }
            _ => targets(&p, src, out),
        }
    }
}

/// Capture names of a `case` pattern: a lone name is a capture, a dotted name a value,
/// the class of a class pattern a reference.
pub(in crate::resolution::python) fn captures(
    n: &Node<'_>,
    src: &[u8],
    out: &mut impl FnMut(String),
) {
    match n.kind() {
        "dotted_name" => {
            if n.named_child_count() == 1 {
                out(text(n, src));
            }
        }
        "splat_pattern" => targets(n, src, out),
        "as_pattern" => {
            let mut cursor = n.walk();
            for c in n.named_children(&mut cursor) {
                if c.kind() == "case_pattern" {
                    captures(&c, src, out);
                }
            }
            // The alias is a bare identifier here, not an `as_pattern_target`.
            if let Some(alias) = n.child_by_field_name("alias").or_else(|| {
                n.named_child(n.named_child_count().saturating_sub(1))
                    .filter(|c| c.kind() == "identifier")
            }) {
                targets(&alias, src, out);
            }
        }
        "class_pattern" => {
            let mut cursor = n.walk();
            for (i, c) in n.named_children(&mut cursor).enumerate() {
                if i > 0 || c.kind() != "dotted_name" {
                    captures(&c, src, out);
                }
            }
        }
        "keyword_pattern" => {
            let mut cursor = n.walk();
            for (i, c) in n.named_children(&mut cursor).enumerate() {
                if i > 0 {
                    captures(&c, src, out);
                }
            }
        }
        "dict_pattern" => {
            for i in 0..n.child_count() {
                let Some(c) = n.child(i) else { continue };
                if n.field_name_for_child(i as u32) == Some("value") || c.kind() == "splat_pattern"
                {
                    captures(&c, src, out);
                }
            }
        }
        // case_pattern, list/tuple/union patterns, and anything else that nests patterns
        _ => {
            let mut cursor = n.walk();
            for c in n.named_children(&mut cursor) {
                captures(&c, src, out);
            }
        }
    }
}

fn imports(n: &Node<'_>, src: &[u8], out: &mut impl FnMut(String, Imported)) {
    let from = n.child_by_field_name("module_name").map(|m| text(&m, src));
    let mut cursor = n.walk();
    for c in n.children_by_field_name("name", &mut cursor) {
        let alias = c.child_by_field_name("alias").map(|a| text(&a, src));
        let name = c.child_by_field_name("name").unwrap_or(c);
        let Some(first) = name.named_child(0).map(|n| text(&n, src)) else {
            continue;
        };
        let written = text(&name, src);
        let (module, member) = match &from {
            Some(module) => (module.clone(), Some(written)),
            // `import a.b` binds `a`, `import a.b as m` binds `a.b`.
            None if alias.is_some() => (written, None),
            None => (first.clone(), None),
        };
        out(alias.unwrap_or(first), Imported { module, member });
    }
}

/// A class statement without decorators, bases or keyword arguments: only then is the standard
/// class builder certain (a base can carry a metaclass, `*bases`/`**kw` can supply one).
fn plain_class(node: Node<'_>) -> bool {
    !node
        .parent()
        .is_some_and(|p| p.kind() == "decorated_definition")
        && node.child_by_field_name("superclasses").is_none()
}
