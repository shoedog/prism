//! Python identifier occurrences that read the variable they spell (Refs #1085): a positive
//! certificate. An identifier is a read only in a slot of `SLOTS` marked `Read`; every slot the
//! table does not list is no read. The DFG reference search skips the others, so a def never
//! reaches a line through a binding, a name or a module path.
//! In a file with the hidden-reader hazard (`hidden_readers.rs`) every identifier keeps main's
//! answer, a read: a builtin that reads locals by name can read the name on that line.
//!
//! A slot is the parent's node kind and the child's field (`""` for a child outside every field).
//! The table was built from tree-sitter-python's `node-types.json`: every slot that can hold an
//! identifier, directly or through a supertype (`expression`, `primary_expression`, `pattern`,
//! `parameter`) or through a node the walk climbs (`Up`), has a row; `read_roles_tests.rs` checks
//! that against the grammar's `NODE_TYPES`, so a grammar bump that adds a slot fails a test.
use crate::ast::ParsedFile;
use crate::languages::Language;
use tree_sitter::Node;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// Evaluates the name: an operand, an argument, a call's callee, an attribute's or
    /// subscript's object, an iterable, a condition, a returned, raised, yielded or asserted
    /// value, a right-hand side, an augmented target, a default value, an annotation's type, a
    /// decorator, a `with` or `except` value, a `match` subject, an f-string field.
    Read,
    /// Binds or names without evaluating: a `def`/`class` name, a formal, a `for`, comprehension,
    /// walrus, `with`/`except .. as` or `match` capture target, an attribute name
    /// after `.`, a keyword argument's or keyword pattern's name, an import's names, alias and
    /// module path, `global`/`nonlocal`, a `del` target, a type parameter or type alias name.
    NotRead,
    /// A container that passes its own slot on: a tuple, list or starred element, parentheses,
    /// a pattern list, a type expression.
    Up,
    /// A component of a dotted name: in an import never a read; in a `match` pattern the first
    /// component of a value pattern (`Color.RED`) or of a class pattern's class is a read, and a
    /// lone name is a capture.
    Dotted,
    /// `with a as b` and a `match` alias `case p as b`, `except* E as e`: the name after `as` is
    /// bound, the expression before it is read.
    AfterAs,
    /// `a.B` in a type: the identifier child is the member name, the `type` child passes up.
    MemberType,
    /// An `as` target holding an attribute, subscript, tuple or list: an object or subscript
    /// read, any other position bound.
    AsTarget,
    /// The target of an assignment with a value binds the name, but stays in the reference
    /// search: rule U owns it, dropping the pair where it proves the line write-only and keeping
    /// it where a hidden reader may read the name on that line (`x = eval("x + 1")`,
    /// `python_prune::has_hidden_reader`). A bare annotation (`x: int`) is no read.
    AssignTarget,
    /// A PEP 695 `T: Bound` (or `T: (A, B)`): the first child names the parameter and passes up;
    /// the bound and the constraints are evaluated in the enclosing scope (review 1 finding 3).
    Constrained,
    /// A type parameter list's (or a generic subscript's) element: passes up, except a default
    /// (`[T = D]`), which the pinned grammar parses as an ERROR followed by the default's type
    /// (grammar extras between them skipped).
    TypeParam,
}

use Role::{
    AfterAs, AsTarget, AssignTarget, Constrained, Dotted, MemberType, NotRead, Read, TypeParam, Up,
};

