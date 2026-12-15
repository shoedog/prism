//! The signature of a certified handler as the pilot script's `_hp_parameters` and `_hp_formal`
//! read it, for the one family S2 claims: a formal with a builtin scalar annotation (lane 6
//! port, S2; Refs #845).
//!
//! A formal is a claim candidate when its annotation provably names builtin scalars (`str`,
//! `int`, `float`, `bool`, `bytes`, `None`, joined by `|`) and its default is absent, `None` or
//! a literal. Everything else is classified by what it could do to the script's verdict on the
//! handler, because the full script refuses a registration (`_HP_INVALID`) for a formal this
//! slice cannot resolve: a captured name that is not a proved scalar, a marker default such as
//! `Path(...)`, an `Annotated` annotation. A formal that cannot make the script refuse and is
//! no claim here is inert; any other formal is unknown, and a handler with an unknown formal
//! yields no read (the interim rule, fail closed; S4a and S4b lift it).
use super::module::{ImportKind, ModuleCensus};
use super::syntax::{children, field, identifier, ungroup};
use crate::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// A set of builtin scalar kinds (`_HPType.scalars`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scalar(u8);

impl Scalar {
    pub const STR: Self = Self(1);
    pub const INT: Self = Self(2);
    pub const BOOL: Self = Self(8);
    pub const BYTES: Self = Self(16);
    pub const NONE: Self = Self(32);

    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "str" => Self::STR,
            "int" => Self::INT,
            "float" => Self(4),
            "bool" => Self::BOOL,
            "bytes" => Self::BYTES,
            _ => return None,
        })
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `scalars - {NoneType} == {kind}`.
    pub fn only(self, kind: Self) -> bool {
        self.0 & !Self::NONE.0 == kind.0
    }
}

/// One formal of `_hp_parameters`: a positional parameter after any `/`, or a keyword-only one.
pub(super) struct Formal<'t> {
    pub name: String,
    pub identifier: Node<'t>,
    /// The `type` node of the annotation, when there is one.
    pub annotation: Option<Node<'t>>,
    pub default: Option<Node<'t>>,
}

impl Formal<'_> {
    /// `ast.arg`'s span: the name through its annotation (the default is not part of it).
    pub fn span(&self) -> (usize, usize) {
        let end = self
            .annotation
            .map_or(self.identifier.end_byte(), |a| a.end_byte());
        (self.identifier.start_byte(), end)
    }
}

/// `_hp_parameters(def)`: positional-only parameters, `*args` and `**kwargs` are not formals.
pub(super) fn formals<'t>(file: &ParsedFile, def: Node<'t>) -> Vec<Formal<'t>> {
    let mut out = Vec::new();
    let Some(parameters) = field(def, "parameters") else {
        return out;
    };
    for parameter in children(parameters) {
        let (name, annotation, default) = match parameter.kind() {
            "positional_separator" => {
                out.clear();
                continue;
            }
            "identifier" => (parameter, None, None),
            "typed_parameter" => match children(parameter).first() {
                Some(&name) => (name, field(parameter, "type"), None),
                None => continue,
            },
            "default_parameter" => match field(parameter, "name") {
                Some(name) => (name, None, field(parameter, "value")),
                None => continue,
            },
            "typed_default_parameter" => match field(parameter, "name") {
                Some(name) => (name, field(parameter, "type"), field(parameter, "value")),
                None => continue,
            },
            _ => continue,
        };
        if name.kind() == "identifier" {
            out.push(Formal {
                name: identifier(file, name),
                identifier: name,
                annotation,
                default,
            });
        }
    }
    out
}

/// What S2 makes of a formal.
pub(super) enum Class {
    /// A builtin scalar annotation with an accepted default: a claim candidate.
    Scalar(Scalar),
    /// No claim here, and nothing the script could refuse the handler for.
    Inert,
    /// A formal that could make the script refuse the handler and that S2 cannot resolve.
    Unknown,
}

/// `captured` is every name any registration of the handler captures from its path.
pub(super) fn classify(
    file: &ParsedFile,
    census: &ModuleCensus,
    formal: &Formal<'_>,
    captured: &BTreeSet<String>,
) -> Class {
    if formal
        .default
        .is_some_and(|default| !literal(file, default))
    {
        return Class::Unknown;
    }
    let Some(annotation) = formal.annotation else {
        return Class::Inert;
    };
    match scalar_kinds(file, census, annotation, 0) {
        Some(kinds) if kinds != Scalar::NONE => Class::Scalar(kinds),
        Some(_) => Class::Inert,
        None if could_be_annotated(file, census, annotation) || captured.contains(&formal.name) => {
            Class::Unknown
        }
        None => Class::Inert,
    }
}

