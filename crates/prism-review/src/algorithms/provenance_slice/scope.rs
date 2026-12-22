//! Python scope facts for provenance binding, read from the syntax tree (S1b, Refs #1085).
//!
//! Every function here answers a question about one occurrence or one callable:
//! which callables a name occurrence is evaluated in, what role the occurrence
//! plays, whether a callable declares the name `global` or `nonlocal`, whether a
//! plain write of the name dominates a read, which module-level statements bind a
//! name, and which same-name reads the right-hand side of a rebinding holds.

use prism::ast::ParsedFile;
use tree_sitter::Node;

/// What an identifier occurrence is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role<'a> {
    /// A formal's name in the parameter list of this callable (a declaration, never a read).
    Formal(Node<'a>),
    /// An attribute name, a keyword-argument label, a `def`/`class` name or a `global`/`nonlocal` name.
    Label,
    /// A value position: a read, a write target, or both.
    Value,
}

/// A scope directive for a name inside one callable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Directive {
    None,
    Global,
    Nonlocal,
}

pub(super) fn is_callable(node: &Node<'_>) -> bool {
    matches!(node.kind(), "function_definition" | "lambda")
}

fn within(inner: &Node<'_>, outer: &Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

/// The callables `node` is evaluated in, innermost first: a callable counts only when its body
/// holds `node`, so a default, an annotation, a return type or a decorator belongs to the
/// enclosing scope. Class bodies are never scopes for the code inside a method.
pub(super) fn levels<'a>(node: &Node<'a>) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut cursor = node.parent();
    while let Some(n) = cursor {
        if is_callable(&n)
            && n.child_by_field_name("body")
                .is_some_and(|body| within(node, &body))
        {
            out.push(n);
        }
        cursor = n.parent();
    }
    out
}

/// The callable the span `start..end` is evaluated in: the callable whose parameter list holds
/// it as a formal's name, else the innermost callable whose body holds it.
pub(super) fn scope_at<'a>(parsed: &'a ParsedFile, start: usize, end: usize) -> Option<Node<'a>> {
    let leaf = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end.max(start + 1))?;
    if let Some(callable) = formal_callable_of(&leaf) {
        return Some(callable);
    }
    levels(&leaf).into_iter().next()
}

/// Whether the statement holding the definition `def_start..def_end` runs before `read` on its line: the two lie
/// in different statements of one block (or of the module) and the definition's comes first.
/// A target and a read of one statement do not (the right-hand side is evaluated first).
pub(super) fn runs_before(
    parsed: &ParsedFile,
    def_start: usize,
    def_end: usize,
    read: &Node<'_>,
) -> bool {
    if def_start >= read.start_byte() {
        return false;
    }
    let Some(mut child) = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(def_start, def_end.max(def_start + 1))
    else {
        return false;
    };
    while let Some(parent) = child.parent() {
        if within(read, &parent) {
            return matches!(parent.kind(), "block" | "module")
                && child.end_byte() <= read.start_byte();
        }
        child = parent;
    }
    false
}

/// The role of an identifier occurrence.
pub(super) fn role<'a>(node: &Node<'a>) -> Role<'a> {
    let Some(parent) = node.parent() else {
        return Role::Value;
    };
    let is_field = |field: &str| {
        parent
            .child_by_field_name(field)
            .is_some_and(|child| child.id() == node.id())
    };
    match parent.kind() {
        "attribute" if is_field("attribute") => return Role::Label,
        "keyword_argument" if is_field("name") => return Role::Label,
        "function_definition" | "class_definition" if is_field("name") => return Role::Label,
        "global_statement" | "nonlocal_statement" => return Role::Label,
        _ => {}
    }
    match formal_callable_of(node) {
        Some(callable) => Role::Formal(callable),
        None => Role::Value,
    }
}

/// The callable whose parameter list declares `node` as a formal's name.
fn formal_callable_of<'a>(node: &Node<'a>) -> Option<Node<'a>> {
    if node.kind() != "identifier" {
        return None;
    }
    let mut child = *node;
    let mut parent = node.parent()?;
    loop {
        match parent.kind() {
            "parameters" | "lambda_parameters" => {
                return parent.parent().filter(is_callable);
            }
            "default_parameter" | "typed_default_parameter" => {
                let name = parent.child_by_field_name("name")?;
                if name.id() != child.id() {
                    return None;
                }
            }
            "typed_parameter" => {
                if parent
                    .child_by_field_name("type")
                    .is_some_and(|ty| within(&child, &ty))
                {
                    return None;
                }
            }
            "list_splat_pattern" | "dictionary_splat_pattern" => {}
            _ => return None,
        }
        child = parent;
        parent = parent.parent()?;
    }
}