/// (parent kind, field of the child, role). `""` is a child outside every field.
pub(super) const SLOTS: &[(&str, &str, Role)] = &[
    // Containers: the slot of the container decides.
    ("parenthesized_expression", "", Up),
    ("tuple", "", Up),
    ("list", "", Up),
    ("expression_list", "", Up),
    ("pattern_list", "", Up),
    ("tuple_pattern", "", Up),
    ("list_pattern", "", Up),
    ("list_splat", "", Up),
    ("parenthesized_list_splat", "", Up),
    ("type", "", Up),
    ("type_parameter", "", TypeParam),
    ("generic_type", "", Up),
    ("union_type", "", Up),
    ("constrained_type", "", Constrained),
    ("splat_type", "", Up),
    ("member_type", "", MemberType),
    ("dotted_name", "", Dotted),
    ("as_pattern", "", AfterAs),
    ("except_group_clause", "", AfterAs),
    ("as_pattern_target", "", AsTarget),
    ("as_pattern_target", "object", AsTarget),
    ("as_pattern_target", "attribute", AsTarget),
    ("as_pattern_target", "value", AsTarget),
    ("as_pattern_target", "subscript", AsTarget),
    // Reads.
    ("argument_list", "", Read),
    ("keyword_argument", "value", Read),
    ("dictionary_splat", "", Read),
    ("call", "function", Read),
    ("attribute", "object", Read),
    ("subscript", "value", Read),
    ("subscript", "subscript", Read),
    ("slice", "", Read),
    ("binary_operator", "left", Read),
    ("binary_operator", "right", Read),
    ("boolean_operator", "left", Read),
    ("boolean_operator", "right", Read),
    ("comparison_operator", "", Read),
    ("not_operator", "argument", Read),
    ("unary_operator", "argument", Read),
    ("conditional_expression", "", Read),
    ("await", "", Read),
    ("pair", "key", Read),
    ("pair", "value", Read),
    ("set", "", Read),
    ("list_comprehension", "body", Read),
    ("set_comprehension", "body", Read),
    ("generator_expression", "body", Read),
    ("for_in_clause", "right", Read),
    ("if_clause", "", Read),
    ("for_statement", "right", Read),
    ("while_statement", "condition", Read),
    ("if_statement", "condition", Read),
    ("elif_clause", "condition", Read),
    ("return_statement", "", Read),
    ("yield", "", Read),
    ("raise_statement", "", Read),
    ("raise_statement", "cause", Read),
    ("assert_statement", "", Read),
    ("expression_statement", "", Read),
    ("assignment", "right", Read),
    ("assignment", "type", Read),
    ("augmented_assignment", "left", Read),
    ("augmented_assignment", "right", Read),
    ("named_expression", "value", Read),
    ("lambda", "body", Read),
    ("default_parameter", "value", Read),
    ("typed_default_parameter", "value", Read),
    ("typed_default_parameter", "type", Read),
    ("typed_parameter", "type", Read),
    ("function_definition", "return_type", Read),
    ("decorator", "", Read),
    ("with_item", "value", Read),
    ("except_clause", "value", Read),
    ("match_statement", "subject", Read),
    ("interpolation", "expression", Read),
    ("format_expression", "expression", Read),
    ("type_alias_statement", "right", Read),
    ("print_statement", "argument", Read),
    ("chevron", "", Read),
    ("exec_statement", "code", Read),
    ("exec_statement", "", Read),
    // No reads.
    ("function_definition", "name", NotRead),
    ("function_definition", "type_parameters", NotRead),
    ("class_definition", "name", NotRead),
    ("class_definition", "type_parameters", NotRead),
    ("type_alias_statement", "left", NotRead),
    ("keyword_argument", "name", NotRead),
    ("attribute", "attribute", NotRead),
    ("assignment", "left", AssignTarget),
    ("named_expression", "name", NotRead),
    ("for_statement", "left", NotRead),
    ("for_in_clause", "left", NotRead),
    ("parameters", "", NotRead),
    ("lambda_parameters", "", NotRead),
    ("typed_parameter", "", NotRead),
    ("default_parameter", "name", NotRead),
    ("typed_default_parameter", "name", NotRead),
    ("list_splat_pattern", "", NotRead),
    ("dictionary_splat_pattern", "", NotRead),
    ("splat_pattern", "", NotRead),
    ("keyword_pattern", "", NotRead),
    // A `match` sequence or union pattern that climbs here holds captures (value and class
    // patterns are dotted names, `Dotted`).
    ("case_pattern", "", NotRead),
    ("union_pattern", "", NotRead),
    ("dict_pattern", "key", NotRead),
    ("except_clause", "alias", NotRead),
    ("aliased_import", "alias", NotRead),
    ("global_statement", "", NotRead),
    ("nonlocal_statement", "", NotRead),
    ("delete_statement", "", NotRead),
];

/// Pattern parents under which a dotted name is a value, class or capture pattern.
const PATTERN_PARENTS: &[&str] = &[
    "case_pattern",
    "class_pattern",
    "keyword_pattern",
    "union_pattern",
    "dict_pattern",
];

impl ParsedFile {
    /// Whether `node` is a Python identifier outside every read slot of the certificate. In a
    /// file with the hidden-reader hazard every identifier keeps main's answer (a read): a
    /// reader can read the name on that line (review 1 finding 1).
    pub(crate) fn is_python_non_read_name(&self, node: Node<'_>) -> bool {
        self.language == Language::Python
            && node.kind() == "identifier"
            && python_role(node) == Verdict::NotRead
            && !self.python_file_hidden_hazard()
    }

