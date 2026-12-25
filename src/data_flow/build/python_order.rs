//! Rule O for Python (#1219). A plain local assignment in a later statement
//! cannot reach an earlier direct read in that activation without a shared loop.
//! The reaching-definitions label supplies the confidence guard. A missing
//! CFG path alone cannot certify removal.
use super::owner_labels::Labels;
use crate::ast::python::read_roles::reads_name;
use crate::ast::ParsedFile;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{BindingKey, FlowEdge, VarLocation};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Isolate pre-O pruning contracts in the existing U/D differentials.
#[cfg(test)]
pub(super) fn without_rule<T>(run: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            DISABLED.with(|disabled| disabled.set(self.0));
        }
    }
    let _reset = Reset(DISABLED.with(|disabled| disabled.replace(true)));
    run()
}

#[derive(Default)]
pub(super) struct FileFacts {
    hazard: OnceCell<bool>,
}

impl FileFacts {
    fn has_hazard(&self, parsed: &ParsedFile) -> bool {
        *self.hazard.get_or_init(|| {
            if uncertain_indentation(&parsed.source) || parsed.python_file_hidden_hazard() {
                return true;
            }
            // Python's debugger protocol can jump an active frame to an
            // earlier line. Keep visible frame and tracing access.
            let mut pending = vec![parsed.tree.root_node()];
            while let Some(node) = pending.pop() {
                if matches!(node.kind(), "identifier" | "string_content")
                    && matches!(
                        parsed.node_text(&node),
                        "_getframe"
                            | "currentframe"
                            | "f_locals"
                            | "f_lineno"
                            | "settrace"
                            | "set_trace"
                            | "pdb"
                            | "bdb"
                            | "breakpoint"
                    )
                {
                    return true;
                }
                pending.extend(node.named_children(&mut node.walk()));
            }
            false
        })
    }

    pub(super) fn prune(
        &self,
        parsed: &ParsedFile,
        owner: Node<'_>,
        edges: &mut Vec<FlowEdge>,
        start: usize,
        defs: &BTreeMap<BindingKey, Vec<VarLocation>>,
        labels: &mut Labels,
    ) -> usize {
        #[cfg(test)]
        if DISABLED.with(|disabled| disabled.get()) {
            return 0;
        }
        if owner.has_error() || !edges[start..].iter().any(backward_name) || self.has_hazard(parsed)
        {
            return 0;
        }
        let function = match owner.kind() {
            "function_definition" => owner,
            "decorated_definition" => match owner.child_by_field_name("definition") {
                Some(node) if node.kind() == "function_definition" => node,
                _ => return 0,
            },
            _ => return 0,
        };
        let Some(body) = function.child_by_field_name("body") else {
            return 0;
        };
        let facts = OwnerFacts::new(parsed, body);
        // Use the final line-group label. Exact and every label except the
        // uncertain ordering fallback stay. Keep Def and Use registrations so
        // removing a flow edge cannot change the CPG's endpoint inventory.
        let removed: Vec<_> = edges
            .extract_if(start.., |edge| {
                backward_name(edge)
                    && facts.no_path(edge, defs)
                    && labels.get(&(edge.from.clone(), edge.to.clone()))
                        == Some(&FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete))
            })
            .collect();
        let count = removed.len();
        for edge in removed {
            labels.remove(&(edge.from, edge.to));
        }
        count
    }
}

fn uncertain_indentation(source: &str) -> bool {
    source
        .as_bytes()
        .split_inclusive(|&byte| byte == b'\n')
        .any(|line| {
            let line = line
                .strip_suffix(b"\r\n")
                .or_else(|| line.strip_suffix(b"\n"))
                .unwrap_or(line);
            if line.contains(&b'\r') {
                return true;
            }
            // The grammar adds eight per tab and accumulates indentation across
            // leading continuations. Python can put a statement in a different suite.
            let mut space = false;
            for (index, byte) in line.iter().enumerate() {
                match byte {
                    b' ' => space = true,
                    b'\t' if space => return true,
                    b'\\' => return index + 1 == line.len(),
                    b'\t' | b'\x0c' => {}
                    _ => break,
                }
            }
            false
        })
}

fn backward_name(edge: &FlowEdge) -> bool {
    edge.to.line < edge.from.line && edge.from.path.is_simple() && edge.from.path == edge.to.path
}

struct OwnerFacts<'a> {
    parsed: &'a ParsedFile,
    body: Node<'a>,
    identifiers: BTreeMap<(&'a str, usize), Vec<Node<'a>>>,
    shared_names: BTreeSet<String>,
}

