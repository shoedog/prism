//! The owner certificate of a Python function and the graph it proves (Refs #1085, S4.1).
//!
//! A certified owner has a control-flow graph read off its syntax: every node is a statement or a compound
//! statement's header, every edge a transfer Python makes, and no transfer is missing but the ones that leave
//! the function (an exception does, since a certified owner has no `try` and no `with`). It is the graph of a
//! run WITH assertions (no `-O`): the test and message of an `assert` are read, and a literal `assert False`
//! or `assert 0` has no successor. Known limit: a path past that statement exists only under `-O` (the
//! shape of the standard library's `quopri.unhex`; rows `xh03` and `as01` of the fixtures) and is not in it.
//! The certificate is positive; an owner that fails one point is refused, with every reason:
//! 1. no syntax error in the function;
//! 2. every own statement is of a kind `rule` lists as admitted. The list is closed over the grammar;
//! 3. no walrus that the owner itself runs (decorators, defaults and annotations of nested functions,
//!    comprehensions and generators included; a lambda's body is not the owner's). CPython up to 3.13 runs
//!    those annotations unless the file defers them; the point does not ask which;
//! 4. no `global` or `nonlocal` of its own, no `nonlocal` in a nested function;
//! 5. `del` only of subscripts, `for` targets only of names;
//! 6. no line belongs to two statements or to a statement and the signature. A compound statement holds the
//!    lines of its header, through the end of its test or iterable;
//! 7. two nodes or more (`py_single` serves the others) and at most the caller's limit;
//! 8. no test is a constant, or has one as an operand of its `and` or `or` (`if 0`, `while not True`,
//!    `if 0 and x`): the compiler drops an arm, the operand or what follows. The tests are those of an `if`,
//!    `elif`, `while` and conditional expression, and of an `assert` with a message, which it drops for
//!    `assert True, x`. `while` admits `True` and every integer but zero, `assert` admits `False` and zero.
//!
//! Every other branch counts as possible, except that `while True` has no false exit and `assert False` does
//! not complete. Known limits: `__debug__` counts as free, since `-O` decides it; a constant operand outside
//! these tests (`y = 0 and x`, an `assert` without a message, the filter of a comprehension) is not looked for.
use crate::ast::ParsedFile;
use std::collections::BTreeSet;
use std::ops::Range;
use tree_sitter::Node;

/// The node that stands for the function's entry, where the formals are bound.
pub(crate) const ENTRY: usize = 0;

/// What a node stands for. Lines are 1-based, first and last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PyNode {
    Entry,
    /// A simple statement, a nested `def` with its decorators, or the header of an `if`, `elif`, `while` or
    /// `for`. The header of a `for` evaluates the iterable, once.
    Lines(usize, usize),
    /// The `for` on this line asks for the next element, or ends.
    Turn(usize),
    /// The `for` on this line binds its targets.
    Bind(usize),
}

/// The flow of a list of statements, entered at its top.
#[derive(Default)]
pub(crate) struct PyGraph {
    pub(crate) nodes: Vec<PyNode>,
    pub(crate) successors: Vec<Vec<usize>>,
    /// The bytes each node runs, disjoint and in source order; a nested `def`'s body belongs to none.
    places: Vec<(Range<usize>, usize)>,
}

/// Why an owner is not certified.
pub(crate) type Reasons = BTreeSet<&'static str>;

