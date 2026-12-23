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
//!
//! A row also says when its slot runs (`When`), for the pair certificate of `cfg/py_pair.rs`.
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeMap;
use std::sync::OnceLock;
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

/// When the child of a slot runs, seen from the scope its parent stands in (Refs #1085, S4.1). Read off
/// the syntax alone, whatever the file names: a hidden reader changes no value here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum When {
    /// Where its parent does.
    Eager,
    /// When the lambda is called.
    Lambda,
    /// When the generator is consumed: the body, the filters and every iterable but the first. The same
    /// clauses of a list, set or dict comprehension run in place, and so does the first iterable.
    Genexp,
    /// Never, at once or on demand: it depends on the Python version and on a `__future__` import.
    Annotation,
    /// On demand: a type parameter's bound or default, the value of a `type` alias.
    TypeParam,
    /// In a scope of its own: the body of a nested `def` or `class`, a formal of one.
    Nested,
}

use When::{Annotation, Eager, Genexp, Lambda, Nested, TypeParam as OnDemand};

impl When {
    /// The time of a slot with this value inside a position that runs at `outer`. A nested body wins over
    /// everything and a lambda over the rest; otherwise the outermost deferral decides.
    pub(crate) fn within(self, outer: When) -> When {
        match (outer, self) {
            (Nested, _) | (_, Nested) => Nested,
            (Lambda, _) | (_, Lambda) => Lambda,
            (Eager, slot) => slot,
            (outer, _) => outer,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Eager => "eager",
            Lambda => "lambda",
            Genexp => "genexp",
            Annotation => "annotation",
            OnDemand => "typeparam",
            Nested => "nested",
        }
    }
}

/// When the child in `field` of a `kind` node runs (`Genexp` as documented there). A slot without a row
/// holds no name itself (`if_statement.consequence`) and runs in place.
pub(crate) fn evaluated(kind: &str, field: &str) -> When {
    type Deferred = BTreeMap<&'static str, Vec<(&'static str, When)>>;
    static DEFERRED: OnceLock<Deferred> = OnceLock::new();
    let deferred = DEFERRED.get_or_init(|| {
        let mut out = Deferred::new();
        for &(kind, field, _, when) in SLOTS.iter().filter(|row| row.3 != Eager) {
            out.entry(kind).or_default().push((field, when));
        }
        out
    });
    let rows = deferred.get(kind).map_or(&[][..], Vec::as_slice);
    rows.iter()
        .find(|row| row.0 == field)
        .map_or(Eager, |row| row.1)
}

/// Whether the identifier `node` stands in a read slot, whatever the file names.
pub(crate) fn reads_name(node: Node<'_>) -> bool {
    python_role(node) == Verdict::Read
}

