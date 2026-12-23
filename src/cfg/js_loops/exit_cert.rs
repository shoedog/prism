//! When a constant-true loop's header exit may be left out (#797, #1096): one positive certificate over the edges
//! the rewrite is about to leave.
//!
//! The header -> `after(loop)` exit of a constant-true loop is a route no execution takes, but on this CFG it
//! also stands in for every real route through or beside the loop that the CFG does not carry. It is left out
//! only when nothing depends on it. Two things are checked in the owner's top-level statement that holds the
//! loop (the whole statement: a route that never enters the loop may also be drawn only through its exit):
//!
//! * every step an execution can take between two statement lines, derived here from the syntax alone (`flow`), is
//!   an edge of the final list that reaching definitions accepts (`drawn`). No shape is assumed to be drawn. A
//!   form with no rule, or a jump whose target is not found, refuses;
//! * no node kills a value that an execution of the node may keep (`settled`, the shared lines, the head of a
//!   `for`..`in`/`of`, a `for` update): the exit also led round such a kill.
//!
//! A loop the certificate does not cover keeps the exit, which is main's answer. The statement is walked once,
//! whatever number of loops it holds.
use super::{const_true, is_loop, is_skipped, line, Cx, Next, Tree};
use crate::ast::ParsedFile;
use crate::cfg::js_ownership::Emit;
use crate::cfg::{span_of, ArmProvenance, EdgeOrigin, EdgeSink, UNKNOWN_FROM_ARM, UNKNOWN_TO_ARM};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use tree_sitter::Node;

/// An edge the rewrite is about to add. `exit_of`: the constant-true loop (its node id) through whose header or
/// condition the edge leaves; only such an edge can be left out.
pub(super) struct Planned<'t> {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) why: Emit<'t>,
    pub(super) exit_of: Option<usize>,
}

