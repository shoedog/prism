//! The owner certificate of a JS/TS/TSX function and the graph it proves (Refs #1092, slice J1a).
//!
//! A certified owner has a control-flow graph read off its syntax. A node is a disjoint BYTE range, not a
//! line: a simple statement, one declarator, the condition of an `if`, the value of a `switch`, one `case`
//! test. Every edge is a transfer the language makes, every test being free, and no transfer is missing but
//! the ones that leave the function (an exception does, since a certified owner has no `try`). The list of
//! statement kinds is closed: what is not named here refuses the owner, never gets a guessed successor.
//! - a `case` test is on the false exit of the one before; it leads to its clause; after the last test comes
//!   `default`, wherever it stands, or the end; a clause falls into the next one;
//! - a label is the target of `break name`;
//! - `return` and `throw` have no successor;
//! - a comment, a type-only declaration, `;` and a nested function declaration make no node.
//!
//! An owner is refused with one reason, the first of: `expression_body`, `syntax_error`, `dynamic_scope`
//! (`eval`, `with`, mapped `arguments`, escaped names), then the first in source order of `loop`, `try`,
//! `literal_test`, `enum`, `namespace`, `static_block`, `jump` (a `break` or `continue` without a target),
//! `debugger`, `unknown_statement`; then the limits `too_deep` and `too_many_nodes`. Nested functions are
//! owners of their own: nothing in them refuses this one.
use super::js_loops::const_true::number_is_zero;
use crate::ast::{JsBindingCache, ParsedFile, Walk};
use crate::data_flow::js_owner_has_dynamic_scope;
use tree_sitter::Node;

/// The node that stands for the function's entry, where the formals are bound.
pub(crate) const ENTRY: usize = 0;

/// Statements within statements that the graph builder follows; an `else if` chain counts once.
const MAX_DEPTH: usize = 200;
const MAX_SYNTAX_NODES: usize = 65_536;
const MAX_SYNTAX_DEPTH: usize = 512;

/// The bytes a node runs. The entry runs none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JsNode {
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Debug)]
pub(crate) struct JsGraph {
    /// The entry, then the nodes: a `switch` lists its value, its `case` tests, then its clauses.
    pub(crate) nodes: Vec<JsNode>,
    /// Per node, its successors, ascending.
    pub(crate) successors: Vec<Vec<usize>>,
    /// (start, end, node) of every node but the entry, by start.
    places: Vec<(usize, usize, usize)>,
}

impl JsGraph {
    /// The node that runs the syntax at `byte`.
    pub(crate) fn node_at(&self, byte: usize) -> Option<usize> {
        let after = self.places.partition_point(|&(start, ..)| start <= byte);
        let &(_, end, node) = self.places.get(after.checked_sub(1)?)?;
        (byte < end).then_some(node)
    }
}

/// The certified graph of `owner`, or the first reason against it.
pub(crate) fn certify(
    parsed: &ParsedFile,
    owner: Node<'_>,
    max_nodes: usize,
) -> Result<JsGraph, &'static str> {
    let body = owner
        .child_by_field_name("body")
        .filter(|body| body.kind() == "statement_block")
        .ok_or("expression_body")?;
    if owner.has_error() {
        return Err("syntax_error");
    }
    if owner.descendant_count() > MAX_SYNTAX_NODES || syntax_too_deep(owner) {
        return Err("too_much_syntax");
    }
    if js_owner_has_dynamic_scope(parsed, owner) {
        return Err("dynamic_scope");
    }
    if let Some(reason) = first_offence(parsed, owner, body) {
        return Err(reason);
    }
    let mut builder = Builder {
        parsed,
        graph: JsGraph {
            nodes: vec![JsNode {
                start: owner.start_byte(),
                end: owner.start_byte(),
            }],
            successors: vec![Vec::new()],
            places: Vec::new(),
        },
        targets: Vec::new(),
        max_nodes,
        depth: 0,
    };
    builder.statement(body, vec![ENTRY])?;
    let mut graph = builder.graph;
    for successors in &mut graph.successors {
        successors.sort_unstable();
        successors.dedup();
    }
    graph.places.sort_unstable();
    Ok(graph)
}

