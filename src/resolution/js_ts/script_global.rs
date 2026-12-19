//! #891 (D2): the script-global certificate for R5 `free_single` hits from a JS-family caller.
//!
//! A bare name that resolves only through the repository-wide free-function search names a
//! callable of another file only when both files are classic scripts sharing one global scope.
//! This is static binding under a script-loading contract (the two scripts load into one
//! realm and nothing else rebinds the name), not a closed proof; the contract's open members
//! are listed in `docs/features/language-coverage/js-ts-known-gaps.md`. The certificate needs:
//!
//! * both files classic scripts: no `import`/`export` statement (and not `.mjs`/`.mts`), not
//!   CommonJS (`.cjs`/`.cts`, or any identifier spelled `require`, `exports` or `module`),
//!   no `import.meta`, no top-level `await`, no escaped identifier spelling, no parse error;
//! * the target a top-level function declaration and the caller's binding walk `unbound`;
//! * neither file holding direct `eval`, `with` or the `Function` constructor (by spelling);
//! * no JS-family file of the graph that may write the global binding of the name
//!   ([`GlobalWrites`]: a bare-name write, a global declaration of a classic script, a write
//!   through `globalThis`/`window`/`self`/`global` or top-level `this`), and none whose
//!   writes are unknown (an escaped spelling, a computed key, an escaping global object).
//!
//! Every other cross-file `free_single` hit from a JS-family caller keeps its candidate at
//! NameOnly (owner decision 2026-10-13: demote, do not drop). Same-file, import-proven and
//! non-JS routes never reach this check; the caller's language is its parsed language
//! (presence in `CallGraph::js_ts_global_writes`), never its path suffix.
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId, JsLocalBinding};
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// Identifiers that name the global object (or a window proxy of it) in some host; a write
/// through any of them counts.
const GLOBAL_OBJECTS: [&str; 7] = [
    "globalThis",
    "window",
    "self",
    "global",
    "top",
    "parent",
    "frames",
];

/// Of [`GLOBAL_OBJECTS`], those whose escape (an alias, an argument) makes the file's writes
/// unknown. `self`, `top`, `parent` and `frames` are common local names (`var self = this`),
/// so their escape is not followed (a disclosed residual of the script-loading contract).
const ESCAPING_GLOBALS: [&str; 3] = ["globalThis", "window", "global"];

/// What one JS-family file may write in the global environment, syntactically and fail closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GlobalWrites {
    /// Names the file may bind or assign as globals.
    pub names: BTreeSet<String>,
    /// The file may write a global whose name it does not spell (an escaped identifier, a
    /// computed key on a global object, a global object or top-level `this` that escapes).
    pub any: bool,
    /// Direct `eval`, a `with` statement or the `Function` constructor, by spelling.
    pub dynamic: bool,
}

/// Global-write facts for every JS-family file, keyed by path. The key set is also the set of
/// files whose parsed language is JS-family.
pub(crate) fn extract<'a>(
    files: impl IntoIterator<Item = (&'a String, &'a ParsedFile)>,
) -> BTreeMap<String, GlobalWrites> {
    files
        .into_iter()
        .filter(|(_, parsed)| parsed.language.is_js_family())
        .map(|(path, parsed)| (path.clone(), global_writes(parsed)))
        .collect()
}

/// The top-level function declarations of a classic script, as `(name, start_line)`; `None`
/// for a module, a CommonJS file, a file with a parse error or a non-JS-family file.
pub(crate) fn functions(parsed: &ParsedFile) -> Option<BTreeSet<(String, usize)>> {
    if !parsed.language.is_js_family() || !is_classic_script(parsed) {
        return None;
    }
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let found = root
        .named_children(&mut cursor)
        .filter(|n| {
            matches!(
                n.kind(),
                "function_declaration" | "generator_function_declaration"
            )
        })
        .filter_map(|n| {
            let name = n.child_by_field_name("name")?;
            Some((
                parsed.node_text(&name).to_string(),
                n.start_position().row + 1,
            ))
        })
        .collect();
    Some(found)
}

fn is_function_like(kind: &str) -> bool {
    matches!(
        kind,
        "function_declaration"
            | "function_expression"
            | "function"
            | "arrow_function"
            | "generator_function_declaration"
            | "generator_function"
            | "method_definition"
    )
}

fn is_identifier_kind(kind: &str) -> bool {
    matches!(
        kind,
        "identifier" | "shorthand_property_identifier" | "shorthand_property_identifier_pattern"
    )
}

fn is_classic_script(parsed: &ParsedFile) -> bool {
    let path = parsed.path.as_str();
    if path.ends_with(".cjs") || path.ends_with(".cts") || parsed.js_ts_is_module() {
        return false;
    }
    let root = parsed.tree.root_node();
    if root.has_error() {
        return false;
    }
    // (node, inside a function)
    let mut stack = vec![(root, false)];
    while let Some((node, in_function)) = stack.pop() {
        let kind = node.kind();
        if kind.contains("identifier") {
            let text = parsed.node_text(&node);
            // An escaped spelling can be any name, `module` and `require` included.
            if text.contains('\\') {
                return false;
            }
            if is_identifier_kind(kind) && matches!(text, "module" | "exports" | "require") {
                return false;
            }
        }
        match kind {
            "meta_property" if parsed.node_text(&node).starts_with("import") => return false,
            "await_expression" if !in_function => return false,
            _ => {}
        }
        let inner = in_function || is_function_like(kind);
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor).map(|c| (c, inner)));
    }
    true
}