/// The constant-true loops of `trees`, by node id.
pub(super) fn constant_loops(parsed: &ParsedFile, trees: &[Tree<'_>]) -> BTreeSet<usize> {
    let loops = trees.iter().flat_map(|t| &t.loops);
    loops
        .filter(|l| const_true::is_constant_true(&parsed.source, l.node))
        .map(|l| l.node.id())
        .collect()
}

/// The line pairs an execution can be shown to follow: the edges standing in `edges` that reaching definitions
/// takes as complete (not a sequential join of two arms, not a `try` join) and the planned ones that are no exit
/// of a constant-true loop.
fn drawn(
    owner: Node<'_>,
    parsed: &ParsedFile,
    edges: &EdgeSink,
    planned: &[Planned<'_>],
) -> BTreeSet<(usize, usize)> {
    let arms = parsed.statement_arms_in_function(&owner);
    let standing = edges.edges.iter().zip(&edges.origins);
    standing
        .filter(|(edge, &origin)| {
            let arms = ArmProvenance {
                origin,
                from_arm: span_of(&arms, edge.from_line, UNKNOWN_FROM_ARM),
                to_arm: span_of(&arms, edge.to_line, UNKNOWN_TO_ARM),
            };
            origin != EdgeOrigin::JsTryJoin && !arms.crosses_lexical_arm()
        })
        .map(|(edge, _)| (edge.from_line, edge.to_line))
        .chain(
            planned
                .iter()
                .filter(|p| p.exit_of.is_none())
                .map(|p| (p.from, p.to)),
        )
        .collect()
}

/// The loops of `constant` whose exit may be left out, by node id.
pub(super) fn left_by_jumps_only(
    cx: &Cx<'_, '_>,
    owner: Node<'_>,
    edges: &EdgeSink,
    trees: &[Tree<'_>],
    constant: &BTreeSet<usize>,
    planned: &[Planned<'_>],
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    if constant.is_empty() {
        return out;
    }
    let drawn = drawn(owner, cx.parsed, edges, planned);
    let mut judged: BTreeMap<usize, Option<Vec<Range<usize>>>> = BTreeMap::new();
    for tree in trees {
        let Some(top) = cx.top_statement(tree.loops[0].node) else {
            continue;
        };
        let updates = judged
            .entry(top.id())
            .or_insert_with(|| cx.certify(top, &drawn));
        let Some(updates) = updates else { continue };
        // The header of a loop that holds this one is passed on the way to the exit, so the exit never led round
        // that header's update.
        let loops = tree.loops.iter().map(|l| l.node);
        out.extend(
            loops
                .filter(|l| constant.contains(&l.id()))
                .filter(|l| updates.iter().all(|u| u.contains(&l.start_byte())))
                .map(|l| l.id()),
        );
    }
    out
}

/// The line `node` ends on.
fn last_line(node: Node<'_>) -> usize {
    node.end_position().row + 1
}

/// Where control goes when a statement completes.
#[derive(Clone, Copy)]
enum To {
    Line(usize),
    /// Out of the function.
    Out,
}

/// The constructs a jump can name, innermost first: a loop (`label` is `None`), or a labeled statement.
struct Scope<'s> {
    label: Option<&'s str>,
    breaks: To,
    /// Where a `continue` resumes: `None` when the label names no loop.
    continues: Option<usize>,
    outer: Option<&'s Scope<'s>>,
}

/// One walk of a top-level statement.
struct Flow<'w, 'a, 'tree> {
    cx: &'w Cx<'a, 'tree>,
    drawn: &'w BTreeSet<(usize, usize)>,
    /// Whether some edge of the statement joins two lines: without any edge reaching definitions refuses the owner.
    any_edge: bool,
    /// The `for` loops with an update write that is skipped when the body never runs.
    updates: Vec<Range<usize>>,
    /// The lines taken by the text of a statement seen so far (the statements it holds excluded): the innermost one
    /// that starts there, by node id, or `None` where one continues.
    lines: BTreeMap<usize, Option<usize>>,
}

/// A statement that is one CFG node and no jump inside the owner; `Some(true)` when it completes normally.
fn simple(kind: &str) -> Option<bool> {
    match kind {
        "expression_statement" | "lexical_declaration" | "variable_declaration" => Some(true),
        "return_statement" | "throw_statement" => Some(false),
        _ => None,
    }
}

impl<'a, 'tree> Cx<'a, 'tree> {
    /// The statement of the owner's body that holds `node`.
    fn top_statement(&self, node: Node<'tree>) -> Option<Node<'tree>> {
        let mut at = node;
        loop {
            let parent = at.parent()?;
            if parent.id() == self.body.id() {
                return Some(at);
            }
            at = parent;
        }
    }

    /// The certificate of the owner's top-level statement `top`: the spans of the `for` loops whose update only a
    /// loop inside them may pass over, or `None`.
    fn certify(
        &self,
        top: Node<'tree>,
        drawn: &BTreeSet<(usize, usize)>,
    ) -> Option<Vec<Range<usize>>> {
        // Entered from the statement before it at its first line, left for the one after it at a line of its own.
        let (mut before, mut after) = (top.prev_named_sibling(), top.next_named_sibling());
        while let Some(n) = before.filter(|n| n.kind() == "comment") {
            before = n.prev_named_sibling();
        }
        while let Some(n) = after.filter(|n| n.kind() == "comment") {
            after = n.next_named_sibling();
        }
        if before.is_some_and(|n| n.end_position().row >= top.start_position().row)
            || after.is_some_and(|n| top.end_position().row >= n.start_position().row)
        {
            return None;
        }
        let next = match self.after(top) {
            Next::Line(next) => To::Line(next),
            Next::Exit => To::Out,
            Next::Unknown => return None,
        };
        let mut flow = Flow {
            cx: self,
            drawn,
            any_edge: false,
            updates: Vec::new(),
            lines: BTreeMap::new(),
        };
        flow.statement(top, next, (0, 0), None)?;
        flow.any_edge.then_some(flow.updates)
    }

    /// Whether a `for`..`in`/`of` head declares its own `let`/`const` binding.
    fn binds_afresh(node: Node<'tree>) -> bool {
        node.child_by_field_name("kind")
            .is_some_and(|k| matches!(k.kind(), "let" | "const"))
    }

    /// Whether no write under `node` may be skipped although its node runs (`conditional`: `node` itself may
    /// be). Reaching definitions kills at the node, so such a write hides the value the skipping path keeps.
    /// Conditional positions are JavaScript's: the right side of `&&`, `||`, `??` and of their assignments, the
    /// arms of `?:`, what follows `?.`, and a pattern default. A nested callable's writes are its own owner's.
    fn settled(&self, node: Node<'tree>, conditional: bool) -> bool {
        let kind = node.kind();
        if self.boundaries.contains(&kind) {
            return true;
        }
        let operator = || {
            node.child_by_field_name("operator")
                .map_or("", |o| &self.parsed.source[o.byte_range()])
        };
        let (writes, first) = match kind {
            "assignment_expression" | "update_expression" => (true, None),
            "variable_declarator" => (node.child_by_field_name("value").is_some(), None),
            "augmented_assignment_expression" => {
                if matches!(operator(), "&&=" | "||=" | "??=") {
                    return false;
                }
                (true, None)
            }
            "unary_expression" => (operator() == "delete", None),
            "binary_expression" if matches!(operator(), "&&" | "||" | "??") => {
                (false, Some("left"))
            }
            "ternary_expression" => (false, Some("condition")),
            "call_expression" if Self::optional(node) => (false, Some("function")),
            "subscript_expression" if Self::optional(node) => (false, Some("object")),
            "assignment_pattern" | "object_assignment_pattern" => (false, Some("left")),
            _ => (false, None),
        };
        if writes && conditional {
            return false;
        }
        let first = first.map(|f| node.child_by_field_name(f).map(|c| c.id()));
        let mut cursor = node.walk();
        let settled = node.named_children(&mut cursor).all(|c| {
            let skipped = first.is_some_and(|f| f != Some(c.id()));
            self.settled(c, conditional || skipped)
        });
        settled
    }

    /// Whether a `?.` stands in the chain up to `node`'s arguments or index. The token is the named node
    /// `optional_chain`, except in a TS/TSX call, where it is anonymous. A `!` is part of the chain; parentheses
    /// (and a cast, which needs them) end it.
    fn optional(node: Node<'tree>) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            let mut cursor = n.walk();
            if n.children(&mut cursor)
                .any(|c| matches!(c.kind(), "optional_chain" | "?."))
            {
                return true;
            }
            at = match n.kind() {
                "non_null_expression" => n.named_child(0),
                _ => n
                    .child_by_field_name("function")
                    .or_else(|| n.child_by_field_name("object")),
            };
        }
        false
    }
}

impl<'tree> Flow<'_, '_, 'tree> {
    /// One step of an execution: it stays on its line, leaves the function, or must be a drawn edge.
    fn step(&mut self, from: usize, to: To) -> Option<()> {
        match to {
            To::Line(to) if to != from => {
                self.any_edge = true;
                self.drawn.contains(&(from, to)).then_some(())
            }
            _ => Some(()),
        }
    }

    /// Takes `lines`, where the text of a statement continues; `None` when another statement has one of them.
    fn continues(&mut self, mut lines: RangeInclusive<usize>) -> Option<()> {
        lines
            .all(|l| self.lines.insert(l, None).is_none())
            .then_some(())
    }

    /// Checks every step inside `node` and out of its normal completions, which reach `next`, and returns where
    /// control enters it (`next` itself for a statement the CFG does not hold); `None` refuses. The closed list:
    /// no rule for a `switch`, `with`, `try` or a parse error, nor for a `for`..`in`/`of` whose head writes a
    /// variable that outlives it (the header node writes it even when the iterator is empty or exhausted).
    /// `above`: the line of the innermost `if` or loop that may skip `node`, and the id of the statement holding it.
    /// Statements that share a line share a node. That is read rightly only when they start there and each is held by
    /// the one before it: one that a test skips may not write (`skippable`). Any other two on a line refuse.
    fn statement(
        &mut self,
        node: Node<'tree>,
        next: To,
        above: (usize, usize),
        scope: Option<&Scope<'_>>,
    ) -> Option<To> {
        let at = line(node);
        let (guard, holder) = above;
        let skippable = at == guard;
        let field = |name: &str| node.child_by_field_name(name);
        let text = |n: Node<'tree>| &self.cx.parsed.source[n.byte_range()];
        let kind = node.kind();
        match kind {
            "statement_block" | "else_clause" => {
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                let mut last_first = children.into_iter().rev();
                return last_first.try_fold(next, |next, child| {
                    self.statement(child, next, above, scope)
                });
            }
            kind if is_skipped(kind) => return Some(next),
            _ => {}
        }
        let first = self.lines.insert(at, Some(node.id()));
        if first.is_some_and(|on_it| on_it != Some(holder)) {
            return None;
        }
        match kind {
            "if_statement" => {
                let condition = field("condition")?;
                self.continues(at + 1..=last_line(condition))?;
                let then = self.statement(field("consequence")?, next, (at, node.id()), scope)?;
                let otherwise = match field("alternative") {
                    Some(alternative) => {
                        self.statement(alternative, next, (at, node.id()), scope)?
                    }
                    None => next,
                };
                if !self.cx.settled(condition, skippable) {
                    return None;
                }
                self.step(at, then)?;
                self.step(at, otherwise)?;
            }
            "labeled_statement" => {
                let (label, body) = (text(field("label")?), field("body")?);
                let mut named = body;
                while named.kind() == "labeled_statement" {
                    named = named.child_by_field_name("body")?;
                }
                let labeled = Scope {
                    label: Some(label),
                    breaks: next,
                    continues: match is_loop(named.kind()) {
                        true => Some(self.cx.continue_point(named)?),
                        false => None,
                    },
                    outer: scope,
                };
                let body = self.statement(body, next, (guard, node.id()), Some(&labeled))?;
                self.step(at, body)?;
            }
            kind if is_loop(kind) => {
                let (body, head) = (field("body")?, self.cx.continue_point(node)?);
                if kind == "for_in_statement" && !Cx::binds_afresh(node) {
                    return None;
                }
                // The update shares the header node and is skipped when the body never runs.
                if !self.cx.update_stays_in_header(node)
                    && field("increment").is_some_and(|u| !self.cx.settled(u, true))
                {
                    self.updates.push(node.byte_range());
                }
                let mut cursor = node.walk();
                let parts: Vec<_> = node
                    .named_children(&mut cursor)
                    .filter(|c| c.id() != body.id() && c.kind() != "comment")
                    .collect();
                if !parts.iter().all(|&c| self.cx.settled(c, skippable)) {
                    return None;
                }
                let first = match kind {
                    "do_statement" => line(field("condition")?),
                    _ => at + 1,
                };
                self.continues(first..=parts.into_iter().map(last_line).max().unwrap_or(at))?;
                let endless = const_true::is_constant_true(&self.cx.parsed.source, node);
                // The body of any other `while` or `for` may be skipped.
                let guard = match endless || kind == "do_statement" {
                    true => guard,
                    false => at,
                };
                let inside = Scope {
                    label: None,
                    breaks: next,
                    continues: Some(head),
                    outer: scope,
                };
                let above = (guard, node.id());
                let entered = self.statement(body, To::Line(head), above, Some(&inside))?;
                self.step(at, entered)?;
                self.step(head, entered)?;
                if !endless {
                    self.step(head, next)?;
                }
            }
            "break_statement" | "continue_statement" => {
                // Labels are compared as spelled: an escaped spelling of a plain name finds nothing.
                let label = field("label").map(text);
                let mut target = scope?;
                while target.label != label {
                    target = target.outer?;
                }
                let to = match kind {
                    "continue_statement" => To::Line(target.continues?),
                    _ => target.breaks,
                };
                self.step(at, to)?;
            }
            _ => {
                let completes = simple(kind)?;
                self.continues(at + 1..=last_line(node))?;
                if !self.cx.settled(node, skippable) {
                    return None;
                }
                if completes {
                    self.step(at, next)?;
                }
            }
        }
        Some(To::Line(at))
    }
}