fn syntax_too_deep(owner: Node<'_>) -> bool {
    let mut pending = vec![(owner, 0)];
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_SYNTAX_DEPTH {
            return true;
        }
        let mut cursor = node.walk();
        let in_else = node.kind() == "else_clause";
        pending.extend(node.named_children(&mut cursor).map(|child| {
            // The graph builder traverses an else-if chain as a single branch.
            let nested =
                child.kind() != "else_clause" && !(in_else && child.kind() == "if_statement");
            (child, depth + usize::from(nested))
        }));
    }
    false
}

/// The first statement or construct of the owner's own code, in source order, that refuses it.
fn first_offence(parsed: &ParsedFile, owner: Node<'_>, body: Node<'_>) -> Option<&'static str> {
    let functions = parsed.language.callable_boundary_node_types();
    // Preorder: a node comes before what it holds and before what follows it.
    let mut pending = vec![body];
    pending.extend(owner.child_by_field_name("parameters"));
    while let Some(node) = pending.pop() {
        if parsed.language.is_erased_type_boundary(node) {
            continue;
        }
        if let Some(reason) = offence(parsed, owner, node) {
            return Some(reason);
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node
            .named_children(&mut cursor)
            .filter(|child| !functions.contains(&child.kind()))
            .collect();
        pending.extend(children.into_iter().rev());
    }
    None
}

fn offence(parsed: &ParsedFile, owner: Node<'_>, node: Node<'_>) -> Option<&'static str> {
    match node.kind() {
        "for_statement" | "for_in_statement" | "while_statement" | "do_statement" => Some("loop"),
        "try_statement" => Some("try"),
        "with_statement" => Some("dynamic_scope"),
        "if_statement" | "ternary_expression"
            if node
                .child_by_field_name("condition")
                .is_some_and(|test| is_constant(parsed, test)) =>
        {
            Some("literal_test")
        }
        "binary_expression" if skips_logical_operand(parsed, node) => Some("literal_test"),
        "enum_declaration" => Some("enum"),
        "internal_module" | "module" => Some("namespace"),
        "class_static_block" => Some("static_block"),
        "break_statement" | "continue_statement" if !has_target(parsed, owner, node) => {
            Some("jump")
        }
        "debugger_statement" if in_statement_position(node) => Some("debugger"),
        kind if in_statement_position(node) && !is_known_statement(kind) => {
            Some("unknown_statement")
        }
        _ => None,
    }
}

/// The statement kinds with a rule, of the graph or of a refusal above.
fn is_known_statement(kind: &str) -> bool {
    matches!(
        kind,
        "expression_statement"
            | "return_statement"
            | "throw_statement"
            | "lexical_declaration"
            | "variable_declaration"
            | "if_statement"
            | "switch_statement"
            | "labeled_statement"
            | "statement_block"
            | "break_statement"
            | "continue_statement"
            | "empty_statement"
            | "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "ambient_declaration"
            | "function_signature"
            | "for_statement"
            | "for_in_statement"
            | "while_statement"
            | "do_statement"
            | "try_statement"
            | "enum_declaration"
    )
}

