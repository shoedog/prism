//! The declaration census of one spelling in one callable (or the program).
//!
//! Part 1 resolves a read by exclusion: the spelling must have exactly one declaration in the
//! owner's whole subtree (nested callables and classes included), that declaration must be the
//! edge's source token, and no occurrence may write it. A read of such a spelling inside the
//! owner is a read of the origin or of a binding outside the owner, which the order check
//! excludes by scope. Any occurrence the tables below cannot classify refuses the whole name.

use super::{ancestors, certificate, line, ProofRefusal};
use prism::ast::ParsedFile;
use prism::data_flow::VarLocation;
use tree_sitter::Node;

/// Spellings whose presence can write or rename locals at run time. A direct `eval` reads and
/// writes the caller's scope, and `with` makes every name a possible property.
pub(super) const DYNAMIC: &[&str] = &["eval"];
const DYNAMIC_STATEMENTS: &[&str] = &["with_statement"];
const SCOPING_DECLARATIONS: &[&str] = &["enum_declaration"];
const LOOPS: &[&str] = &[
    "for_statement",
    "for_in_statement",
    "while_statement",
    "do_statement",
];
const MAPPED_ARGUMENTS: &str = "arguments";

/// Identifier-like kinds whose spelling can name a binding.
const NAME_KINDS: &[&str] = &[
    "identifier",
    "shorthand_property_identifier",
    "shorthand_property_identifier_pattern",
    "type_identifier",
];

/// Ancestor edges that store into an expression below them. A member or subscript target is
/// counted as a write of its root (a superset: Part 2 separates slot writes from heap writes).
pub(super) const WRITE_POSITIONS: &[(&str, &str)] = &[
    ("assignment_expression", "left"),
    ("augmented_assignment_expression", "left"),
    ("update_expression", "argument"),
    ("for_in_statement", "left"),
];

/// Pattern node kinds: an identifier under one binds or assigns, defaults included.
const PATTERNS: &[&str] = &[
    "object_pattern",
    "array_pattern",
    "rest_pattern",
    "assignment_pattern",
    "object_assignment_pattern",
    "pair_pattern",
];

/// Parents under which an identifier is a value read, with the field that must hold it when
/// the parent has several expression children (`None`: any child).
pub(super) const READ_POSITIONS: &[(&str, Option<&str>)] = &[
    ("arguments", None),
    ("array", None),
    ("sequence_expression", None),
    ("binary_expression", None),
    ("parenthesized_expression", None),
    ("template_substitution", None),
    ("spread_element", None),
    ("return_statement", None),
    ("expression_statement", None),
    ("await_expression", None),
    ("yield_expression", None),
    ("ternary_expression", None),
    ("throw_statement", None),
    ("jsx_expression", None),
    ("computed_property_name", None),
    ("non_null_expression", None),
    ("as_expression", None),
    ("satisfies_expression", None),
    ("type_assertion", None),
    ("unary_expression", None),
    ("class_heritage", None),
    ("call_expression", Some("function")),
    ("new_expression", Some("constructor")),
    ("member_expression", Some("object")),
    ("subscript_expression", None),
    ("pair", Some("value")),
    ("variable_declarator", Some("value")),
    ("assignment_expression", Some("right")),
    ("augmented_assignment_expression", Some("right")),
    ("arrow_function", Some("body")),
    ("for_in_statement", Some("right")),
    ("switch_case", Some("value")),
    ("field_definition", Some("value")),
    ("public_field_definition", Some("value")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declared {
    /// A plain identifier formal of a callable (JS formal, single arrow parameter, TS plain
    /// required parameter).
    Formal,
    /// The name of a `variable_declarator`.
    Declarator,
    /// Any other declaring form: default, rest, optional, catch, loop, import, function or
    /// class name.
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Read,
    Declaration(Declared),
    Written,
    Unclassified,
}

pub(super) struct Inventory<'a> {
    owner: Node<'a>,
    occurrences: Vec<(Node<'a>, Class)>,
    uses_arguments: bool,
}

impl<'a> Inventory<'a> {
    pub(super) fn owner(&self) -> Node<'a> {
        self.owner
    }

    pub(super) fn class_of(&self, node: Node<'a>) -> Option<Class> {
        self.occurrences
            .iter()
            .find(|(candidate, _)| *candidate == node)
            .map(|&(_, class)| class)
    }
}

pub(super) enum OriginKind<'a> {
    Formal {
        callable: Node<'a>,
    },
    Declarator {
        declarator: Node<'a>,
        list: Node<'a>,
    },
}

