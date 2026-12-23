//! Which function runs a piece of Python code, and where a name in it is bound again.

use super::header_defs::python_target_identifiers;
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// One binding of a name in the scope of a function.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PythonBinding {
    /// From here on the binding can hold.
    start: usize,
    /// Of a walrus the start of the statement it stands in.
    walrus_in: Option<usize>,
    /// A `def`, a `class` or an assignment.
    plain: bool,
    /// `o: T` without a value: binds nothing, but the classifier reads the class of a local off it.
    declares: bool,
    /// `global`, or `nonlocal` here or in a function below: the name is not this scope's alone.
    shared: bool,
}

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

    /// Whether a comprehension or a class body between `site` and the function `scope` around it
    /// binds `name` for the site. The first iterable of a comprehension runs outside it, and a
    /// function (`site` can be one) does not see the class body it stands in.
    pub(crate) fn python_bound_between(&self, site: Node<'_>, scope: Node<'_>, name: &str) -> bool {
        let is_name = |node: Node<'_>| self.node_text(&node) == name;
        let from_function = matches!(
            site.kind(),
            "function_definition" | "decorated_definition" | "lambda"
        );
        let mut child = site;
        let mut from_first_iterable = false;
        while let Some(parent) = child.parent().filter(|_| child != scope) {
            match parent.kind() {
                "for_in_clause" => {
                    let is_first = parent.prev_named_sibling().is_none_or(|before| {
                        before.kind() != "for_in_clause" && before.kind() != "if_clause"
                    });
                    from_first_iterable =
                        is_first && parent.child_by_field_name("right") == Some(child);
                }
                "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression" => {
                    let mut cursor = parent.walk();
                    let binds = parent
                        .named_children(&mut cursor)
                        .filter(|clause| clause.kind() == "for_in_clause")
                        .filter_map(|clause| clause.child_by_field_name("left"))
                        .flat_map(python_target_identifiers)
                        .any(is_name);
                    if binds && !from_first_iterable {
                        return true;
                    }
                    from_first_iterable = false;
                }
                "class_definition"
                    if !from_function && parent.child_by_field_name("body") == Some(child) =>
                {
                    let bindings = self.python_bindings(child, name);
                    if !bindings.iter().all(PythonBinding::declares) {
                        return true;
                    }
                }
                _ => {}
            }
            child = parent;
        }
        false
    }

    /// The bindings of `name` in the scope that `body` runs in, formals left out.
    pub(crate) fn python_bindings(&self, body: Node<'_>, name: &str) -> Vec<PythonBinding> {
        let mut found = Vec::new();
        self.collect_python_bindings(body, name, false, &mut found);
        found
    }

    /// Whether a function or lambda has a formal of the name.
    pub(crate) fn python_has_formal(&self, function: &Node<'_>, name: &str) -> bool {
        let formals = self.function_parameter_occurrences(function);
        // `*o: T` is no occurrence there.
        let starred = || {
            let parameters = function.child_by_field_name("parameters")?;
            let mut cursor = parameters.walk();
            let found = parameters
                .named_children(&mut cursor)
                .filter(|formal| formal.kind() == "typed_parameter")
                .filter_map(|formal| formal.named_child(0)?.named_child(0))
                .any(|formal| self.node_text(&formal) == name);
            Some(found)
        };
        formals.iter().any(|(formal, _, _)| formal == name) || starred() == Some(true)
    }

    fn collect_python_bindings(
        &self,
        node: Node<'_>,
        name: &str,
        below: bool,
        found: &mut Vec<PythonBinding>,
    ) {
        let is_name = |node: Node<'_>| self.node_text(&node) == name;
        let target = |field: &str| {
            let target = node.child_by_field_name(field);
            target.is_some_and(|target| binds(target, &is_name))
        };
        let mentions = || {
            let mut stack = vec![node];
            while let Some(node) = stack.pop() {
                if node.kind() == "identifier" && is_name(node) {
                    return true;
                }
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor));
            }
            false
        };
        let kind = node.kind();
        let shared = match kind {
            "nonlocal_statement" => mentions(),
            "global_statement" => !below && mentions(),
            _ => false,
        };
        let definition = matches!(kind, "function_definition" | "class_definition");
        let bound = match kind {
            _ if below => false,
            "function_definition" | "class_definition" | "named_expression" => target("name"),
            "assignment" | "augmented_assignment" | "for_statement" => target("left"),
            "as_pattern" | "except_clause" => target("alias"),
            // The grammar gives the alias of `except*` no field, a pattern no clear captures and
            // an import several names: any mention counts.
            "except_group_clause" => {
                let mut cursor = node.walk();
                let alias = node.named_children(&mut cursor).any(|child| {
                    child
                        .prev_sibling()
                        .is_some_and(|before| before.kind() == "as")
                        && binds(child, &is_name)
                });
                alias
            }
            "case_pattern"
            | "import_statement"
            | "import_from_statement"
            | "type_alias_statement" => mentions(),
            "delete_statement" => {
                let mut cursor = node.walk();
                let deleted = node
                    .named_children(&mut cursor)
                    .any(|child| binds(child, &is_name));
                deleted
            }
            _ => false,
        };
        if bound || shared {
            // An alias and a walrus bind after their value has run. A statement that binds the name
            // and holds the access in another place is not ordered here: it counts as bound.
            let start = match kind {
                "for_statement" => node.child_by_field_name("left"),
                "as_pattern" | "except_clause" => node.child_by_field_name("alias"),
                "function_definition" | "class_definition" => node.child_by_field_name("name"),
                _ => None,
            };
            let start = start.map_or(node.start_byte(), |node| node.start_byte());
            found.push(PythonBinding {
                start: if kind == "named_expression" {
                    node.end_byte()
                } else {
                    start
                },
                walrus_in: (kind == "named_expression").then(|| statement_start(node)),
                plain: definition || kind == "assignment",
                declares: kind == "assignment" && node.child_by_field_name("right").is_none(),
                shared,
            });
        }
        // Defaults, annotations and the header of a class run here, only the body does not.
        let body = node.child_by_field_name("body");
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let is_body = body == Some(child);
            if kind != "lambda" || !is_body {
                let below = below || definition && is_body;
                self.collect_python_bindings(child, name, below, found);
            }
        }
    }

    /// The part of `bindings` that can hold when `site` runs: those that start before it, those in
    /// a loop around both and a walrus in the same statement, whose parts are not ordered here. A site in a function below runs at any time.
    pub(crate) fn python_bindings_reaching<'b>(
        &self,
        bindings: impl Iterator<Item = &'b PythonBinding>,
        site: Node<'_>,
        scope: Node<'_>,
        below: bool,
    ) -> usize {
        let mut outer_loop = None;
        let mut current = Some(site);
        while let Some(node) = current.filter(|node| *node != scope) {
            if matches!(node.kind(), "for_statement" | "while_statement") {
                outer_loop = Some(node);
            }
            current = node.parent();
        }
        let until = outer_loop.map_or(site.start_byte(), |node| node.end_byte());
        let statement = Some(statement_start(site));
        let reaches = |binding: &&PythonBinding| {
            below || binding.start < until || binding.walrus_in == statement
        };
        bindings.filter(reaches).count()
    }
}

impl PythonBinding {
    pub(crate) fn declares(&self) -> bool {
        self.declares
    }

    pub(crate) fn is_shared(&self) -> bool {
        self.shared
    }

    pub(crate) fn is_before(&self, site: Node<'_>) -> bool {
        self.start < site.start_byte()
    }

    /// Whether a reader that follows definitions and assignments sees this binding.
    pub(crate) fn is_plain(&self) -> bool {
        self.plain && !self.shared
    }
}

/// Start of the innermost statement or clause around `node`.
fn statement_start(node: Node<'_>) -> usize {
    let mut current = node;
    while let Some(parent) = current.parent() {
        if parent.kind() == "block" || parent.kind() == "module" {
            break;
        }
        current = parent;
    }
    current.start_byte()
}

fn binds(target: Node<'_>, is_name: &impl Fn(Node<'_>) -> bool) -> bool {
    let target = match target.kind() {
        "as_pattern_target" => target.named_child(0).unwrap_or(target),
        _ => target,
    };
    python_target_identifiers(target).into_iter().any(is_name)
}
