//! Python identifier occurrences that are no read of the variable they spell (Refs #1085, cause
//! (b)): the DFG reference search skips them, so a def never reaches such a line through them.
use crate::ast::ParsedFile;
use crate::languages::Language;
use tree_sitter::Node;

impl ParsedFile {
    /// Whether `node` is a Python identifier in a position that does not read the variable it
    /// spells: the name of a `def`/`class`, the attribute after `.` (`o.name`), a keyword
    /// argument's name (`f(name=1)`), a name a `for` target binds, a `with`/`except .. as`
    /// target and the target of a bare annotation (`x: int`). Assignment targets are left to rule
    /// U; every other position (a parameter, an import, a walrus name) is unchanged.
    pub(crate) fn is_python_non_read_name(&self, node: Node<'_>) -> bool {
        if self.language != Language::Python || node.kind() != "identifier" {
            return false;
        }
        let Some(parent) = node.parent() else {
            return false;
        };
        let is_field = |field: &str| {
            parent
                .child_by_field_name(field)
                .is_some_and(|c| c.id() == node.id())
        };
        match parent.kind() {
            "function_definition" | "class_definition" | "keyword_argument" => is_field("name"),
            "attribute" => is_field("attribute"),
            "as_pattern_target" => true,
            "except_clause" | "except_group_clause" => node
                .prev_sibling()
                .is_some_and(|s| !s.is_named() && s.kind() == "as"),
            "assignment" => is_field("left") && parent.child_by_field_name("right").is_none(),
            _ => self.python_for_target_name(node),
        }
    }

    /// A name that a `for` statement's target binds (`attribute`/`subscript` stores excluded).
    fn python_for_target_name(&self, node: Node<'_>) -> bool {
        let mut up = node;
        while let Some(parent) = up.parent() {
            match parent.kind() {
                "pattern_list"
                | "tuple_pattern"
                | "list_pattern"
                | "list_splat_pattern"
                | "parenthesized_expression"
                | "tuple"
                | "list"
                | "list_splat" => up = parent,
                "for_statement" => {
                    return parent
                        .child_by_field_name("left")
                        .is_some_and(|l| l.id() == up.id())
                }
                _ => return false,
            }
        }
        false
    }
}
