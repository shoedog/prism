//! #1085 (D2b): the iteration-entry bind point of a Python `for` target.
//!
//! A `for` header both enters the body (after assigning the target) and exits on exhaustion
//! (leaving the old value), so a kill on the header node would make
//! `x = None; for x in xs: pass; return x` falsely `killed`: the target defs therefore gen without
//! killing there (`def_buckets::python_gen_only`). This module gives each loop one synthetic RD node
//! on the header -> entry(body) edge, the only edge that starts an iteration, and moves the loop's
//! target defs onto it with gen AND kill. An older def of the name (one before the loop, one in an
//! earlier loop, one in the body carried round by the back edge) no longer reaches a body read
//! through that edge; it still reaches the `else:` clause and the code after the loop through the
//! exit. The target def reaches the body and, through the back edge and the exit, what follows.
//!
//! Only plain multi-line loops of the owner itself get a node: the header and the body's first
//! statement must be statement lines of their own with an edge between them. A one-line loop
//! (`for x in xs: g(x)`), a loop in a nested scope and a CFG without that edge keep the gen-only
//! header def.
use super::statement_lookup::StatementLookup;
use super::{DefSite, Line};
use crate::ast::python::header_defs::python_target_identifiers;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The graph the bind nodes are inserted into (node-indexed, as the solver reads it).
pub(super) struct Graph<'g> {
    pub(super) successors: &'g mut Vec<Vec<(usize, bool)>>,
    pub(super) predecessors: &'g mut Vec<Vec<usize>>,
    pub(super) mapped_defs: &'g mut [Option<usize>],
}

/// What `insert` did: (header line, bind node) per loop for kill attribution, the defs whose pairs
/// never take `exact` (`withheld`), and those of a name with an unrecorded write, whose pairs take
/// neither `exact` nor `sameline` (`py_unrecorded`).
pub(super) struct Binds {
    pub(super) nodes: Vec<(Line, usize)>,
    withheld: Option<Vec<bool>>,
    unrecorded: Option<super::py_unrecorded::Belt>,
}

/// Insert a bind node per eligible `for` of `owner` and move its target defs there (clearing their
/// `gen_only` mark, so they kill).
pub(super) fn insert(
    parsed: &ParsedFile,
    owner: Node<'_>,
    statements: &mut StatementLookup<'_>,
    line_index: &BTreeMap<Line, usize>,
    defs: &[DefSite],
    gen_only: Option<&mut [bool]>,
    graph: Graph<'_>,
) -> Binds {
    let Some(gen_only) = gen_only.filter(|_| parsed.language == Language::Python) else {
        return Binds {
            nodes: Vec::new(),
            withheld: None,
            unrecorded: super::py_unrecorded::belt(parsed, owner, defs),
        };
    };
    let header = gen_only.to_vec();
    let mut out = Vec::new();
    for header in owner_loops(owner) {
        let header_line = header.start_position().row + 1;
        let Some(body_line) = header
            .child_by_field_name("body")
            .and_then(first_statement_line)
        else {
            continue;
        };
        let (Some(h), Some(b)) = (
            own_node(statements, line_index, header_line),
            own_node(statements, line_index, body_line),
        ) else {
            continue;
        };
        if h == b || !graph.successors[h].iter().any(|(to, _)| *to == b) {
            continue;
        }
        let targets: BTreeSet<usize> = header
            .child_by_field_name("left")
            .map(python_target_identifiers)
            .unwrap_or_default()
            .iter()
            .map(Node::start_byte)
            .collect();
        let moved: Vec<usize> = (0..defs.len())
            .filter(|&i| {
                gen_only[i]
                    && graph.mapped_defs[i] == Some(h)
                    && targets.contains(&defs[i].start_byte)
            })
            .collect();
        if moved.is_empty() {
            continue;
        }
        let bind = splice(graph.successors, graph.predecessors, h, b);
        for index in moved {
            graph.mapped_defs[index] = Some(bind);
            gen_only[index] = false;
        }
        out.push((header_line, bind));
    }
    Binds {
        nodes: out,
        withheld: withheld(parsed, &header, gen_only),
        unrecorded: super::py_unrecorded::belt(parsed, owner, defs),
    }
}