/// Context of a node for the global-write scan.
#[derive(Clone, Copy)]
struct Ctx {
    /// Inside any function: declarations here are local.
    in_function: bool,
    /// Inside a non-arrow function or a class body: `this` is not the global object.
    this_rebound: bool,
    /// Directly in the program (not in a block): lexical declarations are global.
    top_level: bool,
}

fn global_writes(parsed: &ParsedFile) -> GlobalWrites {
    let mut out = GlobalWrites::default();
    let root = parsed.tree.root_node();
    let classic = is_classic_script(parsed);
    let errors = root.has_error();
    let mut stack = vec![(
        root,
        Ctx {
            in_function: false,
            this_rebound: false,
            top_level: true,
        },
    )];
    while let Some((node, ctx)) = stack.pop() {
        let kind = node.kind();
        if kind.contains("identifier") {
            let text = parsed.node_text(&node);
            if text.contains('\\') {
                out.any = true;
            }
            // A file with a parse error may hide a write anywhere: every spelling counts.
            if errors {
                out.names.insert(text.to_string());
            }
            if kind == "identifier" {
                if matches!(text, "eval" | "Function") {
                    out.dynamic = true;
                }
                if ESCAPING_GLOBALS.contains(&text) && escapes(node) {
                    out.any = true;
                }
            }
        }
        match kind {
            "with_statement" => out.dynamic = true,
            "this" if !ctx.this_rebound && escapes(node) => out.any = true,
            "assignment_expression" | "augmented_assignment_expression" => {
                if let Some(left) = node.child_by_field_name("left") {
                    write_target(parsed, left, ctx, &mut out);
                }
            }
            "update_expression" => {
                if let Some(arg) = node.child_by_field_name("argument") {
                    write_target(parsed, arg, ctx, &mut out);
                }
            }
            "unary_expression"
                if node
                    .child_by_field_name("operator")
                    .is_some_and(|op| parsed.node_text(&op) == "delete") =>
            {
                if let Some(arg) = node.child_by_field_name("argument") {
                    write_target(parsed, arg, ctx, &mut out);
                }
            }
            "for_in_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    let declared = node
                        .child_by_field_name("kind")
                        .map(|k| parsed.node_text(&k).to_string());
                    match declared.as_deref() {
                        None => write_target(parsed, left, ctx, &mut out),
                        Some("var") if classic && !ctx.in_function => {
                            write_target(parsed, left, ctx, &mut out)
                        }
                        _ => {}
                    }
                }
            }
            "variable_declaration" if classic && !ctx.in_function => {
                declared_names(parsed, node, ctx, &mut out);
            }
            "lexical_declaration" if classic && ctx.top_level => {
                declared_names(parsed, node, ctx, &mut out);
            }
            "class_declaration" | "abstract_class_declaration" if classic && ctx.top_level => {
                if let Some(name) = node.child_by_field_name("name") {
                    out.names.insert(parsed.node_text(&name).to_string());
                }
            }
            // A block-level function declaration of a script is a global var (Annex B).
            "function_declaration" | "generator_function_declaration"
                if classic && !ctx.in_function && !ctx.top_level =>
            {
                if let Some(name) = node.child_by_field_name("name") {
                    out.names.insert(parsed.node_text(&name).to_string());
                }
            }
            _ => {}
        }
        let function = is_function_like(kind);
        let inner = Ctx {
            in_function: ctx.in_function || function,
            this_rebound: ctx.this_rebound
                || (function && kind != "arrow_function")
                || matches!(kind, "class_body" | "class_static_block"),
            top_level: kind == "program",
        };
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor).map(|c| (c, inner)));
    }
    out
}

/// The names a declaration binds (every identifier of each declarator's name pattern).
fn declared_names(parsed: &ParsedFile, decl: Node<'_>, ctx: Ctx, out: &mut GlobalWrites) {
    let mut cursor = decl.walk();
    for declarator in decl.named_children(&mut cursor) {
        if declarator.kind() == "variable_declarator" {
            if let Some(name) = declarator.child_by_field_name("name") {
                write_target(parsed, name, ctx, out);
            }
        }
    }
}

