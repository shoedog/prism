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
//! * every kill reaching definitions has in the statement (`kills_of`: the producer's recorded defs, those of nested
//!   callables included, and the write census's sites) is on the closed accept list (`accept`): a write of a plain
//!   name or a static member chain that every execution of its node performs, or a loop header's (an exhausted
//!   iterator binds no name; an update admits only the loops inside its `for`). The exit also led round every other
//!   kill, so one kill off the list refuses the statement. Do not list refused forms here. A property is storage:
//!   getters, setters, Proxies, frozen properties and accessor-backed globals are out of model, as for `Exact`.
//!
//! A loop the certificate does not cover keeps the exit, which is main's answer. The statement is walked once,
//! whatever number of loops it holds.
use super::{const_true, is_loop, is_skipped, line, Cx, Next, Tree};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cfg::js_ownership::Emit;
use crate::cfg::{span_of, ArmProvenance, EdgeOrigin, EdgeSink, UNKNOWN_FROM_ARM, UNKNOWN_TO_ARM};
use crate::js_write_census::{completion::access_path, tables::Tables, walk::census_with};
use std::cell::OnceCell;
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
    let kills = OnceCell::new();
    let mut judged: BTreeMap<usize, Option<Vec<Range<usize>>>> = BTreeMap::new();
    for tree in trees {
        let Some(top) = cx.top_statement(tree.loops[0].node) else {
            continue;
        };
        let updates = judged
            .entry(top.id())
            .or_insert_with(|| cx.certify(top, &drawn, &kills, owner));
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
    /// The kills on the accept list, by the start of the target: its end and what it names.
    accepted: BTreeMap<usize, (usize, AccessPath)>,
    /// The accepted names that live in a block or a loop only, with its span.
    scoped: Vec<(String, Range<usize>)>,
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
        kills: &OnceCell<Option<Vec<(Range<usize>, AccessPath)>>>,
        owner: Node<'_>,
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
            accepted: BTreeMap::new(),
            scoped: Vec::new(),
            lines: BTreeMap::new(),
        };
        flow.statement(top, next, (0, 0), None)?;
        // A parameter's def stands on the owner's first line.
        if !flow.any_edge || line(top) == line(owner) {
            return None;
        }
        let kills = kills
            .get_or_init(|| kills_of(self.parsed, owner))
            .as_ref()?;
        let mut here = kills
            .iter()
            .filter(|(at, _)| top.start_byte() <= at.start && at.end <= top.end_byte());
        let listed = here.all(|(at, path)| {
            let listed = flow.accepted.get(&at.start);
            listed.is_some_and(|(end, place)| (*end, place) == (at.end, path))
        });
        // Reaching definitions cannot always tell a block's own name from an outer one of the same spelling.
        let apart = flow.scoped.iter().all(|(name, scope)| {
            let mut same = kills.iter().filter(|(_, path)| path.base == *name);
            same.all(|(at, _)| scope.contains(&at.start))
        });
        (listed && apart).then_some(flow.updates)
    }
}

/// The arithmetic assignment operators: the write is performed whenever the assignment is evaluated.
const ARITHMETIC: [&str; 12] = [
    "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=",
];

/// The place an execution of `target` names: a name, or a member chain from a name or `this` with no computed part.
fn place(parsed: &ParsedFile, target: Node<'_>) -> Option<AccessPath> {
    let text = |n: Node<'_>| parsed.source[n.byte_range()].to_string();
    let (mut at, mut fields) = (target, Vec::new());
    while at.kind() == "member_expression" {
        let property = at.child_by_field_name("property")?;
        if property.kind() != "property_identifier" || at.named_child_count() != 2 {
            return None;
        }
        fields.push(text(property));
        at = at.child_by_field_name("object")?;
    }
    fields.reverse();
    let named = at.kind() == "identifier" || at.kind() == "this" && !fields.is_empty();
    named.then(|| AccessPath::with_fields(text(at), fields))
}