pub(super) struct Origin<'a> {
    pub(super) token: Node<'a>,
    pub(super) kind: OriginKind<'a>,
}

fn field_is(parent: Node<'_>, field: &str, child: Node<'_>) -> bool {
    parent.child_by_field_name(field) == Some(child)
}

fn plain_typed_parameter(parameter: Node<'_>) -> bool {
    let mut cursor = parameter.walk();
    let mut named = parameter.named_children(&mut cursor);
    // A default (`= clean`) is a store at entry and, with an identifier, a second named child.
    parameter.child_by_field_name("value").is_none()
        && named.all(|child| matches!(child.kind(), "identifier" | "type_annotation" | "comment"))
}

/// Declarations are recognised by their direct parent edge.
fn declaration(node: Node<'_>, parent: Node<'_>) -> Option<Declared> {
    let named = |field| field_is(parent, field, node);
    Some(match parent.kind() {
        "variable_declarator" if named("name") => Declared::Declarator,
        "formal_parameters" => Declared::Formal,
        "arrow_function" if named("parameter") => Declared::Formal,
        "required_parameter" if named("pattern") && plain_typed_parameter(parent) => {
            Declared::Formal
        }
        "required_parameter" | "optional_parameter" if named("pattern") => Declared::Unsupported,
        "function_declaration"
        | "generator_function_declaration"
        | "function_expression"
        | "generator_function"
        | "function"
        | "class_declaration"
        | "class"
        | "abstract_class_declaration"
            if named("name") =>
        {
            Declared::Unsupported
        }
        "catch_clause" if named("parameter") => Declared::Unsupported,
        "for_in_statement" if named("left") && parent.child_by_field_name("kind").is_some() => {
            Declared::Unsupported
        }
        "import_clause"
        | "import_specifier"
        | "namespace_import"
        | "import_require_clause"
        | "import_alias" => Declared::Unsupported,
        _ => return None,
    })
}

fn writes(node: Node<'_>) -> bool {
    let mut child = node;
    while let Some(parent) = child.parent() {
        let kind = parent.kind();
        let stored = WRITE_POSITIONS
            .iter()
            .any(|&(edge, field)| edge == kind && field_is(parent, field, child))
            || PATTERNS.contains(&kind)
            || (kind == "unary_expression" && has_token(parent, "delete"));
        if stored {
            return true;
        }
        child = parent;
    }
    false
}

fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor);
    children.any(|child| !child.is_named() && child.kind() == token)
}

fn read_position(node: Node<'_>, parent: Node<'_>) -> bool {
    READ_POSITIONS.iter().any(|&(kind, field)| {
        kind == parent.kind() && field.is_none_or(|field| field_is(parent, field, node))
    })
}

pub(super) fn classify(node: Node<'_>) -> Class {
    let Some(parent) = node.parent() else {
        return Class::Unclassified;
    };
    if node.kind() == "type_identifier" {
        return match declaration(node, parent) {
            Some(declared) => Class::Declaration(declared),
            None => Class::Read,
        };
    }
    if ancestors(node).any(|ancestor| ancestor.kind() == "import_statement") {
        return Class::Declaration(Declared::Unsupported);
    }
    if let Some(declared) = declaration(node, parent) {
        return Class::Declaration(declared);
    }
    if writes(node) {
        return Class::Written;
    }
    if node.kind() == "shorthand_property_identifier" || read_position(node, parent) {
        return Class::Read;
    }
    Class::Unclassified
}

