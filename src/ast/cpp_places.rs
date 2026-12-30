//! What one place of a name in a C or C++ file declares (#529). A form that is not known to be a
//! use counts as a declaration.

use super::cpp_parameters::last_name;
use super::ParsedFile;
use std::ops::Range;
use tree_sitter::Node;

/// A declaration of a name.
pub(crate) struct CppDeclared<'a> {
    /// Namespaces, classes and written qualifiers, the outermost first. A nameless one is empty.
    pub path: Vec<&'a str>,
    /// It stands in a class body and is no friend.
    pub member: bool,
    /// The function or template that hides it from the rest of the program.
    pub inside: Option<Range<usize>>,
    /// The parameter list, if it is a function.
    pub parameters: Option<Node<'a>>,
    pub destructor: bool,
    pub template: bool,
    /// It is a function with a body.
    pub definition: bool,
    /// It names a class.
    pub class: bool,
    /// The scopes that `using N::name;` writes, the outermost first.
    pub using: Option<Vec<&'a str>>,
    pub line: usize,
}

/// The text without template arguments: `V<int>` is `V`.
pub(crate) fn base_name(name: &str) -> &str {
    match name.split_once('<') {
        Some((base, _)) if !name.starts_with("operator") && !base.trim().is_empty() => base.trim(),
        _ => name,
    }
}

fn is_use(parent: Node<'_>, field: Option<&str>) -> bool {
    match parent.kind() {
        "call_expression"
        | "argument_list"
        | "field_expression"
        | "unary_expression"
        | "pointer_expression"
        | "update_expression"
        | "conditional_expression"
        | "cast_expression"
        | "return_statement"
        | "subscript_expression"
        | "subscript_argument_list"
        | "parenthesized_expression"
        | "comma_expression"
        | "initializer_list"
        | "condition_clause"
        | "sizeof_expression"
        | "delete_expression"
        | "new_expression"
        | "case_statement"
        | "field_initializer"
        | "namespace_definition"
        | "nested_namespace_specifier"
        | "base_class_clause"
        | "destructor_name"
        | "goto_statement"
        | "preproc_ifdef"
        | "preproc_defined"
        | "template_argument_list"
        | "binary_expression"
        | "assignment_expression"
        | "expression_statement" => true,
        "init_declarator" => field == Some("value"),
        "optional_parameter_declaration" | "for_range_loop" => field != Some("declarator"),
        _ => field == Some("type") || field == Some("scope"),
    }
}

impl ParsedFile {
    fn cpp_text<'a>(&'a self, node: Node<'_>) -> &'a str {
        base_name(self.node_text(&node))
    }