/// Records a write target: a bare name, a member of a global object (or of top-level
/// `this`), or every target of a destructuring pattern. Over-approximates (a default value's
/// names count too); never under-approximates.
fn write_target(parsed: &ParsedFile, node: Node<'_>, ctx: Ctx, out: &mut GlobalWrites) {
    match node.kind() {
        "identifier"
        | "shorthand_property_identifier_pattern"
        | "shorthand_property_identifier" => {
            out.names.insert(parsed.node_text(&node).to_string());
        }
        "member_expression" | "subscript_expression" => {
            let Some(object) = node.child_by_field_name("object") else {
                return;
            };
            if !global_root(parsed, object, ctx) {
                return;
            }
            if node.kind() == "member_expression" {
                match node.child_by_field_name("property") {
                    Some(p) if p.kind() == "property_identifier" => {
                        out.names.insert(parsed.node_text(&p).to_string());
                    }
                    Some(p) if p.kind() == "private_property_identifier" => {}
                    _ => out.any = true,
                }
            } else {
                match node
                    .child_by_field_name("index")
                    .and_then(string_value(parsed))
                {
                    Some(name) => {
                        out.names.insert(name);
                    }
                    None => out.any = true,
                }
            }
        }
        _ => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                write_target(parsed, child, ctx, out);
            }
        }
    }
}

/// Whether the root of a member chain is a global object or top-level `this`.
fn global_root(parsed: &ParsedFile, mut node: Node<'_>, ctx: Ctx) -> bool {
    loop {
        match node.kind() {
            "member_expression" | "subscript_expression" => {
                let Some(object) = node.child_by_field_name("object") else {
                    return false;
                };
                node = object;
            }
            "parenthesized_expression" | "non_null_expression" | "as_expression" => {
                let Some(inner) = node.named_child(0) else {
                    return false;
                };
                node = inner;
            }
            "identifier" => return GLOBAL_OBJECTS.contains(&parsed.node_text(&node)),
            "this" => return !ctx.this_rebound,
            _ => return false,
        }
    }
}

/// The value of a plain string literal (`'x'`, `"x"`), if the node is one.
fn string_value<'p>(parsed: &'p ParsedFile) -> impl Fn(Node<'_>) -> Option<String> + 'p {
    move |node| {
        if node.kind() != "string" {
            return None;
        }
        let text = parsed.node_text(&node);
        let inner = text.get(1..text.len().checked_sub(1)?)?;
        (!inner.contains('\\')).then(|| inner.to_string())
    }
}

/// Whether a global-object identifier (or `this`) is used as a value that can reach another
/// binding: an argument, an initializer, an assigned value, an element, a returned value.
/// A member access, a test (`typeof`, a comparison, a condition) and a write of the name
/// itself do not escape.
fn escapes(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "member_expression" | "subscript_expression" => {
            parent.child_by_field_name("object") != Some(node)
        }
        "variable_declarator" => parent.child_by_field_name("value") == Some(node),
        "assignment_expression" | "augmented_assignment_expression" => {
            parent.child_by_field_name("left") != Some(node)
        }
        "ternary_expression" => {
            parent.child_by_field_name("condition") != Some(node) && escapes(parent)
        }
        "binary_expression" => {
            let logical = parent
                .child_by_field_name("operator")
                .is_some_and(|op| matches!(op.kind(), "||" | "&&" | "??"));
            logical && escapes(parent)
        }
        "parenthesized_expression" | "non_null_expression" | "as_expression" => escapes(parent),
        "unary_expression"
        | "expression_statement"
        | "if_statement"
        | "while_statement"
        | "do_statement"
        | "for_statement"
        | "switch_statement" => false,
        _ => true,
    }
}

impl CallGraph {
    /// R5 tail for one surviving `free_single` hit: from a JS-family caller, a cross-file
    /// target without the script-global certificate is demoted to NameOnly (same kind).
    pub(crate) fn js_free_single_script_global<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        // The parsed language decides: every JS-family file has a write-fact entry.
        if !self.js_ts_global_writes.contains_key(&site.caller.file) {
            return outcome;
        }
        for callee in &mut outcome.resolved {
            if callee.kind == ResolutionKind::FreeSingle
                && callee.confidence == ResolutionConfidence::Exact
                && callee.target.file != site.caller.file
                && !self.script_global_certified(site, callee.target)
            {
                callee.confidence = ResolutionConfidence::NameOnly;
            }
        }
        outcome
    }

    fn script_global_certified(&self, site: &CallSite, target: &FunctionId) -> bool {
        let script = |file: &str| {
            self.js_ts_exports
                .get(file)
                .and_then(|f| f.script_global_functions.as_ref())
        };
        // Facts missing for the caller or the target fail closed.
        let static_file = |file: &str| {
            self.js_ts_global_writes
                .get(file)
                .is_some_and(|w| !w.dynamic)
        };
        // The caller's own binding walk found no declaration of the name.
        matches!(&site.local_binding, JsLocalBinding::Unproven(r) if r == "unbound")
            && script(&site.caller.file).is_some()
            && script(&target.file)
                .is_some_and(|f| f.contains(&(target.name.clone(), target.start_line)))
            && static_file(&site.caller.file)
            && static_file(&target.file)
            && self.js_ts_global_writes.values().all(|w| {
                !w.any && !w.names.contains(&target.name) && !w.names.contains(&site.callee_name)
            })
    }
}

#[cfg(test)]
#[path = "script_global_tests.rs"]
mod script_global_tests;
