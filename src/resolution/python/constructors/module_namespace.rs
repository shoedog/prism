//! Whether a file holds its own namespace or the module registry as an object (rule 7).

use super::bindings::{ancestors, children, descendants, imports, plain_string};
use super::{Module, Value};
use crate::ast::ParsedFile;
use crate::resolution::python::local_names::FileScopes;
use std::collections::BTreeMap;
use tree_sitter::Node;

const NAMESPACE_BUILTINS: [&str; 5] = ["globals", "locals", "vars", "exec", "eval"];

#[derive(Default)]
pub(super) struct Namespace {
    pub(super) own: bool,
    pub(super) registry: bool,
}

impl Module<'_> {
    pub(super) fn namespace(&self, scopes: Option<&FileScopes>) -> &Namespace {
        self.namespace
            .get_or_init(|| Namespace::read(self.file, scopes))
    }
}

impl Namespace {
    /// Code can bind a name of this module, or replace a module, out of sight.
    pub(super) fn escapes(&self) -> bool {
        self.own || self.registry
    }

    fn read(file: &ParsedFile, scopes: Option<&FileScopes>) -> Self {
        let mut result = Self::default();
        if !["sys", "builtins"]
            .into_iter()
            .chain(NAMESPACE_BUILTINS)
            .any(|word| file.source.contains(word))
        {
            return result;
        }
        let root = file.tree.root_node();
        let mut imported = BTreeMap::<_, Vec<_>>::new();
        for stmt in descendants(root)
            .filter(|node| matches!(node.kind(), "import_statement" | "import_from_statement"))
        {
            for (name, value) in imports(stmt, file) {
                let Value::Import { module, member } = value else {
                    continue;
                };
                match (module, member) {
                    ("sys", Some("modules")) => result.registry = true,
                    ("sys", None) | ("builtins", _) => {
                        imported.entry(name).or_default().push((module, member));
                    }
                    _ => {}
                }
            }
        }
        for node in descendants(root).filter(|node| node.kind() == "identifier" && is_read(*node)) {
            let name = file.node_text(&node);
            for &(module, member) in imported.get(name).into_iter().flatten() {
                if let Some(member) = member {
                    result.note(node, member);
                } else {
                    result.read_module(file, node, module);
                }
            }
            if NAMESPACE_BUILTINS.contains(&name)
                && scopes
                    .and_then(|scopes| scopes.binding_scope(node.start_byte(), name))
                    .is_none()
            {
                result.note(node, name);
            }
        }
        result
    }

    fn read_module(&mut self, file: &ParsedFile, node: Node<'_>, module: &str) {
        let object = through_parentheses(node);
        let Some(parent) = object.parent() else {
            return;
        };
        let attribute = parent
            .child_by_field_name("attribute")
            .filter(|_| parent.child_by_field_name("object") == Some(object));
        let (op, name) = match attribute {
            Some(attr) => (parent, Some(file.node_text(&attr))),
            None => (object, literal_attribute_argument(file, object, parent)),
        };
        if module == "sys" {
            self.registry |= name.is_none_or(|name| name == "modules");
        } else if let Some(name) = name {
            self.note(op, name);
        } else {
            self.own = true;
        }
    }

    fn note(&mut self, op: Node<'_>, name: &str) {
        match name {
            "exec" | "eval" | "globals" => self.own = true,
            "vars" | "locals" => {
                let op = through_parentheses(op);
                let call = op.parent().filter(|parent| {
                    parent.kind() == "call" && parent.child_by_field_name("function") == Some(op)
                });
                if let Some(call) = call {
                    if runs_in_function(op)
                        || call.child_by_field_name("arguments").is_some_and(|args| {
                            children(args)
                                .any(|arg| !matches!(arg.kind(), "list_splat" | "dictionary_splat"))
                        })
                    {
                        return;
                    }
                }
                // A callable that escapes may be invoked in another scope.
                self.own = true;
            }
            _ => {}
        }
    }
}

fn literal_attribute_argument<'a>(
    file: &'a ParsedFile,
    object: Node<'_>,
    args: Node<'_>,
) -> Option<&'a str> {
    let call = args.parent()?;
    let mut arguments = children(args);
    if call.kind() == "call"
        && call.child_by_field_name("arguments") == Some(args)
        && arguments.next() == Some(object)
    {
        return plain_string(file, arguments.next()?);
    }
    None
}

fn through_parentheses(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|parent| parent.kind() == "parenthesized_expression")
    {
        node = parent;
    }
    node
}

/// Whether the code at `node` runs in a function or comprehension, not at module or class level.
fn runs_in_function(node: Node<'_>) -> bool {
    let mut child = node;
    let mut first_iterable = false;
    for parent in ancestors(node) {
        match parent.kind() {
            "class_definition" if parent.child_by_field_name("body") == Some(child) => {
                return false;
            }
            "function_definition" | "lambda"
                if parent.child_by_field_name("body") == Some(child) =>
            {
                return true;
            }
            "for_in_clause" => {
                first_iterable = parent.child_by_field_name("right") == Some(child)
                    && parent
                        .prev_named_sibling()
                        .is_none_or(|node| !matches!(node.kind(), "for_in_clause" | "if_clause"));
            }
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
                if !first_iterable =>
            {
                return true;
            }
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => first_iterable = false,
            _ => {}
        }
        child = parent;
    }
    false
}

/// Bare references exclude names in binding syntax and keyword names.
fn is_read(node: Node<'_>) -> bool {
    let mut child = node;
    for parent in ancestors(node) {
        let field = |name| parent.child_by_field_name(name) == Some(child);
        match parent.kind() {
            "attribute" => return !field("attribute"),
            "keyword_argument" => return !field("name"),
            "default_parameter" | "typed_default_parameter" => return !field("name"),
            "typed_parameter" => return field("type"),
            "function_definition" | "class_definition" | "named_expression" => {
                return !field("name")
            }
            "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => {
                return !field("left")
            }
            "parameters"
            | "lambda_parameters"
            | "import_statement"
            | "import_from_statement"
            | "global_statement"
            | "nonlocal_statement"
            | "delete_statement"
            | "as_pattern_target" => return false,
            "dotted_name"
            | "relative_import"
            | "aliased_import"
            | "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "dictionary_splat_pattern"
            | "tuple"
            | "list"
            | "expression_list"
            | "parenthesized_expression" => {}
            _ => return true,
        }
        child = parent;
    }
    true
}
