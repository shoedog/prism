//! When a constant-true loop's header exit may be left out (#797, fold 1 of #1096): one positive certificate,
//! asked by the rewrite (`analyze`) and by the completion rules (`completions`) alike.
//!
//! The header -> `after(loop)` exit of a constant-true loop is a route no execution takes, but on this CFG it
//! also stands in for every real way through the loop that the CFG does not carry. It is left out only when
//! nothing depends on it: every statement form in the body is routed (`routed`), every jump has its edge
//! (`jump_routed`) and no node kills a value that an execution of the node may keep (`settled`). A loop the
//! certificate does not cover keeps the exit, which is main's answer.
use super::{const_true, is_loop, is_skipped, line, Cx, Next};
use tree_sitter::Node;

impl<'a, 'tree> Cx<'a, 'tree> {
    /// Whether `node`'s header (a `do`'s condition) never exits: its test is certified constant-true and every
    /// way out is a jump the CFG carries. The body must hold a statement: its header -> body edge keeps the
    /// owner's CFG non-empty, without which reaching definitions refuses the owner (`NoCfgEdges`). A loop inside
    /// a `switch` keeps its exit: without case dispatch it is the only route to the cases after the loop's.
    pub(super) fn never_exits(&self, node: Node<'tree>) -> bool {
        const_true::is_constant_true(&self.parsed.source, node)
            && !self.in_switch(node)
            && node
                .child_by_field_name("body")
                .is_some_and(|body| !Self::is_empty_body(body) && self.routed(body, 0))
    }

    /// Whether a `switch` of the owner encloses `node`.
    fn in_switch(&self, node: Node<'tree>) -> bool {
        let mut at = node.parent();
        while let Some(n) = at.filter(|n| n.id() != self.body.id()) {
            if n.kind() == "switch_statement" {
                return true;
            }
            at = n.parent();
        }
        false
    }

    /// Whether the generic builder and this module draw every route through the statement `node`: a closed list
    /// of forms. Not on it: a `switch` (no case dispatch: a non-first case, and what follows a `switch` left
    /// through one, has no incoming edge), `with`, `try`, a parse error, and a `for`..`in`/`of` whose head
    /// writes a variable that outlives it (the header node writes it even when the iterator is empty).
    /// `guard` is the line of the innermost `if` holding `node` in an arm: a statement on that line shares the
    /// `if`'s node and may be skipped although the node runs.
    fn routed(&self, node: Node<'tree>, guard: usize) -> bool {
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
                own_lines && children.into_iter().all(|c| self.routed(c, guard))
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
                    && self.routed(then, line(node))
                    && alternative.is_none_or(|alt| self.routed(alt, line(node)))
            }
            "labeled_statement" => field("body").is_some_and(|body| self.routed(body, guard)),
            kind if is_loop(kind) => {
                let Some(body) = field("body") else {
                    return false;
                };
                // The update shares the header node and is skipped when the body never runs.
                let update_settled = self.update_stays_in_header(node)
                    || field("increment").is_none_or(|u| self.settled(u, true));
                let mut cursor = node.walk();
                update_settled
                    && (kind != "for_in_statement" || Self::binds_afresh(node))
                    && node
                        .named_children(&mut cursor)
                        .all(|c| c.id() == body.id() || self.settled(c, skippable))
                    && self.routed(body, guard)
            }
            "break_statement" | "continue_statement" => self.jump_routed(node),
            "expression_statement"
            | "lexical_declaration"
            | "variable_declaration"
            | "return_statement"
            | "throw_statement" => self.settled(node, skippable),
            _ => is_skipped(kind),
        }
    }

    /// Whether a jump gets every edge it needs: its label is spelled plainly and resolves (labels are compared
    /// as written, and a `continue` through stacked labels has no target here), its arrival is known, and a
    /// `break` does not end an iteration of a `for`..`in`/`of` whose head writes a variable that outlives it:
    /// such a break reaches only the header, whose write is not performed when the iterator is exhausted.
    fn jump_routed(&self, jump: Node<'tree>) -> bool {
        let is_continue = jump.kind() == "continue_statement";
        if jump
            .child_by_field_name("label")
            .is_some_and(|l| self.parsed.source[l.byte_range()].contains('\\'))
        {
            return false;
        }
        let Some((target, false)) = self.target(jump, is_continue) else {
            return false;
        };
        match self.after(target) {
            Next::Unknown => false,
            Next::Line(to) if !is_continue => !self.ends_rebinding_iteration(target, to),
            _ => !is_continue || self.continue_point(target).is_some(),
        }
    }

    /// Whether reaching line `to` from the end of `node` ends an iteration of an enclosing `for`..`in`/`of`
    /// that does not bind afresh.
    fn ends_rebinding_iteration(&self, node: Node<'tree>, to: usize) -> bool {
        let mut at = node.parent();
        while let Some(n) = at.filter(|n| n.id() != self.body.id()) {
            if n.kind() == "for_in_statement" && line(n) == to {
                return !Self::binds_afresh(n);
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
