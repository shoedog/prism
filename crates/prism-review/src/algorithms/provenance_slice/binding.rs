//! Python provenance origins matched by binding, not by spelling (S1b, Refs #1085).
//!
//! A name read on a diff line is looked up the way Python looks it up: in the
//! innermost enclosing `def` or `lambda` first, then outwards, never in a class
//! body or a sibling callable. At each level the candidate origins are the Defs
//! of the name on the line itself and the reaching Defs of its Uses there, kept
//! only when they belong to that level and their edge is not labelled killed.
//! The first level with such a Def, or that binds the name itself (a Def directly
//! in it or a formal of that name), decides; an enclosing level is read only for
//! a name free in every level inside it, so name-keyed capture edges into a
//! shadowing level are never followed.

use prism::ast::ParsedFile;
use prism::cpg::{CpgContext, FlowConfidence, FlowDoubt};
use prism::data_flow::{VarAccessKind, VarLocation};
use std::collections::BTreeSet;
use tree_sitter::Node;

/// The definitions a Python read is bound to, and the owner key of the level that decided.
pub(super) struct Binding {
    pub defs: Vec<VarLocation>,
    /// `VarLocation::function_start_line` of the deciding level; `None` when the name is free everywhere.
    pub owner: Option<usize>,
}

pub(super) fn python_bound_defs(
    ctx: &CpgContext,
    parsed: &ParsedFile,
    file: &str,
    line: usize,
    id_node: &Node<'_>,
    name: &str,
) -> Binding {
    let anchors: Vec<VarLocation> = ctx
        .cpg
        .nodes_at(file, line)
        .into_iter()
        .filter_map(|node| ctx.cpg.to_var_location(node))
        .filter(|loc| loc.path.base == name)
        .collect();
    let mut file_defs: Option<Vec<VarLocation>> = None;
    for level in levels(id_node) {
        let key = owner_key(parsed, &level);
        let in_level = |loc: &VarLocation| directly_in(parsed, &level, key, loc);
        let mut bound = BTreeSet::new();
        for anchor in anchors.iter().filter(|a| a.function_start_line == key) {
            match anchor.kind {
                VarAccessKind::Def => {
                    if in_level(anchor) {
                        bound.insert(anchor.clone());
                    }
                }
                VarAccessKind::Use => {
                    let Some(preds) = ctx.cpg.dfg.predecessors(anchor) else {
                        continue;
                    };
                    for pred in preds.iter() {
                        if pred.kind == VarAccessKind::Def
                            && pred.path.base == name
                            && in_level(pred)
                            && !matches!(
                                ctx.cpg.dfg.label(pred, anchor),
                                Some(FlowConfidence::NameOnly(FlowDoubt::Killed { .. }))
                            )
                        {
                            bound.insert(pred.clone());
                        }
                    }
                }
            }
        }
        if !bound.is_empty() {
            return Binding {
                defs: bound.into_iter().collect(),
                owner: Some(key),
            };
        }
        let defs = file_defs.get_or_insert_with(|| ctx.cpg.all_defs_of(file, name));
        if binds(parsed, &level, defs, &in_level, name) {
            return Binding {
                defs: Vec::new(),
                owner: Some(key),
            };
        }
    }
    Binding {
        defs: Vec::new(),
        owner: None,
    }
}

/// The `def` and `lambda` nodes around `node`, innermost first (class bodies are not scopes for a method).
fn levels<'a>(node: &Node<'a>) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut cursor = node.parent();
    while let Some(n) = cursor {
        if is_callable(&n) {
            out.push(n);
        }
        cursor = n.parent();
    }
    out
}

fn is_callable(node: &Node<'_>) -> bool {
    matches!(node.kind(), "function_definition" | "lambda")
}

/// The DFG owner key of a level: its start line, the decorator's line for a decorated `def`.
fn owner_key(parsed: &ParsedFile, level: &Node<'_>) -> usize {
    let owner = match level.parent() {
        Some(parent) if parent.kind() == "decorated_definition" => parent,
        _ => *level,
    };
    parsed.node_line_range(&owner).0
}

/// Whether `level` binds `name` itself: a Def directly in it, or a formal of that name.
fn binds(
    parsed: &ParsedFile,
    level: &Node<'_>,
    defs: &[VarLocation],
    in_level: &dyn Fn(&VarLocation) -> bool,
    name: &str,
) -> bool {
    defs.iter().any(in_level)
        || parsed
            .function_parameter_names(level)
            .iter()
            .any(|formal| formal == name)
}

/// A location of `level`'s owner whose innermost callable, found from its start byte, is `level`;
/// a location with an empty span is judged by its owner alone.
fn directly_in(parsed: &ParsedFile, level: &Node<'_>, key: usize, loc: &VarLocation) -> bool {
    if loc.function_start_line != key {
        return false;
    }
    if loc.start_byte == loc.end_byte {
        return true;
    }
    let mut cursor = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(loc.start_byte, loc.start_byte);
    while let Some(n) = cursor {
        if is_callable(&n) {
            return n.id() == level.id();
        }
        cursor = n.parent();
    }
    false
}
