//! Python: a call through a name the caller binds is not a call of a repository function.
//!
//! `def run(webhook): webhook(x)` calls the parameter, not a module-level `def webhook`.
//! Resolution keeps a bare-name call only when no function scope around the call binds the
//! name. The facts are computed per function at extraction (one AST walk per file) and
//! stored on the call graph, the way the JS/TS lexical facts are.
//!
//! Positive certificate (what makes the name the caller's own): the nearest scope that
//! mentions the name, going outwards through the enclosing *functions* (class bodies are
//! not visible from a nested function), binds it as a parameter, an assignment, `for`,
//! `with`/`except ... as`, walrus or `match` target, or a comprehension or lambda variable
//! around the call. A `global` declaration, a nested `def`/`class`, or an import in that
//! scope keeps today's route (the name may be the repository function), and
//! `nonlocal` defers to the enclosing function.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tree_sitter::Node;

/// Names a function's own calls cannot mean a repository function by.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PyLocalNames {
    /// Bound in the function or an enclosing function: applies to every call in it.
    pub names: BTreeSet<String>,
    /// Bound by a lambda or comprehension: applies to the calls inside `(start, end)`.
    pub scoped: Vec<(usize, usize, BTreeSet<String>)>,
}

/// Is the callee name of `site` bound by the caller's own scopes?
pub(crate) fn caller_local(
    graph: &CallGraph,
    caller: &FunctionId,
    name: &str,
    site: &CallSite,
) -> bool {
    graph.python_local_names.get(caller).is_some_and(|l| {
        l.names.contains(name)
            || l.scoped.iter().any(|(start, end, names)| {
                *start <= site.start_byte && site.end_byte <= *end && names.contains(name)
            })
    })
}

/// Facts for every Python function of `files`; other languages contribute nothing.
pub(crate) fn extract<'a, I>(files: I) -> BTreeMap<FunctionId, PyLocalNames>
where
    I: IntoIterator<Item = (&'a String, &'a ParsedFile)>,
{
    let mut out = BTreeMap::new();
    for (path, parsed) in files {
        if parsed.language == Language::Python {
            out.extend(extract_file(path, parsed));
        }
    }
    out
}

#[derive(Default)]
struct Scope {
    /// Parameters, assignment-like targets: the name is the scope's own value.
    strong: BTreeSet<String>,
    /// Imports, nested `def`/`class`: the name may be a repository function.
    weak: BTreeSet<String>,
    globals: BTreeSet<String>,
    nonlocals: BTreeSet<String>,
    /// Lambda and comprehension scopes inside this one.
    subs: Vec<(usize, usize, BTreeSet<String>)>,
}

fn extract_file(path: &str, parsed: &ParsedFile) -> Vec<(FunctionId, PyLocalNames)> {
    let src = parsed.source.as_bytes();
    let mut scopes: HashMap<usize, Scope> = HashMap::new();
    let mut out = Vec::new();
    for owner in parsed.all_functions() {
        // A decorated function is owned by its `decorated_definition`. The inventory of a
        // Python file holds only these two kinds with a name, so the `else` is defensive.
        let node = if owner.kind() == "decorated_definition" {
            owner.child_by_field_name("definition")
        } else {
            Some(owner)
        };
        let Some((node, id)) = node
            .filter(|n| n.kind() == "function_definition")
            .and_then(|n| {
                Some((
                    n,
                    crate::anon_owner::emitted_identity(parsed, &owner, path)?,
                ))
            })
        else {
            continue;
        };
        let mut chain = vec![node];
        let mut up = node.parent();
        while let Some(p) = up {
            if p.kind() == "function_definition" {
                chain.push(p);
            }
            up = p.parent();
        }
        for f in &chain {
            scopes
                .entry(f.start_byte())
                .or_insert_with(|| function_scope(f, src));
        }
        let mut names = BTreeSet::new();
        for f in &chain {
            for candidate in &scopes[&f.start_byte()].strong {
                if !names.contains(candidate) && is_local(&chain, &scopes, candidate) {
                    names.insert(candidate.clone());
                }
            }
        }
        let scoped = scopes[&node.start_byte()].subs.clone();
        if !names.is_empty() || !scoped.is_empty() {
            out.push((id, PyLocalNames { names, scoped }));
        }
    }
    out
}