/// What the certificate says about a kind of node in a statement position.
enum Rule {
    /// One node; completes.
    Simple,
    Assert,
    /// One node; leaves the function.
    Leaves,
    Break,
    Continue,
    Branch,
    While,
    For,
    /// A nested function: one node, whose body the owner does not run.
    Def,
    Refused(&'static str),
}

/// The closed list of statement kinds (tree-sitter-python 0.23.6: 16 simple, 9 compound).
fn rule(kind: &str) -> Rule {
    match kind {
        "expression_statement"
        | "import_statement"
        | "import_from_statement"
        | "pass_statement"
        | "delete_statement" => Rule::Simple,
        "assert_statement" => Rule::Assert,
        "return_statement" | "raise_statement" => Rule::Leaves,
        "break_statement" => Rule::Break,
        "continue_statement" => Rule::Continue,
        "if_statement" => Rule::Branch,
        "while_statement" => Rule::While,
        "for_statement" => Rule::For,
        "function_definition" => Rule::Def,
        "try_statement" => Rule::Refused("try"),
        "with_statement" => Rule::Refused("with"),
        "match_statement" => Rule::Refused("match"),
        "class_definition" => Rule::Refused("class"),
        "global_statement" => Rule::Refused("global"),
        "nonlocal_statement" => Rule::Refused("nonlocal"),
        "type_alias_statement" => Rule::Refused("type_alias"),
        "future_import_statement" => Rule::Refused("future_import"),
        "print_statement" => Rule::Refused("print"),
        "exec_statement" => Rule::Refused("exec"),
        _ => Rule::Refused("unknown_statement"),
    }
}

/// The certified graph of `function` (a `function_definition`), or every reason against it.
pub(crate) fn certify(
    parsed: &ParsedFile,
    function: Node<'_>,
    max_nodes: usize,
) -> Result<PyGraph, Reasons> {
    let mut survey = Survey {
        parsed,
        reasons: Reasons::new(),
        lines: Vec::new(),
    };
    if function.has_error() {
        survey.reasons.insert("syntax_error");
    }
    survey
        .lines
        .push((line_of(function), signature_end(function)));
    let body = function.child_by_field_name("body");
    let body = body.map(named).unwrap_or_default();
    survey.suite(&body, false);
    survey.lines.sort_unstable();
    if survey.lines.windows(2).any(|w| w[0].1 >= w[1].0) {
        survey.reasons.insert("line_shared");
    }
    if survey.reasons.is_empty() {
        if survey.lines.len() <= 2 {
            survey.reasons.insert("one_node");
        } else if survey.lines.len() > max_nodes {
            survey.reasons.insert("too_many_nodes");
        }
    }
    if survey.reasons.is_empty() {
        Ok(PyGraph::of(parsed, &body))
    } else {
        Err(survey.reasons)
    }
}

/// Points 2 to 6 over the owner's statements.
struct Survey<'p> {
    parsed: &'p ParsedFile,
    reasons: Reasons,
    /// First and last line of every statement or header.
    lines: Vec<(usize, usize)>,
}

