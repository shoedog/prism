//! Which calls end the run, and which statements can raise (#1131).

use super::{is_block, is_constant, Exits};
use crate::languages::Language;
use tree_sitter::Node;

impl<'t> Exits<'t> {
    /// Whether the statement is a call that ends the run: `sys.exit` and `os._exit` of Python,
    /// `process.exit` of JS/TS. The owner must be the import or the global, and nothing in the
    /// file may replace the member; in doubt the call completes.
    pub(super) fn ends_run(&self, statement: Node<'t>) -> bool {
        let callee = (statement.kind() == "expression_statement")
            .then(|| statement.named_child(0)?.child_by_field_name("function"))
            .flatten();
        let Some(callee) = callee else {
            return false;
        };
        let python = self.parsed.language == Language::Python;
        match self.parsed.node_text(&callee) {
            "sys.exit" => python && self.keeps_member("sys", "exit"),
            "os._exit" => python && self.keeps_member("os", "_exit"),
            "process.exit" => {
                self.parsed.language.is_js_family() && self.keeps_member("process", "exit")
            }
            _ => false,
        }
    }

    /// Whether every mention of `owner` in the file is its import, an attribute of it that is not
    /// `member`, or a call of `owner.member`, and no string names the pair, as `patch` does.
    fn keeps_member(&self, owner: &str, member: &str) -> bool {
        let parsed = self.parsed;
        let mut imported = parsed.language != Language::Python;
        let mut open = vec![parsed.tree.root_node()];
        while let Some(node) = open.pop() {
            let mut cursor = node.walk();
            open.extend(node.named_children(&mut cursor));
            let text = parsed.node_text(&node);
            if matches!(node.kind(), "string_content" | "string_fragment") {
                let named = text.strip_suffix(member).and_then(|t| t.strip_suffix('.'));
                if named.is_some_and(|t| t.ends_with(owner)) || text == owner {
                    return false;
                }
            }
            if !node.kind().ends_with("identifier") || text != owner {
                continue;
            }
            let Some(parent) = node.parent() else {
                return false;
            };
            let field = |name: &str| parent.child_by_field_name(name);
            let fits = match parent.kind() {
                "attribute" | "member_expression" if field("object") == Some(node) => {
                    let name = field("attribute").or_else(|| field("property"));
                    let called = parent
                        .parent()
                        .and_then(|p| p.child_by_field_name("function"));
                    called == Some(parent)
                        || name.is_some_and(|name| parsed.node_text(&name) != member)
                }
                "dotted_name" => {
                    let outer = parent.parent();
                    imported |= parent.named_child_count() == 1
                        && outer.is_some_and(|outer| outer.kind() == "import_statement");
                    outer.is_some_and(|outer| {
                        outer.kind() == "import_statement"
                            || outer.child_by_field_name("module_name") == Some(parent)
                    })
                }
                _ => false,
            };
            if !fits {
                return false;
            }
        }
        imported
    }

    /// Whether evaluating the statement can raise. A `pass`, a bare jump, the `return` of a
    /// constant and a call that ends the process evaluate nothing that can. `sys.exit` raises.
    pub(super) fn can_raise(&self, statement: Node<'t>) -> bool {
        let kind = statement.kind();
        let jump = self.parsed.language.is_terminator(kind) || kind == "co_return_statement";
        let plain = jump
            && !matches!(kind, "raise_statement" | "throw_statement")
            && statement.named_child(0).is_none_or(is_constant);
        !plain && kind != "pass_statement" && !self.ends_process(statement)
    }

    /// Whether `node` is a call that ends the process at once, or a part of one.
    fn ends_process(&self, node: Node<'t>) -> bool {
        let mut around = std::iter::successors(Some(node), |node| node.parent());
        let statement = around.find(|n| is_block(*n) || n.kind() == "expression_statement");
        statement.is_some_and(|statement| {
            self.ends_run(statement) && !self.parsed.node_text(&statement).starts_with("sys.")
        })
    }
}
