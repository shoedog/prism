//! #891 (D2): the script-global certificate for R5 `free_single` hits from a JS-family caller.
//!
//! A bare name that resolves only through the repository-wide free-function search names a
//! callable of another file only when both files are classic scripts sharing one global scope:
//! no `import`/`export` statement (and not `.mjs`/`.mts`), not CommonJS (`.cjs`/`.cts`, or any
//! `require`, `exports` or `module.<..>` reference), no parse error; the target is a top-level
//! function declaration; and the caller has no binding of the name. Every other cross-file
//! `free_single` hit from a JS-family caller keeps its candidate at NameOnly (owner decision
//! 2026-10-13: demote, do not drop). Same-file, import-proven and non-JS routes never reach
//! this check.
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId, JsLocalBinding};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome};
use std::collections::BTreeSet;
use tree_sitter::Node;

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

fn is_classic_script(parsed: &ParsedFile) -> bool {
    let path = parsed.path.as_str();
    if path.ends_with(".cjs") || path.ends_with(".cts") || parsed.js_ts_is_module() {
        return false;
    }
    let root = parsed.tree.root_node();
    if root.has_error() {
        return false;
    }
    let src = parsed.source.as_str();
    if !(src.contains("require") || src.contains("exports") || src.contains("module")) {
        return true;
    }
    !has_commonjs_reference(parsed, root)
}

/// Any `require` or `exports` reference, or `module` as the object of a member or subscript
/// expression, anywhere in the file (fail closed: a local of that spelling also counts).
fn has_commonjs_reference(parsed: &ParsedFile, root: Node<'_>) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" | "shorthand_property_identifier" => {
                let text = parsed.node_text(&node);
                if text == "require" || text == "exports" {
                    return true;
                }
                if text == "module"
                    && node.parent().is_some_and(|p| {
                        matches!(p.kind(), "member_expression" | "subscript_expression")
                            && p.child_by_field_name("object") == Some(node)
                    })
                {
                    return true;
                }
            }
            _ => {
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor));
            }
        }
    }
    false
}

impl CallGraph {
    /// R5 tail for one surviving `free_single` hit: from a JS-family caller, a cross-file
    /// target without the script-global certificate is demoted to NameOnly (same kind).
    pub(crate) fn js_free_single_script_global<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if !Language::from_path(&site.caller.file).is_some_and(Language::is_js_family) {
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
        // The caller's own binding walk found no declaration of the name.
        matches!(&site.local_binding, JsLocalBinding::Unproven(r) if r == "unbound")
            && script(&site.caller.file).is_some()
            && script(&target.file)
                .is_some_and(|f| f.contains(&(target.name.clone(), target.start_line)))
    }
}
