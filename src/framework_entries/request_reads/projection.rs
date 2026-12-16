//! The outermost read chain of a scalar parameter (the pilot script's `_hp_projection` with the
//! K3 table, restricted to the data a builtin scalar can become; lane 6 port, S2; Refs #845).
//!
//! From the root name the chain extends through attributes, subscripts and calls while the data
//! stays one the table knows: a `str` has the closed method rows (`strip`, `split`, ...), a
//! subscript or slice of a `str` is a `str`, a subscript of `bytes` is an `int`, and the result
//! of `split` is a list of `str`. Any step outside the table, a bound method that is never
//! called, a store to the chain, or an `await` makes the occurrence no read.
use super::formal::Scalar;
use super::syntax::{children, field, identifier, is_store};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// The K3 `str` rows: method and the argument counts it takes (`_K3_STR_ROWS`).
const STR_ROWS: &[(&str, usize, usize)] = &[
    ("strip", 0, 1),
    ("lstrip", 0, 1),
    ("rstrip", 0, 1),
    ("lower", 0, 0),
    ("split", 0, 2),
    ("startswith", 1, 1),
    ("endswith", 1, 1),
    ("isdigit", 0, 0),
    ("replace", 2, 2),
];

/// The data a chain prefix evaluates to.
#[derive(Clone, Copy)]
enum Data {
    Scalar(Scalar),
    /// A bound `str` method, which only a call completes.
    Method(&'static str),
    /// The list of `str` that `split` returns.
    Strings,
}

/// The step the chain takes from `top`: the node of the step.
fn step(top: Node<'_>) -> Option<Node<'_>> {
    let mut expression = top;
    while let Some(group) = (expression.parent()).filter(|p| p.kind() == "parenthesized_expression")
    {
        expression = group;
    }
    let parent = expression.parent()?;
    let is = |name| field(parent, name).is_some_and(|child| child.id() == expression.id());
    match parent.kind() {
        "attribute" if is("object") => Some(parent),
        "subscript" if is("value") => Some(parent),
        "call" if is("function") => Some(parent),
        "await" => Some(parent),
        _ => None,
    }
}

/// The top of the chain from `root`, when the chain is a read of data of type `start`.
pub(super) fn chain<'t>(file: &ParsedFile, root: Node<'t>, start: Scalar) -> Option<Node<'t>> {
    let (mut top, mut data) = (root, Data::Scalar(start));
    while let Some(next) = step(top) {
        data = match next.kind() {
            "attribute" => attribute(file, next, data)?,
            "subscript" => subscript(next, data)?,
            "call" => call(next, data)?,
            // `await` completes no row of a scalar's table
            _ => return None,
        };
        top = next;
    }
    match data {
        Data::Method(_) => None,
        _ => Some(top),
    }
}

fn attribute(file: &ParsedFile, node: Node<'_>, data: Data) -> Option<Data> {
    if is_store(node) {
        return None;
    }
    let name = identifier(file, field(node, "attribute")?);
    match data {
        Data::Scalar(scalar) if scalar.only(Scalar::STR) => STR_ROWS
            .iter()
            .find(|(row, _, _)| *row == name)
            .map(|(row, _, _)| Data::Method(row)),
        _ => None,
    }
}

fn subscript(node: Node<'_>, data: Data) -> Option<Data> {
    if is_store(node) {
        return None;
    }
    let mut cursor = node.walk();
    let indices: Vec<Node<'_>> = node
        .children_by_field_name("subscript", &mut cursor)
        .collect();
    // `a[x:y,]` is a one-element tuple, not a slice
    let tuple = node.children(&mut cursor).any(|child| child.kind() == ",");
    if let [only] = indices[..] {
        if only.kind() == "slice" && !tuple {
            return match data {
                Data::Scalar(scalar) if scalar.only(Scalar::STR) && !has_step(only) => {
                    Some(Data::Scalar(Scalar::STR))
                }
                _ => None,
            };
        }
    }
    match data {
        Data::Strings => Some(Data::Scalar(Scalar::STR)),
        Data::Scalar(scalar) if scalar.only(Scalar::STR) => Some(Data::Scalar(Scalar::STR)),
        Data::Scalar(scalar) if scalar.only(Scalar::BYTES) => Some(Data::Scalar(Scalar::INT)),
        _ => None,
    }
}

/// A slice `a[x:y:z]` has a step only when an expression follows its second colon.
fn has_step(slice: Node<'_>) -> bool {
    let mut cursor = slice.walk();
    let mut colons = 0;
    for child in slice.children(&mut cursor) {
        match child.kind() {
            ":" => colons += 1,
            "comment" => {}
            _ if colons >= 2 && child.is_named() => return true,
            _ => {}
        }
    }
    false
}

/// `_k3_call`: a call of a `str` method with positional arguments in the row's range.
fn call(node: Node<'_>, data: Data) -> Option<Data> {
    let Data::Method(name) = data else {
        return None;
    };
    let (positional, keywords) = arguments(node)?;
    let (_, low, high) = *STR_ROWS.iter().find(|(row, _, _)| *row == name)?;
    if keywords || !(low..=high).contains(&positional) {
        return None;
    }
    Some(match name {
        "split" => Data::Strings,
        "startswith" | "endswith" | "isdigit" => Data::Scalar(Scalar::BOOL),
        _ => Data::Scalar(Scalar::STR),
    })
}

/// `(positional arguments, any keyword)` of a call, or `None` for a starred or `**` argument.
fn arguments(call: Node<'_>) -> Option<(usize, bool)> {
    let arguments = field(call, "arguments")?;
    if arguments.kind() == "generator_expression" {
        return Some((1, false));
    }
    let (mut positional, mut keywords) = (0, false);
    for argument in children(arguments) {
        match argument.kind() {
            "list_splat" | "dictionary_splat" | "parenthesized_list_splat" => return None,
            "keyword_argument" => keywords = true,
            _ => positional += 1,
        }
    }
    Some((positional, keywords))
}
