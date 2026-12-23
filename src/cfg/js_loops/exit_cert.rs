//! When a constant-true loop's header exit may be left out (#797, fold 1 of #1096): one positive certificate,
//! asked by the rewrite (`analyze`) and by the completion rules (`completions`) alike.
//!
//! The header -> `after(loop)` exit of a constant-true loop is a route no execution takes, but on this CFG it
//! also stands in for every real route through or beside the loop that the CFG does not carry. It is left out
//! only when nothing depends on it: in the owner's top-level statement that holds the loop, every form is routed
//! (`routed`), every jump has its edge (`jump_routed`) and no node kills a value that an execution of the node
//! may keep (`settled`). A loop the certificate does not cover keeps the exit, which is main's answer.
use super::{const_true, is_loop, is_skipped, line, Cx, Next};
use tree_sitter::Node;

/// A statement that is one CFG node and no jump inside the owner.
fn is_simple(kind: &str) -> bool {
    matches!(
        kind,
        "expression_statement"
            | "lexical_declaration"
            | "variable_declaration"
            | "return_statement"
            | "throw_statement"
    )
}

impl<'a, 'tree> Cx<'a, 'tree> {
    /// Whether `node`'s header (a `do`'s condition) never exits: its test is certified constant-true and the
    /// owner's top-level statement that holds it is routed throughout. The whole statement, not the loop alone: a
    /// route that never enters the loop (a sibling arm, a jump beside it) may be drawn only through the loop's
    /// exit. The body must hold a statement: its header -> body edge keeps the owner's CFG non-empty, without
    /// which reaching definitions refuses the owner (`NoCfgEdges`).
    pub(super) fn never_exits(&self, node: Node<'tree>) -> bool {
        const_true::is_constant_true(&self.parsed.source, node)
            && node
                .child_by_field_name("body")
                .is_some_and(|body| !Self::is_empty_body(body))
            && self
                .top_statement(node)
                .is_some_and(|top| self.routed(top, 0, node))
    }

    /// The statement of the owner's body that holds `node`, or `None` when an `else` arm on the way follows a
    /// first arm that is empty or ends in a compound statement: the builder draws that arm's exits into the
    /// `else` arm instead of past it.
    fn top_statement(&self, node: Node<'tree>) -> Option<Node<'tree>> {
        let mut at = node;
        loop {
            let parent = at.parent()?;
            if parent.id() == self.body.id() {
                return Some(at);
            }
            if parent.kind() == "if_statement" {
                let then = parent.child_by_field_name("consequence")?;
                if then.id() != at.id() && !Self::ends_simply(then) {
                    return None;
                }
            }
            at = parent;
        }
    }

    /// Whether an `if` arm ends in a statement with one exit, its own edge.
    fn ends_simply(arm: Node<'tree>) -> bool {
        let last = match arm.kind() {
            "statement_block" => Self::last_statement(arm),
            _ => Some(arm),
        };
        last.is_some_and(|s| {
            is_simple(s.kind()) || matches!(s.kind(), "break_statement" | "continue_statement")
        })
    }

    /// Whether the generic builder and this module draw every route through the statement `node`: a closed list
    /// of forms. Not on it: a `switch` (no case dispatch: a non-first case, and what follows a `switch` left
    /// through one, has no incoming edge), `with`, `try`, a parse error, and a `for`..`in`/`of` whose head
    /// writes a variable that outlives it (the header node writes it even when the iterator is empty or
    /// exhausted).
    /// `guard` is the line of the innermost `if` holding `node` in an arm: a statement on that line shares the
    /// `if`'s node and may be skipped although the node runs. `forever` is the loop whose exit is in question.
    fn routed(&self, node: Node<'tree>, guard: usize, forever: Node<'tree>) -> bool {
        let skippable = line(node) == guard;
        let field = |name: &str| node.child_by_field_name(name);
        let kind = node.kind();
        match kind {
            "statement_block" | "else_clause" => {
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                // The builder joins statements by line: one that starts on the line where the one before it
                // ends has no edge from that one's other exits.
                let own_lines = children.windows(2).all(|w| {
                    w[0].kind() == "comment" || w[0].end_position().row < w[1].start_position().row
                });
                own_lines && children.into_iter().all(|c| self.routed(c, guard, forever))
            }
            "if_statement" => {
                let (Some(then), alternative) = (field("consequence"), field("alternative")) else {
                    return false;
                };
                // An empty arm beside another arm gets no edge from the `if` to what follows it.
                let arms_drawn = alternative.is_none_or(|alt| {
                    !Self::is_empty_body(then)
                        && Self::last_statement(alt).is_some_and(|s| !Self::is_empty_body(s))
                });
                arms_drawn
                    && field("condition").is_some_and(|c| self.settled(c, skippable))
                    && self.routed(then, line(node), forever)
                    && alternative.is_none_or(|alt| self.routed(alt, line(node), forever))
            }
            "labeled_statement" => {
                field("body").is_some_and(|body| self.routed(body, guard, forever))
            }
            kind if is_loop(kind) => {
                let Some(body) = field("body") else {
                    return false;
                };
                // The update shares the header node and is skipped when the body never runs. The header of a loop
                // that holds `forever` is passed on the way to its exit, so that exit never led round the write.
                let holds = node.byte_range().contains(&forever.start_byte());
                let update_settled = holds
                    || self.update_stays_in_header(node)
                    || field("increment").is_none_or(|u| self.settled(u, true));
                let mut cursor = node.walk();
                update_settled
                    && (kind != "for_in_statement" || Self::binds_afresh(node))
                    && node
                        .named_children(&mut cursor)
                        .all(|c| c.id() == body.id() || self.settled(c, skippable))
                    && self.routed(body, guard, forever)
            }
            "break_statement" | "continue_statement" => self.jump_routed(node),
            kind if is_simple(kind) => self.settled(node, skippable),
            _ => is_skipped(kind),
        }
    }

    /// Whether a jump gets its edge: it is inside a loop (jumps are drawn for loop trees only: a `break` out of a
    /// labeled block outside every loop has none), its label is spelled plainly (labels are compared as written)
    /// and resolves (a `continue` through stacked labels has no target here), and its arrival is known.
    fn jump_routed(&self, jump: Node<'tree>) -> bool {
        let plain = jump
            .child_by_field_name("label")
            .is_none_or(|l| !self.parsed.source[l.byte_range()].contains('\\'));
        let is_continue = jump.kind() == "continue_statement";
        let Some((target, false)) = self.target(jump, is_continue) else {
            return false;
        };
        let arrives = if is_continue {
            self.continue_point(target).is_some()
        } else {
            !matches!(self.after(target), Next::Unknown)
        };
        plain && arrives && self.in_loop(jump)
    }

    fn in_loop(&self, node: Node<'tree>) -> bool {
        let mut at = node.parent();
        while let Some(n) = at.filter(|n| n.id() != self.body.id()) {
            if is_loop(n.kind()) {
                return true;
            }
            at = n.parent();
        }
        false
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

    /// Whether a `?.` stands in the chain up to `node`'s arguments or index.
    fn optional(node: Node<'tree>) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            let mut cursor = n.walk();
            if n.children(&mut cursor)
                .any(|c| c.kind() == "optional_chain")
            {
                return true;
            }
            at = n
                .child_by_field_name("function")
                .or_else(|| n.child_by_field_name("object"));
        }
        false
    }
}
