//! Which function runs a piece of Python code, and where a name in it is bound again.

use crate::ast::ParsedFile;
use tree_sitter::Node;

impl ParsedFile {
    /// The functions and lambdas whose body holds `node`, innermost first. A default value, an
    /// annotation and a decorator run in the scope around the function they belong to; a class
    /// body runs in the function around the class. A decorated function comes as its
    /// `decorated_definition`, the node `all_functions()` returns.
    pub(crate) fn python_running_scopes<'a>(&self, node: Node<'a>) -> Vec<Node<'a>> {
        let mut scopes = Vec::new();
        let mut child = node;
        while let Some(parent) = child.parent() {
            let runs_child = parent.child_by_field_name("body") == Some(child);
            match parent.kind() {
                "lambda" if runs_child => scopes.push(parent),
                "function_definition" if runs_child => scopes.push(
                    parent
                        .parent()
                        .filter(|outer| outer.kind() == "decorated_definition")
                        .unwrap_or(parent),
                ),
                _ => {}
            }
            child = parent;
        }
        scopes
    }

    /// Whether `scope` binds `name` for the code at `site`: a formal, an assignment, a loop or a
    /// comprehension around the site. A scope that cannot be read counts as binding it.
    pub(crate) fn python_scope_binds(&self, scope: Node<'_>, name: &str, site: Node<'_>) -> bool {
        let function = scope.child_by_field_name("definition").unwrap_or(scope);
        self.function_local_value_bindings_at(&function, Some((site.start_byte(), site.end_byte())))
            .is_none_or(|names| names.contains(name))
    }
}