    /// Whether `node` is a Python identifier that only binds the target of an assignment with a
    /// value (`x = ..`, `x, y = ..`): it stays in the reference search for rule U but reads
    /// nothing, so rule D's line proof and the comprehension scope skip it (review 1 finding 2).
    /// False in a file with the hidden-reader hazard.
    pub(crate) fn is_python_assignment_binding(&self, node: Node<'_>) -> bool {
        self.language == Language::Python
            && node.kind() == "identifier"
            && python_role(node) == Verdict::Binding
            && !self.python_file_hidden_hazard()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Read,
    NotRead,
    /// The target of an assignment with a value (a read for the reference search, rule U's).
    Binding,
}

fn decide(read: bool) -> Verdict {
    if read {
        Verdict::Read
    } else {
        Verdict::NotRead
    }
}

/// The certificate: walk up through `Up` slots to the first slot that decides.
fn python_role(node: Node<'_>) -> Verdict {
    let mut child = node;
    while let Some(parent) = child.parent() {
        // Text the grammar gave no position keeps main's answer.
        if parent.is_error() {
            return Verdict::Read;
        }
        let kind = parent.kind();
        let rows = SLOTS.iter().filter(|row| row.0 == kind);
        // A kind whose rows are all `""` needs no field lookup (a scan of the parent's children,
        // which a long tuple or argument list would repeat per element): the closure test shows
        // that none of its fields can hold the climbing child.
        let field = if rows.clone().any(|row| !row.1.is_empty()) {
            field_of(parent, child).unwrap_or("")
        } else {
            ""
        };
        let Some(role) = rows.clone().find(|row| row.1 == field).map(|row| row.2) else {
            return Verdict::NotRead;
        };
        match role {
            Read => return Verdict::Read,
            NotRead => return Verdict::NotRead,
            Up => {}
            MemberType if child.kind() == "identifier" => return Verdict::NotRead,
            MemberType => {}
            Dotted => return decide(dotted_read(parent, child)),
            AfterAs => return decide(!preceded_by_as(child)),
            AsTarget => return decide(matches!(field, "object" | "value" | "subscript")),
            AssignTarget if parent.child_by_field_name("right").is_some() => {
                return Verdict::Binding
            }
            AssignTarget => return Verdict::NotRead,
            Constrained if parent.named_child(0).is_some_and(|n| n.id() == child.id()) => {}
            Constrained => return Verdict::Read,
            TypeParam if prev_non_extra(child).is_some_and(|n| n.is_error()) => {
                return Verdict::Read
            }
            TypeParam => {}
        }
        child = parent;
    }
    Verdict::NotRead
}

/// The previous named sibling that is no grammar extra (a comment or `line_continuation`): a
/// `\` + newline between a default's `=` and its type sits between the ERROR and the type
/// (PR #1111 review 2 finding 1). A recovery ERROR can itself be marked extra; it is never
/// skipped.
fn prev_non_extra(node: Node<'_>) -> Option<Node<'_>> {
    let mut prev = node.prev_named_sibling();
    while let Some(n) = prev.filter(|n| n.is_extra() && !n.is_error()) {
        prev = n.prev_named_sibling();
    }
    prev
}

/// The field `child` sits in within `parent`.
fn field_of(parent: Node<'_>, child: Node<'_>) -> Option<&'static str> {
    let mut cursor = parent.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    loop {
        if cursor.node().id() == child.id() {
            return cursor.field_name();
        }
        if !cursor.goto_next_sibling() {
            return None;
        }
    }
}

/// A dotted name's component: a read only as the first component of a `match` value pattern
/// (two or more components) or of a class pattern's class or a mapping key; an import's module
/// path, names and a lone capture are no read.
fn dotted_read(dotted: Node<'_>, ident: Node<'_>) -> bool {
    let Some(holder) = dotted.parent() else {
        return false;
    };
    if !PATTERN_PARENTS.contains(&holder.kind()) {
        return false;
    }
    let first = dotted.named_child(0).is_some_and(|n| n.id() == ident.id());
    first
        && (dotted.named_child_count() > 1
            || matches!(holder.kind(), "class_pattern" | "dict_pattern"))
}

fn preceded_by_as(node: Node<'_>) -> bool {
    node.prev_sibling()
        .is_some_and(|s| !s.is_named() && s.kind() == "as")
}

#[cfg(test)]
#[path = "read_roles_tests.rs"]
mod tests;