/// Every kill reaching definitions can have in `owner`, by the bytes of its target: the defs the producer records
/// (it takes a nested callable's for the owner's; alias twins never kill) and every site of the census, which holds
/// its kill-only defs and the declarations. `None` when the census refuses the owner.
fn kills_of(parsed: &ParsedFile, owner: Node<'_>) -> Option<Vec<(Range<usize>, AccessPath)>> {
    let census = census_with(parsed, Tables::shared(), owner, false);
    if census.refused() {
        return None;
    }
    let (first, last) = parsed.node_line_range(&owner);
    let recorded = parsed.assignment_lvalue_spans_on_lines(&owner, &(first..=last).collect());
    let sites = census.sites.iter();
    let written = sites.map(|s| (s.target_start..s.target_end, access_path(&s.path)));
    Some(
        recorded
            .into_iter()
            .map(|s| (s.start_byte..s.end_byte, s.path))
            .chain(written)
            .collect(),
    )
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

    /// Accepts the write that is the whole of `expression`: `x = v`, `x += v`, `x++`, in parentheses or not.
    fn accept_write(&mut self, expression: Node<'tree>) {
        let mut at = expression;
        while let ("parenthesized_expression", Some(inner)) = (at.kind(), at.named_child(0)) {
            at = inner;
        }
        let field = |name: &str| at.child_by_field_name(name);
        let operator = field("operator").map(|o| &self.cx.parsed.source[o.byte_range()]);
        let target = match at.kind() {
            "assignment_expression" => field("left"),
            "augmented_assignment_expression"
                if operator.is_some_and(|o| ARITHMETIC.contains(&o)) =>
            {
                field("left")
            }
            "update_expression" => field("argument"),
            _ => None,
        };
        if let Some(target) = target {
            self.accept(target);
        }
    }

    /// Accepts the writes of a one-node statement that every execution of it performs: the write that is the whole
    /// expression statement, each `name = value` of a declaration, and `let name;`, which stores `undefined` in a
    /// fresh binding each time (`var name;` stores nothing).
    fn accept_statement(&mut self, node: Node<'tree>) {
        let mut cursor = node.walk();
        let children: Vec<_> = node.named_children(&mut cursor).collect();
        match node.kind() {
            "expression_statement" => children.into_iter().for_each(|c| self.accept_write(c)),
            "lexical_declaration" | "variable_declaration" => {
                let word = node.child_by_field_name("kind").map(|k| k.byte_range());
                let word = word.map(|k| &self.cx.parsed.source[k]);
                for declarator in children {
                    let field = |name: &str| declarator.child_by_field_name(name);
                    let Some(name) = field("name") else { continue };
                    if field("value").is_some() || word == Some("let") {
                        self.accept(name);
                        if let ("lexical_declaration", Some(scope)) = (node.kind(), node.parent()) {
                            self.scope(name, scope);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Accepts the names the head of the `for`..`in`/`of` loop `of` binds afresh: they write no name that outlives
    /// it. A default or a computed key in the pattern is an expression of its own, whose writes stay off the list.
    fn accept_fresh(&mut self, pattern: Node<'tree>, of: Node<'tree>) {
        match pattern.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                let name = self.cx.parsed.source[pattern.byte_range()].to_string();
                let name = (pattern.end_byte(), AccessPath::simple(name));
                self.accepted.insert(pattern.start_byte(), name);
                self.scope(pattern, of);
            }
            "array_pattern" | "object_pattern" | "rest_pattern" => {
                let mut cursor = pattern.walk();
                let parts: Vec<_> = pattern.named_children(&mut cursor).collect();
                parts.into_iter().for_each(|p| self.accept_fresh(p, of));
            }
            "pair_pattern" => {
                if let Some(value) = pattern.child_by_field_name("value") {
                    self.accept_fresh(value, of);
                }
            }
            _ => {}
        }
    }

    fn scope(&mut self, name: Node<'tree>, scope: Node<'tree>) {
        let name = self.cx.parsed.source[name.byte_range()].to_string();
        self.scoped.push((name, scope.byte_range()));
    }

    fn accept(&mut self, target: Node<'tree>) {
        if let Some(place) = place(self.cx.parsed, target) {
            let place = (target.end_byte(), place);
            self.accepted.insert(target.start_byte(), place);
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
    /// no rule for a `switch`, `with`, `try` or a parse error. On the way it accepts the writes that every execution
    /// of their node performs. The head of a `for`..`in`/`of` that writes a variable outliving it is not one: the
    /// header node writes it even when the iterator is empty or exhausted.
    /// `above`: the line of the innermost `if` or loop that may skip `node`, and the id of the statement holding it.
    /// Statements that share a line share a node. That is read rightly only when they start there and each is held by
    /// the one before it; one that a test skips gets no accepted write (`skippable`). Any other two on a line refuse.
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
                if let (Some(left), Some("let" | "const")) =
                    (field("left"), field("kind").map(text))
                {
                    self.accept_fresh(left, node);
                }
                if let (Some(update), false) = (field("increment"), skippable) {
                    self.accept_write(update);
                    // It shares the header node and is skipped when the body never runs.
                    if !self.cx.update_stays_in_header(node) {
                        self.updates.push(node.byte_range());
                    }
                }
                let mut cursor = node.walk();
                let parts: Vec<_> = node
                    .named_children(&mut cursor)
                    .filter(|c| c.id() != body.id() && c.kind() != "comment")
                    .collect();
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
                if !skippable {
                    self.accept_statement(node);
                }
                if completes {
                    self.step(at, next)?;
                }
            }
        }
        Some(To::Line(at))
    }
}
