//! Runtime argument positions through array-literal spreads (a port of the offline classifier's
//! `dense_elements` and `expansion`), for the slot proof and the element fence. Lane 9's standard
//! array-iterator assumption applies: runtime patching of the iterator is out of model.

use tree_sitter::Node;

use super::syntax::{children, covers, span, unwrap_wrappers};

const SPREADS: [&str; 4] = [
    "list_splat",
    "dictionary_splat",
    "spread_element",
    "variadic_argument",
];

pub(super) fn is_spread(node: Node<'_>) -> bool {
    SPREADS.contains(&node.kind())
}

/// The elements of a dense array literal (parentheses and erased TS wrappers peeled): no hole,
/// no spread element, no parse error. `[] as []` is dense with zero elements; a tuple assertion
/// on any other expression proves no length.
pub(super) fn dense_elements(node: Option<Node<'_>>) -> Option<Vec<Node<'_>>> {
    let node = spread_operand(node)?;
    if node.kind() != "array" || node.has_error() {
        return None;
    }
    let mut elements = Vec::new();
    let mut needs_value = true;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.is_extra() || matches!(child.kind(), "[" | "]") {
            continue;
        }
        if child.kind() == "," {
            if needs_value {
                return None;
            }
            needs_value = true;
        } else if child.is_named() {
            if is_spread(child) || !needs_value {
                return None;
            }
            elements.push(child);
            needs_value = false;
        }
    }
    Some(elements)
}

/// The operand of a spread, with the same unwrapping as `ParsedFile::spread_argument_operand`:
/// parentheses and erased TS wrappers, and a TS/TSX instantiation expression's value (its type
/// arguments are erased, `([0] as G)<number>`).
fn spread_operand(node: Option<Node<'_>>) -> Option<Node<'_>> {
    let mut node = node;
    loop {
        let peeled = unwrap_wrappers(node)?;
        if peeled.kind() != "instantiation_expression" {
            return Some(peeled);
        }
        node = children(peeled).first().copied();
    }
}

/// Does `value` deliver the actual as its own value? The actual may be wrapped only by
/// parentheses and TS `as`/`!`/`satisfies`/angle assertions; a comma sequence, conditional,
/// `&&`/`||`/`??`, `void e` or any other expression that merely contains it may discard it.
pub(super) fn delivers(value: Node<'_>, actual: (usize, usize)) -> bool {
    let Some(peeled) = unwrap_wrappers(Some(value)) else {
        return false;
    };
    let (start, end) = span(peeled);
    actual.0 <= start && end <= actual.1 || (start, end) == actual
}

/// Where the selected actual sits at runtime.
pub(super) struct Position<'a> {
    /// The least runtime position: each preceding ordinary argument counts one and each dense
    /// literal spread its length; an unknown spread counts zero (and clears `exact`).
    pub minimum: usize,
    /// No preceding spread has an unknown length, so `minimum` is the position.
    pub exact: bool,
    /// The element of the selected dense literal spread that holds the actual.
    pub element: Option<Node<'a>>,
    /// The selected argument is ordinary, or a dense literal spread that holds the actual once.
    pub yielded: bool,
    /// An element of the selected dense spread contains the actual without delivering it as its
    /// own value (`...[void t]`): `Unknown` once no independent check refuses (`minimum` keeps
    /// the element's index).
    pub contained_only: bool,
}

pub(super) fn expansion<'a>(
    args: &[Node<'a>],
    selected: usize,
    actual: (usize, usize),
) -> Position<'a> {
    let mut minimum = 0;
    let mut exact = true;
    for arg in &args[..selected] {
        if !is_spread(*arg) {
            minimum += 1;
        } else if let Some(elements) = dense_elements(children(*arg).first().copied()) {
            minimum += elements.len();
        } else {
            exact = false;
        }
    }
    let arg = args[selected];
    if !is_spread(arg) {
        return Position {
            minimum,
            exact,
            element: None,
            yielded: true,
            contained_only: false,
        };
    }
    let elements = dense_elements(children(arg).first().copied());
    let yielded = elements.is_some();
    let held: Vec<_> = elements
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter(|(_, element)| covers(*element, actual))
        .collect();
    match held.as_slice() {
        [(k, element)] if !delivers(*element, actual) => Position {
            minimum: minimum + k,
            exact,
            element: None,
            yielded,
            contained_only: true,
        },
        [(k, element)] => Position {
            minimum: minimum + k,
            exact,
            element: Some(*element),
            yielded: true,
            contained_only: false,
        },
        _ => Position {
            minimum,
            exact,
            element: None,
            yielded,
            contained_only: false,
        },
    }
}

/// `void e`.
fn is_void(node: Node<'_>) -> bool {
    node.kind() == "unary_expression"
        && node
            .child_by_field_name("operator")
            .is_some_and(|operator| operator.kind() == "void")
}

/// The value `undefined` (JS/TS `undefined` or `void e`, wrappers peeled): a defaulted formal
/// fed it takes its initializer.
pub(super) fn is_undefined(node: Option<Node<'_>>) -> bool {
    unwrap_wrappers(node).is_some_and(|node| node.kind() == "undefined" || is_void(node))
}

/// A literal that is no iterable (`...null`, `...undefined`, `...1`, `...{}`; Python `*None`):
/// spreading it throws before the call is made.
fn never_iterable(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "null"
            | "undefined"
            | "true"
            | "false"
            | "number"
            | "object"
            | "none"
            | "integer"
            | "float"
    ) || is_void(node)
}

/// A spread after the selected argument whose operand is provably no iterable: the call never
/// happens, so the earlier actual is delivered nowhere.
pub(super) fn later_spread_aborts(args: &[Node<'_>], selected: usize) -> bool {
    args[selected + 1..]
        .iter()
        .filter(|arg| is_spread(**arg))
        .any(|arg| unwrap_wrappers(children(*arg).first().copied()).is_some_and(never_iterable))
}