/// Whether an occurrence only stores the name (an assignment, `for`, `as` or walrus target);
/// an augmented assignment also reads it, and an attribute or subscript object is a read.
pub(super) fn is_store_target(node: &Node<'_>) -> bool {
    let mut child = *node;
    while let Some(parent) = child.parent() {
        let is_field = |field: &str| {
            parent
                .child_by_field_name(field)
                .is_some_and(|f| f.id() == child.id())
        };
        match parent.kind() {
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "parenthesized_expression"
            | "as_pattern_target" => {}
            "assignment" | "for_statement" | "for_in_clause" => return is_field("left"),
            "named_expression" => return is_field("name"),
            "as_pattern" => return is_field("alias"),
            "aliased_import" => return is_field("alias"),
            // `import a.b` and `from m import a` bind `a`.
            "dotted_name" => {
                return parent.parent().is_some_and(|import| {
                    matches!(import.kind(), "import_statement" | "import_from_statement")
                        && import
                            .child_by_field_name("module_name")
                            .is_none_or(|module| module.id() != parent.id())
                }) && parent
                    .named_child(0)
                    .is_some_and(|first| first.id() == child.id())
            }
            _ => return false,
        }
        child = parent;
    }
    false
}

/// The directive `callable` holds for `name` directly in its own body (not in a nested scope).
pub(super) fn directive(callable: &Node<'_>, parsed: &ParsedFile, name: &str) -> Directive {
    if callable.kind() != "function_definition" {
        return Directive::None;
    }
    let Some(body) = callable.child_by_field_name("body") else {
        return Directive::None;
    };
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if matches!(kind, "global_statement" | "nonlocal_statement") {
            let mut cursor = node.walk();
            let named = node
                .named_children(&mut cursor)
                .any(|id| id.kind() == "identifier" && parsed.node_text(&id) == name);
            if named {
                return if kind == "global_statement" {
                    Directive::Global
                } else {
                    Directive::Nonlocal
                };
            }
            continue;
        }
        if matches!(
            kind,
            "function_definition" | "lambda" | "class_definition" | "decorated_definition"
        ) {
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    Directive::None
}

/// Whether a plain write of `name` that is a statement of `callable`'s own body runs on every
/// path before the statement of that body that holds `at` (a write inside a branch does not).
pub(super) fn dominating_write(
    callable: &Node<'_>,
    parsed: &ParsedFile,
    at: usize,
    name: &str,
) -> bool {
    let Some(body) = callable.child_by_field_name("body") else {
        return false;
    };
    let mut cursor = body.walk();
    for statement in body.named_children(&mut cursor) {
        if statement.end_byte() > at {
            return false;
        }
        if statement.kind() != "expression_statement" {
            continue;
        }
        let mut inner = statement.walk();
        let writes = statement.named_children(&mut inner).any(|child| {
            let mut node = Some(child);
            while let Some(assign) = node.filter(|n| n.kind() == "assignment") {
                if assign
                    .child_by_field_name("left")
                    .is_some_and(|left| binds_name(&left, parsed, name))
                    && assign.child_by_field_name("right").is_some()
                {
                    return true;
                }
                node = assign.child_by_field_name("right");
            }
            false
        });
        if writes {
            return true;
        }
    }
    false
}

/// Whether a target pattern binds `name` itself (an identifier or a destructuring element).
fn binds_name(target: &Node<'_>, parsed: &ParsedFile, name: &str) -> bool {
    match target.kind() {
        "identifier" => parsed.node_text(target) == name,
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "parenthesized_expression" => {
            let mut cursor = target.walk();
            let found = target
                .named_children(&mut cursor)
                .any(|child| binds_name(&child, parsed, name));
            found
        }
        _ => false,
    }
}

/// Identifier nodes that bind `name` at module level: assignment, augmented-assignment,
/// `for`, `with`/`except .. as` and walrus targets and import names, outside every
/// `def`, `lambda`, class body and comprehension.
pub(super) fn module_bindings<'a>(parsed: &'a ParsedFile, name: &str) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "function_definition"
            | "lambda"
            | "class_definition"
            | "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => continue,
            "assignment" | "augmented_assignment" | "for_statement" => {
                if node.kind() != "assignment" || node.child_by_field_name("right").is_some() {
                    if let Some(left) = node.child_by_field_name("left") {
                        collect_targets(&left, parsed, name, &mut out);
                    }
                }
            }
            "named_expression" => {
                if let Some(target) = node.child_by_field_name("name") {
                    collect_targets(&target, parsed, name, &mut out);
                }
            }
            "as_pattern" => {
                if let Some(alias) = node.child_by_field_name("alias") {
                    collect_targets(&alias, parsed, name, &mut out);
                }
            }
            "import_statement" | "import_from_statement" => {
                let mut cursor = node.walk();
                for imported in node.children_by_field_name("name", &mut cursor) {
                    let bound = match imported.kind() {
                        "aliased_import" => imported.child_by_field_name("alias"),
                        // `import a.b` binds `a`; `from m import a` binds `a`.
                        "dotted_name" => imported.named_child(0),
                        _ => None,
                    };
                    if let Some(id) = bound.filter(|id| parsed.node_text(id) == name) {
                        out.push(id);
                    }
                }
                continue;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    out.sort_by_key(|node| node.start_byte());
    out
}