fn walk<'a>(
    root: Node<'a>,
    mut visit: impl FnMut(Node<'a>) -> Result<(), ProofRefusal>,
) -> Result<(), ProofRefusal> {
    let mut cursor = root.walk();
    loop {
        visit(cursor.node())?;
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.node() == root {
                return Ok(());
            }
            if cursor.goto_next_sibling() {
                break;
            }
            cursor.goto_parent();
        }
    }
}

/// Owner-wide refusals that hold whatever the spelling: recovery, `with`, direct `eval` and any
/// escaped identifier spelling. Returns whether the owner mentions `arguments`.
pub(super) fn screen<'a>(parsed: &'a ParsedFile, owner: Node<'a>) -> Result<bool, ProofRefusal> {
    if owner.has_error() || parsed.tree.root_node().has_error() {
        return Err(ProofRefusal::ParseRecovery);
    }
    if ancestors(owner).any(|node| DYNAMIC_STATEMENTS.contains(&node.kind())) {
        return Err(ProofRefusal::DynamicScope);
    }
    let mut uses_arguments = false;
    walk(owner, |node| {
        let kind = node.kind();
        if DYNAMIC_STATEMENTS.contains(&kind) {
            return Err(ProofRefusal::DynamicScope);
        }
        // Enum members are in scope in every initialiser of the enum, shadowing the spelling.
        if SCOPING_DECLARATIONS.contains(&kind) {
            return Err(ProofRefusal::EnumScope);
        }
        if !NAME_KINDS.contains(&kind) {
            return Ok(());
        }
        let text = parsed.node_text(&node);
        // Only name tokens are scanned: backslashes in strings, regexes and templates are inert.
        if text.contains('\\') {
            return Err(ProofRefusal::EscapedIdentifier);
        }
        if kind == "identifier" && DYNAMIC.contains(&text) {
            return Err(ProofRefusal::DynamicScope);
        }
        uses_arguments |= text == MAPPED_ARGUMENTS;
        Ok(())
    })?;
    Ok(uses_arguments)
}

/// Census every occurrence of `name` in the owner's subtree, after `screen`.
pub(super) fn inventory<'a>(
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    name: &str,
    uses_arguments: bool,
) -> Result<Inventory<'a>, ProofRefusal> {
    let mut occurrences = Vec::new();
    walk(owner, |node| {
        if NAMESPACES.contains(&node.kind())
            && node.child_by_field_name("name").is_some_and(|segments| {
                parsed
                    .node_text(&segments)
                    .split('.')
                    .any(|s| s.trim() == name)
            })
        {
            return Err(ProofRefusal::NamespaceScope);
        }
        if NAME_KINDS.contains(&node.kind()) && parsed.node_text(&node) == name {
            occurrences.push((node, classify(node)));
        }
        Ok(())
    })?;
    Ok(Inventory {
        owner,
        occurrences,
        uses_arguments,
    })
}

/// The identifier token an edge's definition endpoint names exactly.
pub(super) fn source_token<'a>(
    parsed: &'a ParsedFile,
    from: &VarLocation,
) -> Result<Node<'a>, ProofRefusal> {
    let range = from.start_byte..from.end_byte;
    let token = (!range.is_empty())
        .then(|| {
            parsed
                .tree
                .root_node()
                .descendant_for_byte_range(range.start, range.end)
        })
        .flatten()
        .filter(|node| node.byte_range() == range && NAME_KINDS.contains(&node.kind()))
        .filter(|node| node.child_count() == 0)
        .ok_or(ProofRefusal::NoSourceToken)?;
    Ok(token)
}

/// The identifier read an edge's use endpoint names: exactly, or a zero-width point inside it.
pub(super) fn destination<'a>(
    parsed: &'a ParsedFile,
    to: &VarLocation,
) -> Result<Node<'a>, ProofRefusal> {
    let end = if to.end_byte > to.start_byte {
        to.end_byte
    } else {
        to.start_byte + 1
    };
    let node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(to.start_byte, end)
        .filter(|node| node.kind() == "identifier")
        .filter(|node| {
            to.end_byte <= to.start_byte || node.byte_range() == (to.start_byte..to.end_byte)
        })
        .ok_or(ProofRefusal::EdgeMismatch)?;
    // A type position names no runtime read, and the bytes must sit on the nominated line.
    if certificate::erased_context(parsed, node) {
        return Err(ProofRefusal::ErasedContext);
    }
    if line(node) != to.line {
        return Err(ProofRefusal::EdgeMismatch);
    }
    Ok(node)
}