/// (parent kind, field of the child, role, time). `""` is a child outside every field.
pub(super) const SLOTS: &[(&str, &str, Role, When)] = &[
    // Containers: the slot of the container decides.
    ("parenthesized_expression", "", Up, Eager),
    ("tuple", "", Up, Eager),
    ("list", "", Up, Eager),
    ("expression_list", "", Up, Eager),
    ("pattern_list", "", Up, Eager),
    ("tuple_pattern", "", Up, Eager),
    ("list_pattern", "", Up, Eager),
    ("list_splat", "", Up, Eager),
    ("parenthesized_list_splat", "", Up, Eager),
    ("type", "", Up, Eager),
    ("type_parameter", "", TypeParam, Eager),
    ("generic_type", "", Up, Eager),
    ("union_type", "", Up, Eager),
    ("constrained_type", "", Constrained, Eager),
    ("splat_type", "", Up, Eager),
    ("member_type", "", MemberType, Eager),
    ("dotted_name", "", Dotted, Eager),
    ("as_pattern", "", AfterAs, Eager),
    ("except_group_clause", "", AfterAs, Eager),
    ("as_pattern_target", "", AsTarget, Eager),
    ("as_pattern_target", "object", AsTarget, Eager),
    ("as_pattern_target", "attribute", AsTarget, Eager),
    ("as_pattern_target", "value", AsTarget, Eager),
    ("as_pattern_target", "subscript", AsTarget, Eager),
    // Reads.
    ("argument_list", "", Read, Eager),
    ("keyword_argument", "value", Read, Eager),
    ("dictionary_splat", "", Read, Eager),
    ("call", "function", Read, Eager),
    ("attribute", "object", Read, Eager),
    ("subscript", "value", Read, Eager),
    ("subscript", "subscript", Read, Eager),
    ("slice", "", Read, Eager),
    ("binary_operator", "left", Read, Eager),
    ("binary_operator", "right", Read, Eager),
    ("boolean_operator", "left", Read, Eager),
    ("boolean_operator", "right", Read, Eager),
    ("comparison_operator", "", Read, Eager),
    ("not_operator", "argument", Read, Eager),
    ("unary_operator", "argument", Read, Eager),
    ("conditional_expression", "", Read, Eager),
    ("await", "", Read, Eager),
    ("pair", "key", Read, Eager),
    ("pair", "value", Read, Eager),
    ("set", "", Read, Eager),
    ("list_comprehension", "body", Read, Eager),
    ("set_comprehension", "body", Read, Eager),
    ("generator_expression", "body", Read, Genexp),
    ("for_in_clause", "right", Read, Genexp),
    ("if_clause", "", Read, Genexp),
    ("for_statement", "right", Read, Eager),
    ("while_statement", "condition", Read, Eager),
    ("if_statement", "condition", Read, Eager),
    ("elif_clause", "condition", Read, Eager),
    ("return_statement", "", Read, Eager),
    ("yield", "", Read, Eager),
    ("raise_statement", "", Read, Eager),
    ("raise_statement", "cause", Read, Eager),
    ("assert_statement", "", Read, Eager),
    ("expression_statement", "", Read, Eager),
    ("assignment", "right", Read, Eager),
    ("assignment", "type", Read, Annotation),
    ("augmented_assignment", "left", Read, Eager),
    ("augmented_assignment", "right", Read, Eager),
    ("named_expression", "value", Read, Eager),
    ("lambda", "body", Read, Lambda),
    ("default_parameter", "value", Read, Eager),
    ("typed_default_parameter", "value", Read, Eager),
    ("typed_default_parameter", "type", Read, Annotation),
    ("typed_parameter", "type", Read, Annotation),
    ("function_definition", "return_type", Read, Annotation),
    ("decorator", "", Read, Eager),
    ("with_item", "value", Read, Eager),
    ("except_clause", "value", Read, Eager),
    ("match_statement", "subject", Read, Eager),
    ("interpolation", "expression", Read, Eager),
    ("format_expression", "expression", Read, Eager),
    ("type_alias_statement", "right", Read, OnDemand),
    ("print_statement", "argument", Read, Eager),
    ("chevron", "", Read, Eager),
    ("exec_statement", "code", Read, Eager),
    ("exec_statement", "", Read, Eager),
    // No reads.
    ("function_definition", "name", NotRead, Eager),
    ("function_definition", "type_parameters", NotRead, OnDemand),
    ("class_definition", "name", NotRead, Eager),
    ("class_definition", "type_parameters", NotRead, OnDemand),
    ("type_alias_statement", "left", NotRead, OnDemand),
    ("keyword_argument", "name", NotRead, Eager),
    ("attribute", "attribute", NotRead, Eager),
    ("assignment", "left", AssignTarget, Eager),
    ("named_expression", "name", NotRead, Eager),
    ("for_statement", "left", NotRead, Eager),
    ("for_in_clause", "left", NotRead, Genexp),
    ("parameters", "", NotRead, Eager),
    ("lambda_parameters", "", NotRead, Eager),
    ("typed_parameter", "", NotRead, Nested),
    ("default_parameter", "name", NotRead, Nested),
    ("typed_default_parameter", "name", NotRead, Nested),
    ("list_splat_pattern", "", NotRead, Eager),
    ("dictionary_splat_pattern", "", NotRead, Eager),
    ("splat_pattern", "", NotRead, Eager),
    ("keyword_pattern", "", NotRead, Eager),
    // A `match` sequence or union pattern that climbs here holds captures (value and class
    // patterns are dotted names, `Dotted`).
    ("case_pattern", "", NotRead, Eager),
    ("union_pattern", "", NotRead, Eager),
    ("dict_pattern", "key", NotRead, Eager),
    ("except_clause", "alias", NotRead, Eager),
    ("aliased_import", "alias", NotRead, Eager),
    ("global_statement", "", NotRead, Eager),
    ("nonlocal_statement", "", NotRead, Eager),
    ("delete_statement", "", NotRead, Eager),
    // Bodies that run when they are called or as a scope of their own. They hold statements, no name.
    ("function_definition", "body", NotRead, Nested),
    ("class_definition", "body", NotRead, Nested),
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