/// The expression an annotation spells: `type` wrappers and parentheses peeled.
pub(super) fn expression(annotation: Node<'_>) -> Node<'_> {
    let mut node = annotation;
    loop {
        let inner = ungroup(node);
        match children(inner).as_slice() {
            [only] if inner.kind() == "type" => node = *only,
            _ => return inner,
        }
    }
}

/// `_hp_type` restricted to scalars: `None`, an unshadowed builtin scalar name, or a `|` union of
/// those, to the script's nesting depth.
fn scalar_kinds(
    file: &ParsedFile,
    census: &ModuleCensus,
    node: Node<'_>,
    depth: usize,
) -> Option<Scalar> {
    if depth > 16 {
        return None;
    }
    let node = expression(node);
    match node.kind() {
        "none" => Some(Scalar::NONE),
        "identifier" => {
            let name = identifier(file, node);
            Scalar::named(&name).filter(|_| !shadowed(census, &name))
        }
        "binary_operator" if field(node, "operator").is_some_and(|op| op.kind() == "|") => {
            let left = scalar_kinds(file, census, field(node, "left")?, depth + 1)?;
            let right = scalar_kinds(file, census, field(node, "right")?, depth + 1)?;
            Some(left.union(right))
        }
        _ => None,
    }
}

/// A builtin name the module may rebind (`_hp_type`: a star import, a module binding or poison).
fn shadowed(census: &ModuleCensus, name: &str) -> bool {
    census.star() || census.bindings().contains_key(name) || census.poison().contains(name)
}

/// Whether the script's `_hp_fast_field` is `_HP_INVALID` for `formal` at a site capturing
/// `captures`, for the one branch S2 decides (design K4; `port/s2/k/INVALID-TABLE.md` row 6): no
/// marker (the default is absent or a literal, the annotation no subscript), the formal is
/// captured, and its annotation is the bare unshadowed `dict` or `list` (`_hp_type` gives a
/// container, not a scalar). Every other branch needs a marker or a type this slice does not
/// prove; it is left to S4a, S4b, S5 and S7 (the interim rule keeps such a handler's reads out).
pub(super) fn uninstallable(
    file: &ParsedFile,
    census: &ModuleCensus,
    formal: &Formal<'_>,
    captures: &[(String, String)],
) -> bool {
    if formal
        .default
        .is_some_and(|default| !literal(file, default))
    {
        return false;
    }
    let Some(annotation) = formal.annotation.map(expression) else {
        return false;
    };
    let container = annotation.kind() == "identifier"
        && matches!(identifier(file, annotation).as_str(), "dict" | "list")
        && !shadowed(census, &identifier(file, annotation));
    container && captures.iter().any(|(name, _)| *name == formal.name)
}

/// Whether the annotation is a subscript the script could read as `Annotated[..]`: its base is
/// the single `from` import of a member named `Annotated`, or an attribute named `Annotated`
/// (`native` takes the spelled member name from the import, so no other base can resolve to it).
fn could_be_annotated(file: &ParsedFile, census: &ModuleCensus, annotation: Node<'_>) -> bool {
    let node = expression(annotation);
    let base = match node.kind() {
        "generic_type" => children(node).first().copied(),
        "subscript" => field(node, "value"),
        _ => None,
    };
    let Some(base) = base.map(ungroup) else {
        return false;
    };
    match base.kind() {
        "identifier" => match census.single_import(&identifier(file, base)) {
            Some((ImportKind::From, binding)) => binding
                .import
                .as_ref()
                .is_some_and(|import| import.name == "Annotated"),
            _ => false,
        },
        "attribute" => field(base, "attribute")
            .is_some_and(|attribute| identifier(file, attribute) == "Annotated"),
        _ => false,
    }
}

/// `_hp_literal`: a `str`, `bytes`, `int`, `float`, `bool` or `None` constant, or a signed
/// number (not complex, not an f-string, not a template string).
pub(super) fn literal(file: &ParsedFile, node: Node<'_>) -> bool {
    let node = ungroup(node);
    match node.kind() {
        "none" | "true" | "false" => true,
        "integer" | "float" => !file.node_text(&node).ends_with(['j', 'J']),
        "string" => plain_string(file, node),
        "concatenated_string" => children(node)
            .into_iter()
            .all(|part| part.kind() == "string" && plain_string(file, part)),
        "unary_operator" => {
            let signed = field(node, "operator").is_some_and(|op| matches!(op.kind(), "-" | "+"));
            signed
                && field(node, "argument")
                    .map(ungroup)
                    .is_some_and(|argument| {
                        matches!(argument.kind(), "integer" | "float")
                            && !file.node_text(&argument).ends_with(['j', 'J'])
                    })
        }
        _ => false,
    }
}

/// A string literal without an `f` or `t` prefix (a `str` or `bytes` constant).
fn plain_string(file: &ParsedFile, node: Node<'_>) -> bool {
    let text = file.node_text(&node);
    let quote = text.find(['\'', '"']).unwrap_or(0);
    !text[..quote].to_ascii_lowercase().contains(['f', 't'])
}
