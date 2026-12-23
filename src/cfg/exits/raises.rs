//! Which calls end the run, and whether a raise can leave a `try` (#1131).

use super::{is_block, is_constant, is_try, Exits, Try};
use crate::languages::Language;
use tree_sitter::Node;

/// How a call that never returns ends the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// `sys.exit`: a `SystemExit` that `finally` and an open handler see.
    Raise,
    /// At once: no handler and no `finally` runs.
    Process,
}

impl<'t> Exits<'t> {
    /// Whether the statement is a call of a known function that ends the run. The name must be
    /// the global or the import: any other mention of it in the file, such as a parameter or a
    /// definition, refuses.
    pub(super) fn ends_run(&self, statement: Node<'t>) -> Option<End> {
        let call = statement.named_child(0)?;
        if statement.kind() != "expression_statement" {
            return None;
        }
        let parsed = self.parsed;
        let (owner, name) = if call.kind() == "method_invocation" {
            (
                call.child_by_field_name("object"),
                call.child_by_field_name("name")?,
            )
        } else {
            (None, call.child_by_field_name("function")?)
        };
        let name = parsed.node_text(&name);
        let imported = |module: &str, what: &str| {
            self.mentions(what, &|node, parent| match parent.kind() {
                "import_statement" => Some(true),
                "import_from_statement" => {
                    let from = parent.child_by_field_name("module_name")?;
                    let binds = from != node;
                    (!binds || parsed.node_text(&from) == module).then_some(binds)
                }
                "attribute" => Some(false),
                "call" => (parent.child_by_field_name("function") == Some(node)).then_some(false),
                "dotted_name" => Some(false),
                _ => None,
            })
        };
        let object = |node: Node<'_>, parent: Node<'_>| {
            (parent.child_by_field_name("object") == Some(node)).then_some(true)
        };
        match (parsed.language, name) {
            (Language::Python, "sys.exit") => imported("", "sys").then_some(End::Raise),
            (Language::Python, "exit") => imported("sys", "exit").then_some(End::Raise),
            (Language::Python, "os._exit") => imported("", "os").then_some(End::Process),
            (language, "process.exit") if language.is_js_family() => {
                self.mentions("process", &object).then_some(End::Process)
            }
            (Language::Java, "exit") => {
                let system = owner.is_some_and(|o| parsed.node_text(&o) == "System");
                (system && self.mentions("System", &object)).then_some(End::Process)
            }
            (Language::Cpp, "std::exit" | "std::abort" | "std::_Exit") => Some(End::Process),
            (Language::Cpp, "exit" | "abort" | "_Exit") => {
                let called = |node: Node<'_>, parent: Node<'_>| {
                    let callee = parent.child_by_field_name("function") == Some(node);
                    (callee || parent.kind() == "qualified_identifier").then_some(true)
                };
                self.mentions(name, &called).then_some(End::Process)
            }
            _ => None,
        }
    }

    /// Whether every mention of `name` in the file fits and at least one of them proves it.
    /// `fits` gets the node and its parent (past the dotted name of an import).
    fn mentions(&self, name: &str, fits: &dyn Fn(Node<'t>, Node<'t>) -> Option<bool>) -> bool {
        let mut proved = false;
        let mut open = vec![self.parsed.tree.root_node()];
        while let Some(node) = open.pop() {
            let mut cursor = node.walk();
            open.extend(node.named_children(&mut cursor));
            if !node.kind().ends_with("identifier") || node.named_child_count() > 0 {
                continue;
            }
            if self.parsed.node_text(&node) != name {
                continue;
            }
            let Some(parent) = node.parent() else {
                return false;
            };
            let dotted = parent.kind() == "dotted_name" && parent.named_child_count() == 1;
            let outer = parent.parent().filter(|_| dotted);
            match outer.map_or_else(|| fits(node, parent), |outer| fits(parent, outer)) {
                Some(proves) => proved |= proves,
                None => return false,
            }
        }
        proved
    }

    /// Whether a raise is under way when the `finally` of `node`, a `try`, runs. Proved only by a
    /// statement of its handlers or its `else`, or of its body when it has no handler: a handler
    /// may take the raise of the body, and an inner `try` its own.
    pub(super) fn raise_reaches_finally(&self, node: Node<'t>) -> bool {
        let parts = Try::of(node);
        let body = parts.body.filter(|_| parts.handlers.is_empty());
        let open = parts.handlers.into_iter().chain(parts.otherwise);
        open.chain(body).any(|block| {
            let under = self.nodes_under(block).into_iter();
            let mut statements =
                under.filter(|n| self.parsed.language.is_statement_node(n.kind()) && !is_try(*n));
            statements.any(|s| self.can_raise(s) && next_try(s) == Some(node))
        })
    }

    /// Whether the handler with this block takes the `SystemExit` of `sys.exit`.
    pub(super) fn takes_system_exit(&self, block: Node<'t>) -> bool {
        block.parent().is_some_and(|clause| {
            let head = &self.parsed.source[clause.start_byte()..block.start_byte()];
            let bare = head.split(':').next().map(str::trim) == Some("except");
            bare || head.contains("BaseException")
        })
    }

    /// Whether evaluating the statement can raise. A `pass`, a bare jump, the `return` of a
    /// constant and a call that ends the process evaluate nothing that can.
    pub(super) fn can_raise(&self, statement: Node<'t>) -> bool {
        let kind = statement.kind();
        let jump = self.parsed.language.is_terminator(kind) || kind == "co_return_statement";
        let plain = jump
            && !matches!(kind, "raise_statement" | "throw_statement")
            && statement.named_child(0).is_none_or(is_constant);
        !plain && kind != "pass_statement" && !self.only_ends_run(statement)
    }

    /// Whether `node` is a call that ends the run, or a part of one, and nothing else in it can
    /// raise.
    fn only_ends_run(&self, node: Node<'t>) -> bool {
        let mut around = std::iter::successors(Some(node), |node| node.parent());
        let statement = around.find(|n| is_block(*n) || n.kind() == "expression_statement");
        let Some(statement) = statement else {
            return false;
        };
        let arguments = || {
            let call = statement.named_child(0)?;
            call.child_by_field_name("arguments")
        };
        self.ends_run(statement).is_some()
            && arguments().is_none_or(|arguments| {
                let mut cursor = arguments.walk();
                let constant = arguments.named_children(&mut cursor).all(is_constant);
                constant
            })
    }
}

/// The `try` that `node` stands in, whichever of its parts.
pub(super) fn next_try(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(node.parent(), |node| node.parent()).find(|n| is_try(*n))
}