fn in_statement_position(node: Node<'_>) -> bool {
    if node.is_extra() {
        return false;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    let is = |field| parent.child_by_field_name(field) == Some(node);
    match parent.kind() {
        "statement_block" | "else_clause" => true,
        "switch_case" => !is("value"),
        "switch_default" => true,
        "if_statement" => is("consequence"),
        "labeled_statement" => is("body"),
        _ => false,
    }
}

/// A `break` needs a `switch` or loop around it, or the label it names; a `continue` needs a loop, which
/// refuses the owner before it is reached.
fn has_target(parsed: &ParsedFile, owner: Node<'_>, jump: Node<'_>) -> bool {
    if jump.kind() == "continue_statement" {
        return false;
    }
    let label = jump.child_by_field_name("label");
    let mut ancestors = std::iter::successors(jump.parent(), Node::parent)
        .take_while(|node| node.id() != owner.id());
    ancestors.any(|node| match label {
        Some(name) => {
            node.kind() == "labeled_statement"
                && node
                    .child_by_field_name("label")
                    .is_some_and(|l| parsed.node_text(&l) == parsed.node_text(&name))
        }
        None => node.kind() == "switch_statement",
    })
}

fn is_constant(parsed: &ParsedFile, test: Node<'_>) -> bool {
    constant_test(parsed, test).is_some()
}

/// A constant left operand matters here if the right operand can be made unreachable.
fn skips_logical_operand(parsed: &ParsedFile, node: Node<'_>) -> bool {
    let operator = node.child_by_field_name("operator").map(|op| op.kind());
    let Some(operator @ ("&&" | "||")) = operator else {
        return false;
    };
    let left = node
        .child_by_field_name("left")
        .and_then(|left| constant_test(parsed, left));
    if matches!(
        (operator, left),
        (_, None)
            | ("&&", Some(TestValue::Truthy))
            | (
                "||",
                Some(TestValue::Falsy | TestValue::Nullish | TestValue::FalsyOrNullish)
            )
    ) {
        return false;
    }
    // Skipping unbound `undefined` cannot hide a store or a read of a local binding.
    !node
        .child_by_field_name("right")
        .is_some_and(|right| is_unbound_undefined(parsed, right))
}

fn is_unbound_undefined(parsed: &ParsedFile, node: Node<'_>) -> bool {
    if parsed.node_text(&node) != "undefined"
        || !matches!(
            parsed.js_ts_binding_walk(node, "undefined", &mut JsBindingCache::for_arg_follow()),
            Walk::Unbound
        )
    {
        return false;
    }
    // The binding walk's parameter index can miss a formal token with kind `undefined`.
    // Check the enclosing formal patterns with the BoundNames walker.
    let mut names = Vec::new();
    for scope in std::iter::successors(node.parent(), Node::parent) {
        if let Some(formals) = scope
            .child_by_field_name("parameters")
            .or_else(|| scope.child_by_field_name("parameter"))
        {
            parsed.js_ts_pattern_bound_names(formals, &mut names);
        }
    }
    !names.iter().any(|name| name == "undefined")
}

#[derive(Clone, Copy)]
enum TestValue {
    Truthy,
    Falsy,
    Nullish,
    // A false condition can still have variable nullishness, e.g. x && false.
    FalsyOrNullish,
    // Keep the existing refusal for cheap forms whose polarity we don't evaluate.
    NonNullish,
    Unclassified,
}

/// Classify the test after the owner's syntax-depth check has bounded recursion.
fn constant_test(parsed: &ParsedFile, node: Node<'_>) -> Option<TestValue> {
    use TestValue::*;
    let mut cursor = node.walk();
    let mut parts = node
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra());
    let field = |name| node.child_by_field_name(name);
    let value = |child| constant_test(parsed, child);
    match node.kind() {
        "true"
        | "regex"
        | "object"
        | "array"
        | "arrow_function"
        | "function_expression"
        | "generator_function"
        | "class"
        | "new_expression" => Some(Truthy),
        "false" => Some(Falsy),
        "null" | "undefined" => Some(Nullish),
        "identifier" => match parsed.node_text(&node) {
            "undefined" => Some(Nullish),
            "NaN" => Some(Falsy),
            "Infinity" => Some(Truthy),
            _ => None,
        },
        "number" => Some(match number_is_zero(parsed.node_text(&node)) {
            Some(true) => Falsy,
            Some(false) => Truthy,
            None => NonNullish,
        }),
        "string" | "template_string" => {
            let mut substitution = false;
            for part in parts {
                match part.kind() {
                    "string_fragment" => return Some(Truthy),
                    "escape_sequence"
                        if !matches!(
                            parsed.node_text(&part).chars().nth(1),
                            Some('\n' | '\r' | '\u{2028}' | '\u{2029}')
                        ) =>
                    {
                        return Some(Truthy);
                    }
                    "template_substitution" => substitution = true,
                    _ => {}
                }
            }
            (!substitution).then_some(Falsy)
        }
        "parenthesized_expression"
        | "non_null_expression"
        | "as_expression"
        | "satisfies_expression" => parts.next().and_then(value),
        "type_assertion" | "sequence_expression" => parts.last().and_then(value),
        "unary_expression" => match parsed.node_text(&field("operator")?) {
            "void" => Some(Nullish),
            "typeof" => Some(Truthy),
            "!" => Some(match value(field("argument")?)? {
                Truthy => Falsy,
                Falsy | Nullish | FalsyOrNullish => Truthy,
                NonNullish | Unclassified => NonNullish,
            }),
            _ => value(field("argument")?).map(|_| NonNullish),
        },
        "binary_expression" => {
            let operator = parsed.node_text(&field("operator")?);
            if !matches!(operator, "&&" | "||" | "??") {
                return None;
            }
            let left = field("left").and_then(value);
            let right = field("right").and_then(value);
            match (operator, left, right) {
                ("&&", Some(Falsy | Nullish | FalsyOrNullish), _) => left,
                ("&&", Some(Truthy), _) => right,
                ("&&", _, Some(Falsy | Nullish | FalsyOrNullish)) => Some(FalsyOrNullish),
                ("||" | "??", Some(Nullish), _) | ("||", Some(Falsy | FalsyOrNullish), _) => right,
                ("||", Some(Truthy), _) | ("||", _, Some(Truthy)) => Some(Truthy),
                ("??", Some(Truthy | Falsy | NonNullish), _) => left,
                ("??", Some(FalsyOrNullish), Some(Falsy)) => right,
                ("??", Some(FalsyOrNullish), Some(Nullish | FalsyOrNullish)) => left,
                ("&&" | "||", Some(NonNullish | Unclassified), _)
                | ("&&" | "||", _, Some(NonNullish | Unclassified))
                | ("??", Some(Unclassified), Some(_)) => Some(Unclassified),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A statement that `break` can leave.
struct Target<'p> {
    /// The label of a labeled statement; `None` for a `switch`.
    label: Option<&'p str>,
    breaks: Vec<usize>,
}

/// The flow of the admitted statements. A statement is entered from `from`, the nodes whose next transfer
/// reaches it, and gives back the nodes that go on behind it.
struct Builder<'p> {
    parsed: &'p ParsedFile,
    graph: JsGraph,
    targets: Vec<Target<'p>>,
    max_nodes: usize,
    depth: usize,
}

impl Builder<'_> {
    fn node(&mut self, syntax: Node<'_>, from: &[usize]) -> Result<usize, &'static str> {
        let index = self.graph.nodes.len();
        // The entry counts as a node.
        if index >= self.max_nodes {
            return Err("too_many_nodes");
        }
        let (start, end) = (syntax.start_byte(), syntax.end_byte());
        self.graph.nodes.push(JsNode { start, end });
        self.graph.successors.push(Vec::new());
        self.graph.places.push((start, end, index));
        for &previous in from {
            self.graph.successors[previous].push(index);
        }
        Ok(index)
    }

    fn statements(
        &mut self,
        list: &[Node<'_>],
        mut from: Vec<usize>,
    ) -> Result<Vec<usize>, &'static str> {
        for &statement in list {
            from = self.statement(statement, from)?;
        }
        Ok(from)
    }

    fn statement(
        &mut self,
        statement: Node<'_>,
        from: Vec<usize>,
    ) -> Result<Vec<usize>, &'static str> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("too_deep");
        }
        let after = match statement.kind() {
            "expression_statement" | "class_declaration" | "abstract_class_declaration" => {
                vec![self.node(statement, &from)?]
            }
            "return_statement" | "throw_statement" => {
                self.node(statement, &from)?;
                Vec::new()
            }
            "lexical_declaration" | "variable_declaration" => {
                let mut from = from;
                for declarator in named(statement) {
                    if declarator.kind() == "variable_declarator" {
                        from = vec![self.node(declarator, &from)?];
                    }
                }
                from
            }
            "statement_block" => self.statements(&named(statement), from)?,
            "if_statement" => self.branch(statement, from)?,
            "switch_statement" => self.switch(statement, from)?,
            "labeled_statement" => {
                let parsed = self.parsed;
                let label = statement.child_by_field_name("label");
                self.targets.push(Target {
                    label: label.map(|label| parsed_text(parsed, label)),
                    breaks: Vec::new(),
                });
                let body = statement.child_by_field_name("body");
                let mut after = match body {
                    Some(body) => self.statement(body, from)?,
                    None => from,
                };
                after.extend(self.targets.pop().map(|t| t.breaks).unwrap_or_default());
                after
            }
            "break_statement" => {
                let node = self.node(statement, &from)?;
                let label = statement.child_by_field_name("label");
                let label = label.map(|label| self.parsed.node_text(&label));
                let target = self.targets.iter_mut().rev().find(|t| t.label == label);
                target.ok_or("jump")?.breaks.push(node);
                Vec::new()
            }
            // No node: nothing runs here.
            _ => from,
        };
        self.depth -= 1;
        Ok(after)
    }

    /// An `if` with its `else if` chain: each condition leads to its arm and to what comes behind `else`.
    fn branch(
        &mut self,
        mut statement: Node<'_>,
        mut from: Vec<usize>,
    ) -> Result<Vec<usize>, &'static str> {
        let mut after = Vec::new();
        loop {
            let condition = statement.child_by_field_name("condition");
            let condition = self.node(condition.ok_or("unknown_statement")?, &from)?;
            let arm = statement.child_by_field_name("consequence");
            after.extend(self.statement(arm.ok_or("unknown_statement")?, vec![condition])?);
            from = vec![condition];
            let other = statement.child_by_field_name("alternative");
            match other.and_then(|clause| named(clause).first().copied()) {
                Some(next) if next.kind() == "if_statement" => statement = next,
                Some(next) => {
                    after.extend(self.statement(next, from)?);
                    return Ok(after);
                }
                None => {
                    after.extend(from);
                    return Ok(after);
                }
            }
        }
    }

    fn switch(
        &mut self,
        statement: Node<'_>,
        from: Vec<usize>,
    ) -> Result<Vec<usize>, &'static str> {
        let value = statement.child_by_field_name("value");
        let value = self.node(value.ok_or("unknown_statement")?, &from)?;
        let body = statement.child_by_field_name("body");
        let clauses = body.map(named).unwrap_or_default();
        // Every test first, in order: each is on the false exit of the one before.
        let mut tests = Vec::with_capacity(clauses.len());
        let mut last = value;
        for clause in &clauses {
            tests.push(match clause.child_by_field_name("value") {
                Some(test) => {
                    last = self.node(test, &[last])?;
                    Some(last)
                }
                None => None,
            });
        }
        self.targets.push(Target {
            label: None,
            breaks: Vec::new(),
        });
        let mut falls = Vec::new();
        for (clause, test) in clauses.iter().zip(tests) {
            // A clause is entered from its test, `default` from the last one; both from the clause above.
            falls.push(test.unwrap_or(last));
            let body: Vec<_> = named(*clause)
                .into_iter()
                .filter(|&child| clause.child_by_field_name("value") != Some(child))
                .collect();
            falls = self.statements(&body, falls)?;
        }
        let mut after = falls;
        after.extend(self.targets.pop().map(|t| t.breaks).unwrap_or_default());
        if !clauses
            .iter()
            .any(|clause| clause.kind() == "switch_default")
        {
            after.push(last);
        }
        Ok(after)
    }
}

fn parsed_text<'p>(parsed: &'p ParsedFile, node: Node<'_>) -> &'p str {
    &parsed.source[node.byte_range()]
}

/// The named children that are no comments.
fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

#[cfg(test)]
#[path = "js_owner_tests.rs"]
mod tests;
