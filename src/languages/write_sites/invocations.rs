//! Where a formal may be bound (FEEDS certificate, track stmt-span S0a, #1093). A formal's value
//! is an argument (or the receiver) of a call of its callable; which call that is cannot be told
//! from syntax (a stored literal, an alias, a callback passed beside its arguments, recursion). So
//! a token is a CANDIDATE for every formal of its owner when it lies in the arguments or the callee
//! of a call (or a decorator expression) with no callable literal in between, unless every such
//! call's callee is itself a literal: that call binds only that literal's formals. For a method
//! (a Python `def` directly in a class body, a Go method's receiver), reading a member binds the
//! receiver too (a bound method, a Go method value, a Python property), so a member's object is a
//! candidate as well. Implicit protocol calls (operators, iteration, context managers) are out of
//! model, as for `Exact`.
use super::Table;
use std::ops::Range;
use tree_sitter::Node;

#[derive(Debug, Clone, Default)]
struct Region {
    /// Some enclosing call's callee is not a literal: it may invoke any callable.
    open: bool,
    /// Node ids of the literal callees of the enclosing calls.
    literals: Vec<usize>,
    /// Inside a member's object.
    member: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Invocations {
    /// Every leaf-kind token inside a call or member region, in source order.
    tokens: Vec<(Range<usize>, Region)>,
}

fn peel(mut node: Node<'_>) -> Node<'_> {
    while matches!(node.kind(), "parenthesized_expression") && node.named_child_count() == 1 {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

impl Invocations {
    pub(crate) fn of(table: &Table, root: Node<'_>, source: &[u8]) -> Self {
        let _ = source;
        let mut out = Invocations::default();
        out.walk(table, root, Region::default());
        out
    }

    fn walk(&mut self, table: &Table, node: Node<'_>, region: Region) {
        if table.literals.contains(&node.kind()) {
            // A callable literal's body runs when it is called: nothing in it is an argument here.
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                self.walk(table, child, Region::default());
            }
            return;
        }
        if table.leaf_class(node.kind()).is_some() && node.is_named() {
            if region.open || !region.literals.is_empty() || region.member {
                self.tokens
                    .push((node.start_byte()..node.end_byte(), region.clone()));
            }
            return;
        }
        let call = table
            .calls
            .iter()
            .find(|(kind, _, _)| *kind == node.kind())
            .copied();
        let member = table
            .members
            .iter()
            .find(|(kind, _)| *kind == node.kind())
            .map(|(_, field)| *field);
        let implicit = table.implicit_calls.contains(&node.kind());
        let callee_literal = call
            .and_then(|(_, callee, _)| node.child_by_field_name(callee))
            .map(peel)
            .filter(|c| table.literals.contains(&c.kind()))
            .map(|c| c.id());
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                let field = cursor.field_name();
                let mut inner = region.clone();
                if let Some((_, callee, arguments)) = call {
                    if field == Some(callee) || field == Some(arguments) {
                        match callee_literal {
                            Some(id) => inner.literals.push(id),
                            None => inner.open = true,
                        }
                    }
                }
                if implicit && child.is_named() {
                    inner.open = true;
                }
                if member.is_some() && field == member {
                    inner.member = true;
                }
                self.walk(table, child, inner);
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    /// The candidate token spans inside `region` for the formals of `callable` (`method`: also
    /// member objects).
    pub(crate) fn candidates(
        &self,
        region: &Range<usize>,
        callable: usize,
        method: bool,
    ) -> Vec<(Range<usize>, &'static str)> {
        let from = self.tokens.partition_point(|(t, _)| t.start < region.start);
        self.tokens[from..]
            .iter()
            .take_while(|(t, _)| t.start < region.end)
            .filter(|(t, r)| {
                t.end <= region.end
                    && (r.open || r.literals.contains(&callable) || (method && r.member))
            })
            .map(|(t, _)| (t.clone(), super::UNKNOWN_CALL_ARGUMENT))
            .collect()
    }
}

/// The arguments of the call whose callee expression holds `literal` (through any expression,
/// never through another literal, a call's arguments or a statement): the literal may be called
/// there with them.
pub(crate) fn called_with<'t>(table: &Table, literal: Node<'t>) -> Option<Node<'t>> {
    let mut child = literal;
    let mut parent = literal.parent()?;
    loop {
        if let Some((_, callee, arguments)) = table
            .calls
            .iter()
            .find(|(kind, _, _)| *kind == parent.kind())
        {
            if parent.child_by_field_name(callee).map(|c| c.id()) == Some(child.id()) {
                return parent.child_by_field_name(arguments);
            }
            return None;
        }
        if table.literals.contains(&parent.kind()) {
            return None;
        }
        match table.class_of(parent.kind()) {
            Some(super::KindClass::Value | super::KindClass::Deferred) => {}
            _ => return None,
        }
        child = parent;
        parent = parent.parent()?;
    }
}
