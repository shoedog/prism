//! The `import` statements and `require` declarators of a JS/TS file, by module name (#1245).
//!
//! The taint matcher asks, for every call on a line of a path, whether the called name is bound to
//! one of a few modules. This list names the nodes that can bind a module without a walk of the
//! tree. It only selects: the predicates of the caller still decide. It is built at the first
//! question, kept in `ParsedFile`, and not stored on disk.

use crate::ast::ParsedFile;
use crate::frameworks::js_ts::call_classify::{
    collect_js_ts_assignment_like_nodes, js_ts_import_source, js_ts_require_call_module,
    js_ts_require_member_expression,
};
use std::collections::BTreeMap;
use tree_sitter::{Node, Tree};

#[cfg(test)]
thread_local! {
    pub(super) static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `import` statements and `variable_declarator` nodes, each in the order of the tree.
pub type ModuleCandidateNodes<'a> = (Vec<Node<'a>>, Vec<Node<'a>>);

/// The list of one parsed file.
#[derive(Clone)]
pub(crate) struct ModuleCandidates {
    /// The tree the ranges are from. Holding it keeps its nodes allocated, so no later tree can
    /// have the same node ids.
    tree: Tree,
    /// `None`: a range did not lead back to its node, so the list cannot be used.
    by_module: Option<BTreeMap<String, ModuleNodes>>,
}

#[derive(Clone, Default)]
struct ModuleNodes {
    imports: Vec<NodeRef>,
    declarators: Vec<NodeRef>,
}

/// A node, held without a borrow of its tree.
#[derive(Clone, Copy)]
pub(super) struct NodeRef {
    pub(super) kind: &'static str,
    pub(super) start_byte: usize,
    pub(super) end_byte: usize,
}

impl NodeRef {
    pub(super) fn of(node: Node<'_>) -> Self {
        Self {
            kind: node.kind(),
            start_byte: node.start_byte(),
            end_byte: node.end_byte(),
        }
    }

    /// The node of this kind with exactly this range. Several nodes can share a range (a program
    /// and its only statement), so it goes up from the deepest one.
    pub(super) fn find<'a>(&self, root: Node<'a>) -> Option<Node<'a>> {
        let mut node = root.descendant_for_byte_range(self.start_byte, self.end_byte)?;
        loop {
            if (node.start_byte(), node.end_byte()) != (self.start_byte, self.end_byte) {
                return None;
            }
            if node.kind() == self.kind {
                return Some(node);
            }
            node = node.parent()?;
        }
    }
}

fn find_all<'a>(root: Node<'a>, refs: &[NodeRef]) -> Option<Vec<Node<'a>>> {
    refs.iter().map(|at| at.find(root)).collect()
}

/// The root is a copy in every `Tree`, but its first child is not: a clone of a file keeps it,
/// another parse does not.
fn first_child_id(tree: &Tree) -> Option<usize> {
    tree.root_node().child(0).map(|node| node.id())
}

impl ModuleCandidates {
    fn build(parsed: &ParsedFile) -> Self {
        #[cfg(test)]
        BUILDS.with(|builds| builds.set(builds.get() + 1));
        Self {
            tree: parsed.tree.clone(),
            by_module: Self::collect(parsed),
        }
    }

    /// The `import` statements directly under the root, by their source, and the declarators whose
    /// value is `require("m")` or `require("m").x`, in the order of the search of the whole tree.
    fn collect(parsed: &ParsedFile) -> Option<BTreeMap<String, ModuleNodes>> {
        let root = parsed.tree.root_node();
        let checked = |node: Node<'_>| {
            let at = NodeRef::of(node);
            (at.find(root)?.id() == node.id()).then_some(at)
        };
        let mut by_module = BTreeMap::<String, ModuleNodes>::new();

        let mut cursor = root.walk();
        for child in root.named_children(&mut cursor) {
            if child.kind() != "import_statement" {
                continue;
            }
            if let Some(module) = js_ts_import_source(parsed, &child) {
                let nodes = by_module.entry(module).or_default();
                nodes.imports.push(checked(child)?);
            }
        }

        let mut assignments = Vec::new();
        collect_js_ts_assignment_like_nodes(root, parsed, &mut assignments);
        for node in assignments {
            if node.kind() != "variable_declarator" {
                continue;
            }
            let Some(value) = node.child_by_field_name("value") else {
                continue;
            };
            let module = js_ts_require_call_module(parsed, &value).or_else(|| {
                js_ts_require_member_expression(parsed, &value).map(|(module, _)| module)
            });
            if let Some(module) = module {
                let nodes = by_module.entry(module).or_default();
                nodes.declarators.push(checked(node)?);
            }
        }
        Some(by_module)
    }

    fn nodes<'a>(&self, parsed: &'a ParsedFile, module: &str) -> Option<ModuleCandidateNodes<'a>> {
        if first_child_id(&self.tree) != first_child_id(&parsed.tree) {
            return None;
        }
        let Some(nodes) = self.by_module.as_ref()?.get(module) else {
            return Some((Vec::new(), Vec::new()));
        };
        let root = parsed.tree.root_node();
        Some((
            find_all(root, &nodes.imports)?,
            find_all(root, &nodes.declarators)?,
        ))
    }
}

impl ParsedFile {
    /// The `import` statements and `require` declarators of this JS/TS file that name `module`, or
    /// `None` when the list cannot be used and the caller has to search the tree.
    pub fn js_ts_module_candidates(&self, module: &str) -> Option<ModuleCandidateNodes<'_>> {
        self.js_module_candidates
            .get_or_init(|| ModuleCandidates::build(self))
            .nodes(self, module)
    }
}