    /// What the name in `at` declares. `root` is the tree of the file to read.
    pub(crate) fn cpp_declared_at<'a>(
        &'a self,
        root: Node<'a>,
        at: Range<usize>,
    ) -> Option<CppDeclared<'a>> {
        let leaf = root.descendant_for_byte_range(at.start, at.end)?;
        if leaf.byte_range() != at || !leaf.kind().ends_with("identifier") {
            return None;
        }
        let mut path = Vec::new();
        let mut typed = false;
        let (mut node, mut parent) = (leaf, leaf.parent()?);
        // `N::S<T>::name`: from the name out to the whole written name.
        loop {
            let field = field_of(parent, node);
            match parent.kind() {
                "qualified_identifier" if field == Some("name") => {
                    // `EXPORT Type name(..)`: the grammar puts a `::` between the last two.
                    typed |= parent.children(&mut parent.walk()).any(|n| n.is_missing());
                    if let Some(scope) = parent.child_by_field_name("scope").filter(|_| !typed) {
                        path.push(self.cpp_text(scope));
                    }
                }
                "template_function" | "template_method" if field == Some("name") => {}
                "dependent_name" | "destructor_name" => {}
                _ => break,
            }
            (node, parent) = (parent, parent.parent()?);
        }
        // Behind an error a statement can stand outside of its function: `return name();`.
        let before = self.source[..node.start_byte()].trim_end();
        let word = before
            .rsplit(|c: char| c != '_' && !c.is_alphanumeric())
            .next();
        if matches!(word, Some("return" | "throw" | "else" | "do" | "co_return"))
            || is_use(parent, field_of(parent, node))
            || (leaf.kind() == "namespace_identifier" || leaf.kind() == "statement_identifier")
        {
            return None;
        }
        let using = (parent.kind() == "using_declaration").then(|| {
            let mut written = std::mem::take(&mut path);
            written.reverse();
            written
        });
        let function = (parent.kind() == "function_declarator").then_some(parent);
        // `int name() MACRO;` is read as a variable. Nothing between the brackets: a function.
        let empty = (parent.kind() == "init_declarator")
            .then(|| parent.child_by_field_name("value"))
            .flatten()
            .filter(|v| v.kind() == "argument_list" && v.named_child_count() == 0);
        let mut found = CppDeclared {
            path,
            member: false,
            inside: None,
            parameters: function
                .and_then(|f| f.child_by_field_name("parameters"))
                .or(empty),
            destructor: last_name(node).is_some_and(|(_, destructor)| destructor),
            template: false,
            definition: false,
            class: matches!(
                parent.kind(),
                "class_specifier" | "struct_specifier" | "union_specifier"
            ),
            using,
            line: leaf.start_position().row + 1,
        };
        self.cpp_around(function.unwrap_or(node), &mut found);
        Some(found)
    }

    /// Whether the function that starts in this line is a friend. It has the owner of the class
    /// around it, but it is a free function.
    pub(crate) fn is_cpp_friend(&self, line: usize) -> bool {
        let row = line.saturating_sub(1);
        let text = self.source.lines().nth(row).unwrap_or_default();
        let at = tree_sitter::Point::new(row, text.len() - text.trim_start().len());
        std::iter::successors(
            self.tree.root_node().descendant_for_point_range(at, at),
            Node::parent,
        )
        .take_while(|n| n.kind() != "field_declaration_list")
        .any(|n| n.kind() == "friend_declaration")
    }

    /// Fills in what the nodes around a declarator say.
    fn cpp_around<'a>(&'a self, declarator: Node<'a>, found: &mut CppDeclared<'a>) {
        let (mut child, mut friend, mut own) = (declarator, false, true);
        // The part of a function body that a local name reaches.
        let mut reach = None;
        for node in std::iter::successors(declarator.parent(), Node::parent) {
            let field = field_of(node, child);
            match node.kind() {
                "function_definition" => {
                    if field == Some("declarator") && own {
                        found.definition = true;
                    } else {
                        own = false;
                        // Behind an error a block can end too early.
                        let reach = reach.take().filter(|_| !node.has_error());
                        found.inside.get_or_insert_with(|| {
                            reach.unwrap_or_else(|| self.function_extent(node).byte_range())
                        });
                    }
                }
                // The range in front of the body does not see the variable.
                "for_range_loop" if field == Some("declarator") => {
                    let body = node.child_by_field_name("body").unwrap_or(node);
                    reach.get_or_insert(body.byte_range());
                }
                "for_statement" | "for_range_loop" | "if_statement" | "while_statement"
                | "switch_statement" => {
                    reach.get_or_insert(node.byte_range());
                }
                "compound_statement" => {
                    own = false;
                    reach.get_or_insert(node.byte_range());
                }
                "field_declaration_list" | "declaration_list" => own = false,
                "parameter_list" | "template_parameter_list" => {
                    own = false;
                    // The names of the parameters of a declaration are seen nowhere else.
                    let list = node.parent().unwrap_or(node).byte_range();
                    let function = std::iter::successors(node.parent(), Node::parent).find(|n| {
                        matches!(
                            n.kind(),
                            "function_definition" | "lambda_expression" | "catch_clause"
                        )
                    });
                    let body = function.and_then(|f| f.child_by_field_name("body"));
                    let reach = match function {
                        Some(f) if body.is_none_or(|b| node.end_byte() <= b.start_byte()) => {
                            match f.kind() {
                                "function_definition" => self.function_extent(f).byte_range(),
                                _ => body.unwrap_or(f).byte_range(),
                            }
                        }
                        _ => list,
                    };
                    found.inside.get_or_insert(reach);
                }
                "lambda_expression" => {
                    found.inside.get_or_insert(node.byte_range());
                }
                "friend_declaration" => friend = true,
                "template_declaration" if own => found.template = true,
                "class_specifier" | "struct_specifier" | "union_specifier"
                    if field == Some("body") =>
                {
                    if !friend {
                        found.member = true;
                        let name = node.child_by_field_name("name");
                        found.path.push(name.map_or("", |n| self.cpp_text(n)));
                    }
                }
                "namespace_definition" => match node.child_by_field_name("name") {
                    Some(name) => {
                        let names = self.node_text(&name).rsplit("::");
                        found.path.extend(names.map(str::trim));
                    }
                    None => found.path.push(""),
                },
                _ => {}
            }
            child = node;
        }
        found.path.reverse();
    }

    /// The class or namespace of the function around `at`, from the outside in.
    pub(crate) fn cpp_function_scope<'a>(&'a self, root: Node<'a>, at: usize) -> Vec<&'a str> {
        let leaf = root.descendant_for_byte_range(at, at);
        let function = std::iter::successors(leaf, Node::parent)
            .find(|node| node.kind() == "function_definition");
        let Some(mut name) = function else {
            return Vec::new();
        };
        while let Some(inner) = name.child_by_field_name("declarator").or_else(|| {
            let mut cursor = name.walk();
            let inner = name
                .named_children(&mut cursor)
                .find(|n| n.kind().ends_with("_declarator"));
            inner
        }) {
            name = inner;
        }
        let mut path = Vec::new();
        let mut next = Some(name);
        while let Some(node) = next.filter(|n| n.kind() == "qualified_identifier") {
            path.extend(node.child_by_field_name("scope").map(|n| self.cpp_text(n)));
            next = node.child_by_field_name("name");
        }
        path.reverse();
        let mut found = CppDeclared {
            path,
            member: false,
            inside: None,
            parameters: None,
            destructor: false,
            template: false,
            definition: false,
            class: false,
            using: None,
            line: 0,
        };
        self.cpp_around(name, &mut found);
        found.path
    }

    /// The types of a parameter list, without names and defaults, and what stands behind it.
    pub(crate) fn cpp_signature(&self, parameters: Node<'_>) -> Option<Vec<String>> {
        let function = parameters.parent()?;
        // Errors in front of the list say nothing about it.
        let mut cursor = function.walk();
        let mut from_list = function
            .children(&mut cursor)
            .filter(|n| n.start_byte() >= parameters.start_byte());
        if from_list.any(|n| n.has_error()) {
            return None;
        }
        let mut out = Vec::new();
        for parameter in parameters.children(&mut parameters.walk()) {
            if parameter.is_extra() || matches!(parameter.kind(), "(" | ")" | ",") {
                continue;
            }
            let mut declarator = parameter.child_by_field_name("declarator");
            let mut name = None;
            while let Some(node) = declarator {
                if node.kind() == "identifier" {
                    name = Some(node.byte_range());
                }
                declarator = node.child_by_field_name("declarator").or_else(|| {
                    let mut cursor = node.walk();
                    let inner = node
                        .named_children(&mut cursor)
                        .find(|n| n.kind() == "identifier" || n.kind().ends_with("_declarator"));
                    inner
                });
            }
            let end = parameter
                .child_by_field_name("default_value")
                .and_then(|value| value.prev_sibling())
                .map_or(parameter.end_byte(), |equals| equals.start_byte());
            let name = name.unwrap_or(end..end);
            let text = format!(
                "{} {}",
                &self.source[parameter.start_byte()..name.start],
                &self.source[name.end..end]
            );
            out.push(packed(&text));
        }
        if out == ["void"] {
            out.clear();
        }
        let behind = function
            .named_children(&mut function.walk())
            .collect::<Vec<_>>();
        out.extend(
            behind
                .iter()
                .filter(|n| matches!(n.kind(), "type_qualifier" | "ref_qualifier"))
                .map(|n| format!("this {}", self.node_text(n))),
        );
        Some(out)
    }
}

/// Only the spaces between two words stay.
fn packed(text: &str) -> String {
    let word = |c: char| c == '_' || c.is_alphanumeric();
    let mut out = String::new();
    for part in text.split_whitespace() {
        if out.ends_with(word) && part.starts_with(word) {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

fn field_of(parent: Node<'_>, child: Node<'_>) -> Option<&'static str> {
    let mut cursor = parent.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    loop {
        if cursor.node() == child {
            return cursor.field_name();
        }
        if !cursor.goto_next_sibling() {
            return None;
        }
    }
}