/// #1085 review 1 (findings 4 and 5): per def, whether its pairs never take `exact`. A header def
/// (`header`, the gen-only mask before the moves) is withheld when it still gens only on a node
/// shared with what can skip it (`after[i]`: an import on the node of an enclosing `if`/`try`/`for`
/// header or of a one-line compound statement, a `for` target with no bind node, whose header
/// exits on zero iterations), or when the file has the hidden-reader hazard
/// (`python_file_hidden_hazard`: the read certificate is off there, so a non-read spelling of the
/// name is an occurrence, PR #1111 Sonnet review 2 F1; it includes any non-ASCII identifier,
/// since Python NFKC-normalizes identifiers and prism compares raw spellings, review 1 finding 5).
/// `None` when none is withheld.
fn withheld(parsed: &ParsedFile, header: &[bool], after: &[bool]) -> Option<Vec<bool>> {
    let hazard = parsed.python_file_hidden_hazard();
    let mask: Vec<bool> = (0..header.len())
        .map(|i| header[i] && (hazard || after[i]))
        .collect();
    mask.contains(&true).then_some(mask)
}

impl Binds {
    /// `label` of a pair with these candidate defs and a read on `use_line`, or `cfg_incomplete` where
    /// a mask or the belt withholds it.
    pub(super) fn withhold(
        &self,
        label: crate::cpg::FlowConfidence,
        candidates: &[usize],
        use_line: Line,
    ) -> crate::cpg::FlowConfidence {
        use crate::cpg::{FlowConfidence, FlowDoubt};
        let withheld = || {
            self.withheld
                .as_ref()
                .is_some_and(|mask| candidates.iter().any(|&i| mask[i]))
        };
        let unrecorded = || {
            self.unrecorded
                .as_ref()
                .is_some_and(|belt| candidates.iter().any(|&i| belt.holds(i, use_line)))
        };
        let withheld = match label {
            FlowConfidence::Exact => withheld() || unrecorded(),
            FlowConfidence::NameOnly(FlowDoubt::SameLine) => unrecorded(),
            _ => false,
        };
        if withheld {
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)
        } else {
            label
        }
    }
}

/// Put a new node on every `h -> b` edge and return it. The route `h -> bind -> b` is flagged
/// exactly when every `h -> b` edge was, so a route starting at the bind node is as complete as
/// one that started at `h`.
fn splice(
    successors: &mut Vec<Vec<(usize, bool)>>,
    predecessors: &mut Vec<Vec<usize>>,
    h: usize,
    b: usize,
) -> usize {
    let flagged = successors[h].iter().all(|edge| edge.0 != b || edge.1);
    let bind = successors.len();
    successors.push(vec![(b, flagged)]);
    predecessors.push(Vec::new());
    for edge in successors[h].iter_mut().filter(|edge| edge.0 == b) {
        edge.0 = bind;
        predecessors[bind].push(h);
    }
    predecessors[b].retain(|from| *from != h);
    predecessors[b].push(bind);
    bind
}

/// The RD node of `line` when `line` is a statement line of its own.
fn own_node(
    statements: &mut StatementLookup<'_>,
    line_index: &BTreeMap<Line, usize>,
    line: Line,
) -> Option<usize> {
    statements
        .get(line)
        .filter(|placed| *placed == line)
        .and_then(|placed| line_index.get(&placed).copied())
}

fn first_statement_line(body: Node<'_>) -> Option<Line> {
    let mut cursor = body.walk();
    let first = body
        .named_children(&mut cursor)
        .find(|child| child.kind() != "comment");
    first.map(|child| child.start_position().row + 1)
}

/// The `for` statements of `owner` itself (a decorated owner's definition included), not of a
/// nested `def`, `lambda` or `class`.
fn owner_loops(owner: Node<'_>) -> Vec<Node<'_>> {
    let own_definition = owner.child_by_field_name("definition").map(|d| d.id());
    let mut out = Vec::new();
    let mut stack = vec![owner];
    while let Some(node) = stack.pop() {
        if node.kind() == "for_statement" {
            out.push(node);
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let nested = matches!(
                child.kind(),
                "function_definition" | "lambda" | "class_definition" | "decorated_definition"
            ) && Some(child.id()) != own_definition;
            if !nested {
                stack.push(child);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "py_bind_tests.rs"]
mod tests;