impl<'a> OwnerFacts<'a> {
    fn new(parsed: &'a ParsedFile, body: Node<'a>) -> Self {
        let mut identifiers = BTreeMap::<_, Vec<_>>::new();
        let mut shared_names = BTreeSet::new();
        let mut pending = vec![body];
        while let Some(node) = pending.pop() {
            super::python_prune::note_scope_declaration(parsed, node, &mut shared_names);
            if node.kind() == "identifier" {
                identifiers
                    .entry((parsed.node_text(&node), node.start_position().row + 1))
                    .or_default()
                    .push(node);
            }
            pending.extend(node.named_children(&mut node.walk()));
        }
        Self {
            parsed,
            body,
            identifiers,
            shared_names,
        }
    }

    fn no_path(&self, edge: &FlowEdge, defs: &BTreeMap<BindingKey, Vec<VarLocation>>) -> bool {
        let from = &edge.from;
        let name = from.var_name();
        let line = edge.to.line;
        if self.shared_names.contains(name)
            || name.starts_with("__")
            || name
                .strip_prefix('_')
                .is_some_and(|rest| rest.contains("__"))
        {
            return false;
        }
        let Some(reads) = self.identifiers.get(&(name, line)) else {
            return false;
        };
        let write_only = !reads.iter().copied().any(reads_name);
        // An enclosing owner can publish a use anchor on a nested assignment
        // target that rule U did not classify as a write in that owner.
        if write_only
            && (edge.to.start_byte != edge.to.end_byte
                || !reads
                    .iter()
                    .all(|&node| self.parsed.is_python_assignment_binding(node)))
        {
            return false;
        }
        let key = (
            from.file.clone(),
            from.function.clone(),
            from.function_start_line,
            from.path.clone(),
        );
        let Some(definitions) = defs.get(&key) else {
            return false;
        };
        // The published line key can represent multiple writes. Require the
        // proof for each occurrence with that key.
        let mut same_line = definitions
            .iter()
            .filter(|def| def.line == from.line)
            .peekable();
        same_line.peek().is_some()
            && same_line.all(|def| {
                let Some(stmt) = self.plain_assignment(def) else {
                    return false;
                };
                let Some(body) = direct_function_body(stmt) else {
                    return false;
                };
                if stmt.start_position().row + 1 <= line
                    || (write_only && body == self.body)
                    || !reads
                        .iter()
                        .all(|&node| direct_function_body(node) == Some(body))
                {
                    return false;
                }
                std::iter::successors(Some(stmt), Node::parent)
                    .take_while(|&node| node != body)
                    .filter(|node| matches!(node.kind(), "for_statement" | "while_statement"))
                    .last()
                    .is_none_or(|outer_loop| {
                        reads.iter().all(|read| {
                            read.start_byte() < outer_loop.start_byte()
                                || outer_loop.end_byte() <= read.start_byte()
                        })
                    })
            })
    }

    fn plain_assignment(&self, def: &VarLocation) -> Option<Node<'a>> {
        let node = self
            .body
            .descendant_for_byte_range(def.start_byte, def.end_byte)?;
        if node.kind() != "identifier"
            || node.start_byte() != def.start_byte
            || node.end_byte() != def.end_byte
            || self.parsed.node_text(&node) != def.var_name()
        {
            return None;
        }
        let assignment = node.parent()?;
        if assignment.kind() != "assignment"
            || assignment.child_by_field_name("left") != Some(node)
            || assignment.child_by_field_name("right").is_none()
        {
            return None;
        }
        assignment
            .parent()
            .filter(|stmt| stmt.kind() == "expression_statement")
    }
}

// An enclosing owner can also emit a nested function's local pair. A function's
// header and decorators cannot use its locals, and outer loops run across calls.
fn direct_function_body(node: Node<'_>) -> Option<Node<'_>> {
    for ancestor in std::iter::successors(Some(node), Node::parent) {
        let parent = ancestor.parent()?;
        if parent.kind() == "function_definition" {
            return (parent.child_by_field_name("body") == Some(ancestor)).then_some(ancestor);
        }
        if matches!(
            ancestor.kind(),
            "lambda" | "decorated_definition" | "type" | "type_alias_statement" | "type_parameter"
        ) || super::python_prune::NESTED_SCOPES.contains(&ancestor.kind())
        {
            return None;
        }
    }
    None
}