/// Namespaces and modules open a scope whose exported members shadow the spelling, and a
/// dotted name (`namespace A.x`) declares each of its segments.
const NAMESPACES: &[&str] = &["internal_module", "module"];

pub(super) fn in_namespace(node: Node<'_>) -> bool {
    ancestors(node).any(|ancestor| NAMESPACES.contains(&ancestor.kind()))
}

/// Resolve the source token to the one supported declaration of its spelling in the owner.
pub(super) fn origin<'a>(
    inventory: &Inventory<'a>,
    token: Node<'a>,
) -> Result<Origin<'a>, ProofRefusal> {
    let class = inventory.class_of(token).ok_or(ProofRefusal::WrongOwner)?;
    if in_namespace(token) {
        return Err(ProofRefusal::NamespaceScope);
    }
    let kind = match class {
        Class::Declaration(Declared::Formal) => {
            let callable = ancestors(token)
                .skip(1)
                .find(|node| !matches!(node.kind(), "formal_parameters" | "required_parameter"))
                .filter(|&node| node == inventory.owner())
                .ok_or(ProofRefusal::WrongOwner)?;
            OriginKind::Formal { callable }
        }
        Class::Declaration(Declared::Declarator) => {
            let declarator = token.parent().ok_or(ProofRefusal::UnsupportedOrigin)?;
            let declaration = declarator
                .parent()
                .filter(|node| {
                    matches!(node.kind(), "lexical_declaration" | "variable_declaration")
                })
                .ok_or(ProofRefusal::UnsupportedOrigin)?;
            let list = declaration
                .parent()
                .filter(|node| matches!(node.kind(), "statement_block" | "program"))
                .ok_or(ProofRefusal::UnsupportedOrigin)?;
            if declarator.child_by_field_name("value").is_none() {
                return Err(ProofRefusal::UnsupportedOrigin);
            }
            if declaration.kind() == "variable_declaration" {
                let owner = inventory.owner();
                // A `var` scoped to the program, however deep in blocks it sits, is a property
                // of the global object, which writes that spell no identifier
                // (`globalThis.x = ..`) can replace. Only a static block bounds the scope.
                let bounded = ancestors(declarator)
                    .take_while(|node| *node != owner)
                    .any(|node| node.kind() == "class_static_block");
                if owner.kind() == "program" && !bounded {
                    return Err(ProofRefusal::UnsupportedOrigin);
                }
                // One slot shared by every iteration: a deferred reader sees a later store.
                let looped = ancestors(declarator)
                    .take_while(|node| *node != owner)
                    .any(|node| LOOPS.contains(&node.kind()));
                if looped {
                    return Err(ProofRefusal::LoopCarried);
                }
            }
            OriginKind::Declarator { declarator, list }
        }
        _ => return Err(ProofRefusal::UnsupportedOrigin),
    };
    let other =
        |node: Node<'_>, class: Class| node != token && matches!(class, Class::Declaration(_));
    if inventory
        .occurrences
        .iter()
        .any(|&(node, class)| other(node, class))
    {
        return Err(ProofRefusal::AmbiguousDeclaration);
    }
    if inventory
        .occurrences
        .iter()
        .any(|&(_, class)| class == Class::Written)
    {
        return Err(ProofRefusal::Written);
    }
    if inventory
        .occurrences
        .iter()
        .any(|&(_, class)| class == Class::Unclassified)
    {
        return Err(ProofRefusal::UnclassifiedOccurrence);
    }
    if matches!(kind, OriginKind::Formal { .. }) && inventory.uses_arguments {
        return Err(ProofRefusal::MappedArguments);
    }
    Ok(Origin { token, kind })
}