impl Survey<'_> {
    fn suite(&mut self, list: &[Node<'_>], in_loop: bool) {
        for &statement in list {
            self.statement(statement, in_loop);
        }
    }

    fn statement(&mut self, whole: Node<'_>, in_loop: bool) {
        let statement = definition(whole);
        match rule(statement.kind()) {
            Rule::Refused(reason) => {
                self.reasons.insert(reason);
            }
            Rule::Break | Rule::Continue if !in_loop => {
                self.reasons.insert("outside_loop");
            }
            Rule::Def if holds(statement, "nonlocal_statement") => {
                self.reasons.insert("nested_nonlocal");
            }
            Rule::Branch if has_a_decided_test(statement) => {
                self.reasons.insert("literal_test");
            }
            Rule::While if has_a_decided_test(statement) && !endless(self.parsed, statement) => {
                self.reasons.insert("literal_test");
            }
            Rule::Assert if drops_its_message(self.parsed, statement) => {
                self.reasons.insert("literal_test");
            }
            Rule::For
                if !statement
                    .child_by_field_name("left")
                    .is_some_and(only_names) =>
            {
                self.reasons.insert("for_target");
            }
            _ => {}
        }
        match statement.kind() {
            "delete_statement" if !deletes_only_subscripts(statement) => {
                self.reasons.insert("del_name");
            }
            "import_from_statement" if holds(statement, "wildcard_import") => {
                self.reasons.insert("star_import");
            }
            _ => {}
        }
        for (found, reason) in [
            (is_walrus as fn(Node<'_>) -> bool, "walrus"),
            (is_decided_choice, "literal_test"),
        ] {
            if runs(whole, found) {
                self.reasons.insert(reason);
            }
        }
        self.lines.push((line_of(whole), header_end(whole)));
        let in_loop = in_loop || matches!(rule(statement.kind()), Rule::While | Rule::For);
        self.suites(statement, in_loop);
    }

    /// The suites under a compound statement, with the headers in between.
    fn suites(&mut self, statement: Node<'_>, in_loop: bool) {
        if matches!(statement.kind(), "function_definition" | "class_definition") {
            return;
        }
        for child in named(statement) {
            match child.kind() {
                // The block of a `match` holds its clauses.
                "block" if statement.kind() == "match_statement" => self.suites(child, in_loop),
                "block" => self.suite(&named(child), in_loop),
                "elif_clause" | "except_clause" | "except_group_clause" => {
                    if child.kind() == "elif_clause" && has_a_decided_test(child) {
                        self.reasons.insert("literal_test");
                    }
                    self.lines.push((line_of(child), header_end(child)));
                    self.suites(child, in_loop);
                }
                "else_clause" | "finally_clause" | "case_clause" => self.suites(child, in_loop),
                _ => {}
            }
        }
    }
}

impl PyGraph {
    /// The flow of `list`, whose statements the certificate admits. A `break` or `continue` of a loop around
    /// the list leaves it.
    pub(crate) fn of(parsed: &ParsedFile, list: &[Node<'_>]) -> Self {
        let mut graph = PyGraph {
            nodes: vec![PyNode::Entry],
            successors: vec![Vec::new()],
            places: Vec::new(),
        };
        graph.suite(parsed, list, vec![ENTRY], &mut Loop::default());
        graph
    }

    /// The node that runs the syntax at `byte`; a `for` target is on the node that binds it.
    pub(crate) fn node_at(&self, byte: usize) -> Option<usize> {
        let after = self.places.partition_point(|(run, _)| run.start <= byte);
        let (run, node) = self.places[..after].last()?;
        run.contains(&byte).then_some(*node)
    }

    fn node(&mut self, node: PyNode, from: &[usize]) -> usize {
        self.nodes.push(node);
        self.successors.push(Vec::new());
        let to = self.nodes.len() - 1;
        self.link(from, to);
        to
    }

    fn link(&mut self, from: &[usize], to: usize) {
        for &from in from {
            if !self.successors[from].contains(&to) {
                self.successors[from].push(to);
            }
        }
    }

    /// Append the statements of `list` behind the nodes `live`; the nodes that complete it are returned.
    fn suite(
        &mut self,
        parsed: &ParsedFile,
        list: &[Node<'_>],
        mut live: Vec<usize>,
        around: &mut Loop,
    ) -> Vec<usize> {
        for &statement in list {
            live = self.statement(parsed, statement, live, around);
        }
        live
    }

    fn statement(
        &mut self,
        parsed: &ParsedFile,
        whole: Node<'_>,
        live: Vec<usize>,
        around: &mut Loop,
    ) -> Vec<usize> {
        let statement = definition(whole);
        let node = self.node(PyNode::Lines(line_of(whole), header_end(whole)), &live);
        let start = whole.start_byte();
        match rule(statement.kind()) {
            Rule::Branch => return self.branches(parsed, statement, node, around),
            Rule::While => {
                let test = statement.child_by_field_name("condition");
                self.place(start..end_of(test, whole), node);
                let exhausted = if endless(parsed, statement) {
                    vec![]
                } else {
                    vec![node]
                };
                return self.repeat(parsed, statement, (node, node), exhausted, around);
            }
            Rule::For => {
                let line = line_of(whole);
                let turn = self.node(PyNode::Turn(line), &[node]);
                let bind = self.node(PyNode::Bind(line), &[turn]);
                let left = statement.child_by_field_name("left");
                let left = left.map_or(start..start, |left| left.byte_range());
                self.place(start..left.start, node);
                self.place(left.clone(), bind);
                let end = end_of(statement.child_by_field_name("right"), whole);
                self.place(left.end..end, node);
                return self.repeat(parsed, statement, (turn, bind), vec![turn], around);
            }
            Rule::Def => {
                let body = statement.child_by_field_name("body");
                self.place(start..body.map_or(start, |b| b.start_byte()), node);
                return vec![node];
            }
            _ => self.place(whole.byte_range(), node),
        }
        match rule(statement.kind()) {
            Rule::Leaves => vec![],
            Rule::Break => {
                around.breaks.push(node);
                vec![]
            }
            Rule::Continue => {
                if let Some(head) = around.head {
                    self.link(&[node], head);
                }
                vec![]
            }
            Rule::Assert if first(statement).and_then(|t| literal(parsed, t)) == Some(false) => {
                vec![]
            }
            _ => vec![node],
        }
    }

    /// `if`: `test` is its own header; each `elif` is a node on the false exit of the test before it.
    fn branches(
        &mut self,
        parsed: &ParsedFile,
        statement: Node<'_>,
        mut test: usize,
        around: &mut Loop,
    ) -> Vec<usize> {
        let mut out = Vec::new();
        let mut arms = vec![statement];
        arms.extend(
            named(statement)
                .into_iter()
                .filter(|c| c.kind() == "elif_clause"),
        );
        for (index, arm) in arms.into_iter().enumerate() {
            if index > 0 {
                test = self.node(PyNode::Lines(line_of(arm), header_end(arm)), &[test]);
            }
            let condition = arm.child_by_field_name("condition");
            self.place(arm.start_byte()..end_of(condition, arm), test);
            let body = arm.child_by_field_name("consequence");
            let body = body.map(named).unwrap_or_default();
            out.extend(self.suite(parsed, &body, vec![test], around));
        }
        match else_suite(statement) {
            Some(suite) => out.extend(self.suite(parsed, &suite, vec![test], around)),
            None => out.push(test),
        }
        out
    }

    /// The body, the `else` and the exits of a loop. `head` is where a turn starts and `first` where the body
    /// is entered from; `exhausted` are the nodes the loop ends on.
    fn repeat(
        &mut self,
        parsed: &ParsedFile,
        statement: Node<'_>,
        (head, first): (usize, usize),
        exhausted: Vec<usize>,
        around: &mut Loop,
    ) -> Vec<usize> {
        let mut inner = Loop {
            head: Some(head),
            breaks: Vec::new(),
        };
        let body = statement.child_by_field_name("body");
        let body = body.map(named).unwrap_or_default();
        let done = self.suite(parsed, &body, vec![first], &mut inner);
        self.link(&done, head);
        let mut out = match else_suite(statement) {
            Some(suite) => self.suite(parsed, &suite, exhausted, around),
            None => exhausted,
        };
        out.extend(inner.breaks);
        out
    }

    fn place(&mut self, bytes: Range<usize>, node: usize) {
        self.places.push((bytes, node));
    }
}

/// The innermost loop around a statement: where `continue` goes, and the `break`s seen.
#[derive(Default)]
struct Loop {
    head: Option<usize>,
    breaks: Vec<usize>,
}

/// The function or class under decorators, else the statement itself.
fn definition(statement: Node<'_>) -> Node<'_> {
    if statement.kind() != "decorated_definition" {
        return statement;
    }
    let inner = statement.child_by_field_name("definition");
    inner.unwrap_or(statement)
}

fn else_suite(statement: Node<'_>) -> Option<Vec<Node<'_>>> {
    let mut clauses = named(statement).into_iter();
    let clause = clauses.find(|child| child.kind() == "else_clause")?;
    clause.child_by_field_name("body").map(named)
}

/// The named children (of a block: its statements) without comments and line continuations.
pub(super) fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    let children = node.named_children(&mut cursor);
    children.filter(|child| !is_extra(*child)).collect()
}

fn first(node: Node<'_>) -> Option<Node<'_>> {
    named(node).into_iter().next()
}

fn is_extra(node: Node<'_>) -> bool {
    matches!(node.kind(), "comment" | "line_continuation")
}

fn line_of(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

/// The expression inside any parentheses, which are no part of it (a tuple's are).
fn bare(mut expression: Node<'_>) -> Node<'_> {
    while expression.kind() == "parenthesized_expression" {
        let Some(inner) = first(expression) else {
            break;
        };
        expression = inner;
    }
    expression
}

/// The line of the last token under `node`: trailing comments are no part of it.
pub(crate) fn last_line(mut node: Node<'_>) -> usize {
    loop {
        let mut cursor = node.walk();
        let tokens = node.children(&mut cursor);
        match tokens
            .filter(|t| !is_extra(*t) && !t.byte_range().is_empty())
            .last()
        {
            Some(last) => node = last,
            None => return node.end_position().row + 1,
        }
    }
}

/// The last line of a statement, or of a compound statement's header.
fn header_end(whole: Node<'_>) -> usize {
    let field = match whole.kind() {
        "if_statement" | "elif_clause" | "while_statement" => "condition",
        "for_statement" => "right",
        "match_statement" => "subject",
        "with_statement" => return with_header_end(whole),
        "try_statement" => return line_of(whole),
        "except_clause" | "except_group_clause" => return handler_end(whole),
        _ => return last_line(whole),
    };
    let mut cursor = whole.walk();
    let last = whole.children_by_field_name(field, &mut cursor).last();
    last.map_or(line_of(whole), |last| last_line(bare(last)))
}

/// Through the context expression of the last item.
fn with_header_end(statement: Node<'_>) -> usize {
    let clause = named(statement)
        .into_iter()
        .find(|c| c.kind() == "with_clause");
    let item = clause.and_then(|clause| named(clause).into_iter().last());
    let value = item.and_then(|item| item.child_by_field_name("value"));
    value.map_or(line_of(statement), |value| last_line(before_as(value)))
}

/// Through the exception type.
fn handler_end(clause: Node<'_>) -> usize {
    let class = first(clause).filter(|child| child.kind() != "block");
    class.map_or(line_of(clause), |class| last_line(before_as(class)))
}

fn before_as(value: Node<'_>) -> Node<'_> {
    let value = if value.kind() == "as_pattern" {
        first(value).unwrap_or(value)
    } else {
        value
    };
    bare(value)
}

/// The last line of the parameters (their closing parenthesis aside) and the result's annotation.
fn signature_end(function: Node<'_>) -> usize {
    let parameters = function.child_by_field_name("parameters");
    let parameters = parameters.and_then(|p| named(p).into_iter().last());
    let result = function.child_by_field_name("return_type");
    let ends = [parameters, result].into_iter().flatten().map(last_line);
    ends.fold(line_of(function), usize::max)
}

fn end_of(expression: Option<Node<'_>>, whole: Node<'_>) -> usize {
    expression.map_or(whole.start_byte(), |e| e.end_byte())
}

/// Whether the compiler decides something in the test of an `if`, `elif` or `while`: it drops an arm or an
/// operand that the graph would keep.
fn has_a_decided_test(branch: Node<'_>) -> bool {
    let test = branch.child_by_field_name("condition");
    test.is_some_and(is_decided)
}

/// `a if 0 else b`: its named children are the first arm, the test and the second arm.
fn is_decided_choice(node: Node<'_>) -> bool {
    node.kind() == "conditional_expression"
        && named(node).get(1).is_some_and(|test| is_decided(*test))
}

/// Whether a test is a constant, or has one as an operand of its `and`, `or` and `not`.
fn is_decided(test: Node<'_>) -> bool {
    let test = bare(test);
    match test.kind() {
        "boolean_operator" | "not_operator" => named(test).into_iter().any(is_decided),
        _ => is_constant(test),
    }
}

/// What the compiler folds: a literal, a tuple of constants, `not`, `+`, `-` and `~` of a constant, and
/// arithmetic on constants.
fn is_constant(expression: Node<'_>) -> bool {
    let expression = bare(expression);
    match expression.kind() {
        "tuple" | "not_operator" | "unary_operator" | "binary_operator" => {
            named(expression).into_iter().all(is_constant)
        }
        _ => is_literal(expression),
    }
}

/// `while True`: the loop ends only by a `break`.
fn endless(parsed: &ParsedFile, statement: Node<'_>) -> bool {
    let test = statement.child_by_field_name("condition");
    test.is_some_and(|test| literal(parsed, test) == Some(true))
}

/// `assert True, x`: the compiler drops the message with the test. `assert False, x` runs it; so may another
/// literal (`None`), which is refused all the same.
fn drops_its_message(parsed: &ParsedFile, assert: Node<'_>) -> bool {
    match named(assert)[..] {
        [test, _] => is_decided(test) && literal(parsed, test) != Some(false),
        _ => false,
    }
}

fn is_literal(test: Node<'_>) -> bool {
    match test.kind() {
        "true" | "false" | "none" | "integer" | "float" | "ellipsis" => true,
        "string" | "concatenated_string" => !holds(test, "interpolation"),
        _ => false,
    }
}

/// The truth of a literal test: `True`, `False` or an integer.
fn literal(parsed: &ParsedFile, test: Node<'_>) -> Option<bool> {
    let test = bare(test);
    match test.kind() {
        "true" => Some(true),
        "false" => Some(false),
        "integer" => {
            let text = parsed.node_text(&test).to_ascii_lowercase();
            let digits = ["0x", "0b", "0o"]
                .iter()
                .find_map(|base| text.strip_prefix(base))
                .unwrap_or(&text);
            let plain = |c: char| c.is_ascii_hexdigit() || c == '_';
            digits
                .chars()
                .all(plain)
                .then(|| digits.chars().any(|c| !matches!(c, '0' | '_')))
        }
        _ => None,
    }
}

/// Whether a `for` target holds names only.
fn only_names(target: Node<'_>) -> bool {
    match target.kind() {
        "identifier" => true,
        "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern" => {
            named(target).into_iter().all(only_names)
        }
        _ => false,
    }
}

fn deletes_only_subscripts(statement: Node<'_>) -> bool {
    let targets = named(statement).into_iter().flat_map(|target| {
        if target.kind() == "expression_list" {
            named(target)
        } else {
            vec![target]
        }
    });
    targets.into_iter().all(|t| bare(t).kind() == "subscript")
}

/// Whether a node of this kind stands anywhere under `node`.
fn holds(node: Node<'_>, kind: &str) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if node.kind() == kind {
            return true;
        }
        stack.extend(named(node));
    }
    false
}

fn is_walrus(node: Node<'_>) -> bool {
    node.kind() == "named_expression"
}

/// Whether the owner runs an expression that `is` finds in `statement` itself, its suites aside. Of a nested
/// `def` it runs all but the body, of a lambda the defaults, of a class the decorators and arguments.
fn runs(statement: Node<'_>, is: fn(Node<'_>) -> bool) -> bool {
    let mut stack = vec![statement];
    while let Some(node) = stack.pop() {
        if is(node) {
            return true;
        }
        match node.kind() {
            "block" if node.parent().map(|p| p.kind()) != Some("match_statement") => continue,
            "lambda" => {
                stack.extend(node.child_by_field_name("parameters"));
                continue;
            }
            _ => {}
        }
        stack.extend(named(node));
    }
    false
}

#[cfg(test)]
#[path = "py_owner_tests.rs"]
mod tests;