/// The nearest scope that mentions `name` decides.
fn is_local(chain: &[Node<'_>], scopes: &HashMap<usize, Scope>, name: &String) -> bool {
    for f in chain {
        let s = &scopes[&f.start_byte()];
        if s.globals.contains(name) {
            return false;
        }
        if s.nonlocals.contains(name) {
            continue;
        }
        if s.strong.contains(name) {
            return true;
        }
        if s.weak.contains(name) {
            return false;
        }
    }
    false
}

fn function_scope(func: &Node<'_>, src: &[u8]) -> Scope {
    let mut scope = Scope::default();
    if let Some(params) = func.child_by_field_name("parameters") {
        parameters(&params, src, &mut scope.strong);
    }
    if let Some(body) = func.child_by_field_name("body") {
        walk(&body, src, &mut scope);
    }
    scope
}

fn text(n: &Node<'_>, src: &[u8]) -> String {
    n.utf8_text(src).unwrap_or_default().to_string()
}

fn walk(node: &Node<'_>, src: &[u8], scope: &mut Scope) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        visit(&child, src, scope);
    }
}

fn visit(n: &Node<'_>, src: &[u8], scope: &mut Scope) {
    match n.kind() {
        // A nested scope contributes only its own name to this one.
        "function_definition" | "class_definition" => {
            if let Some(name) = n.child_by_field_name("name") {
                scope.weak.insert(text(&name, src));
            }
        }
        "lambda" => {
            let mut own = Scope::default();
            if let Some(params) = n.child_by_field_name("parameters") {
                parameters(&params, src, &mut own.strong);
            }
            if let Some(body) = n.child_by_field_name("body") {
                visit(&body, src, &mut own);
            }
            let mut names = own.strong;
            names.extend(own.weak);
            scope.subs.extend(own.subs);
            scope.subs.push((n.start_byte(), n.end_byte(), names));
        }
        "list_comprehension"
        | "set_comprehension"
        | "dictionary_comprehension"
        | "generator_expression" => {
            let mut names = BTreeSet::new();
            let mut cursor = n.walk();
            for clause in n.children(&mut cursor) {
                if clause.kind() == "for_in_clause" {
                    if let Some(left) = clause.child_by_field_name("left") {
                        targets(&left, src, &mut names);
                    }
                }
            }
            scope.subs.push((n.start_byte(), n.end_byte(), names));
            walk(n, src, scope);
        }
        "assignment" | "augmented_assignment" | "for_statement" => {
            if let Some(left) = n.child_by_field_name("left") {
                targets(&left, src, &mut scope.strong);
            }
            walk(n, src, scope);
        }
        "named_expression" => {
            if let Some(name) = n.child_by_field_name("name") {
                targets(&name, src, &mut scope.strong);
            }
            walk(n, src, scope);
        }
        "as_pattern" | "except_clause" | "except_group_clause" => {
            if let Some(alias) = n.child_by_field_name("alias") {
                targets(&alias, src, &mut scope.strong);
            }
            walk(n, src, scope);
        }
        "case_clause" => {
            let mut cursor = n.walk();
            for child in n.children(&mut cursor) {
                if child.kind() == "case_pattern" {
                    captures(&child, src, &mut scope.strong);
                } else {
                    visit(&child, src, scope);
                }
            }
        }
        "global_statement" | "nonlocal_statement" => {
            let set = if n.kind() == "global_statement" {
                &mut scope.globals
            } else {
                &mut scope.nonlocals
            };
            let mut cursor = n.walk();
            for id in n.children(&mut cursor) {
                if id.kind() == "identifier" {
                    set.insert(text(&id, src));
                }
            }
        }
        "import_statement" | "import_from_statement" => imports(n, src, &mut scope.weak),
        _ => walk(n, src, scope),
    }
}

/// Names a pattern, tuple, list or starred target binds (never an attribute or subscript).
fn targets(n: &Node<'_>, src: &[u8], out: &mut BTreeSet<String>) {
    match n.kind() {
        "identifier" => {
            out.insert(text(n, src));
        }
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "splat_pattern"
        | "dictionary_splat_pattern"
        | "as_pattern_target"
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

fn parameters(params: &Node<'_>, src: &[u8], out: &mut BTreeSet<String>) {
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
fn captures(n: &Node<'_>, src: &[u8], out: &mut BTreeSet<String>) {
    match n.kind() {
        "dotted_name" => {
            if n.named_child_count() == 1 {
                out.insert(text(n, src));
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

fn imports(n: &Node<'_>, src: &[u8], out: &mut BTreeSet<String>) {
    let mut cursor = n.walk();
    for c in n.children_by_field_name("name", &mut cursor) {
        match c.kind() {
            "aliased_import" => {
                if let Some(alias) = c.child_by_field_name("alias") {
                    out.insert(text(&alias, src));
                }
            }
            // `import a.b` binds `a`; `from m import f` binds `f`.
            _ => {
                if let Some(first) = c.named_child(0) {
                    out.insert(text(&first, src));
                }
            }
        }
    }
}