fn collect_targets<'a>(
    target: &Node<'a>,
    parsed: &ParsedFile,
    name: &str,
    out: &mut Vec<Node<'a>>,
) {
    match target.kind() {
        "identifier" => {
            if parsed.node_text(target) == name {
                out.push(*target);
            }
        }
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "parenthesized_expression"
        | "as_pattern_target" => {
            let mut cursor = target.walk();
            for child in target.named_children(&mut cursor) {
                collect_targets(&child, parsed, name, out);
            }
        }
        _ => {}
    }
}

/// For a definition of `name` at `start_byte`, the reads of `name` its assignment's right-hand
/// side evaluates (`v = v + 1`, `v = f(v)`, `v = v.strip()`, `(v := g(v))`); the target itself for
/// `v += 1`. Empty for any other definition. Reads inside a lambda body or inside a comprehension
/// (other than its first iterable) are evaluated in another scope and do not count.
pub(super) fn rebinding_reads<'a>(
    parsed: &'a ParsedFile,
    start_byte: usize,
    end_byte: usize,
    name: &str,
) -> Vec<Node<'a>> {
    let Some(target) = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start_byte, end_byte)
        .filter(|node| node.kind() == "identifier" && parsed.node_text(node) == name)
    else {
        return Vec::new();
    };
    let mut child = target;
    while let Some(parent) = child.parent() {
        let field_is = |field: &str| {
            parent
                .child_by_field_name(field)
                .is_some_and(|f| f.id() == child.id())
        };
        match parent.kind() {
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "parenthesized_expression" => {}
            "augmented_assignment" if field_is("left") => return vec![target],
            "assignment" if field_is("left") => {
                return parent
                    .child_by_field_name("right")
                    .map(|right| value_reads(&right, parsed, name))
                    .unwrap_or_default();
            }
            "named_expression" if field_is("name") => {
                return parent
                    .child_by_field_name("value")
                    .map(|value| value_reads(&value, parsed, name))
                    .unwrap_or_default();
            }
            _ => return Vec::new(),
        }
        child = parent;
    }
    Vec::new()
}

/// Whether `callable`'s own body (nested callables, classes and comprehensions aside) stores
/// `name`: an assignment, augmented-assignment, `for`, `as` or walrus target, a `del` or an import.
pub(super) fn stores_in_body(callable: &Node<'_>, parsed: &ParsedFile, name: &str) -> bool {
    let Some(body) = callable.child_by_field_name("body") else {
        return false;
    };
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            if parsed.node_text(&node) == name && stores(&node) {
                return true;
            }
            continue;
        }
        if matches!(
            node.kind(),
            "function_definition" | "lambda" | "class_definition" | "decorated_definition"
        ) || COMPREHENSIONS.contains(&node.kind())
        {
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}

fn stores(node: &Node<'_>) -> bool {
    if is_store_target(node) {
        return true;
    }
    let mut child = *node;
    while let Some(parent) = child.parent() {
        match parent.kind() {
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "parenthesized_expression"
            | "expression_list"
            // `del (a, b)`, `del [a, b]`; any other parent of a tuple or list is no store.
            | "tuple"
            | "list" => {}
            "augmented_assignment" => {
                return parent
                    .child_by_field_name("left")
                    .is_some_and(|left| left.id() == child.id())
            }
            "delete_statement" | "aliased_import" | "dotted_name" => return true,
            _ => return false,
        }
        child = parent;
    }
    false
}

const COMPREHENSIONS: &[&str] = &[
    "list_comprehension",
    "set_comprehension",
    "dictionary_comprehension",
    "generator_expression",
];

fn value_reads<'a>(root: &Node<'a>, parsed: &ParsedFile, name: &str) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![*root];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            if parsed.node_text(&node) == name && role(&node) == Role::Value {
                out.push(node);
            }
            continue;
        }
        if node.kind() == "lambda" {
            continue;
        }
        if COMPREHENSIONS.contains(&node.kind()) {
            // Only the first iterable is evaluated in the enclosing scope.
            let mut cursor = node.walk();
            let first = node
                .named_children(&mut cursor)
                .find(|child| child.kind() == "for_in_clause")
                .and_then(|clause| clause.child_by_field_name("right"));
            stack.extend(first);
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    out.sort_by_key(|node| node.start_byte());
    out
}

/// The callable whose parameter list holds the definition's bytes, when it is a formal's definition.
pub(super) fn formal_definition_callable<'a>(
    parsed: &'a ParsedFile,
    start_byte: usize,
    end_byte: usize,
) -> Option<Node<'a>> {
    if start_byte == end_byte {
        return None;
    }
    let node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start_byte, end_byte)?;
    formal_callable_of(&node)
}
