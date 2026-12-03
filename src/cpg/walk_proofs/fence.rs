//! The element-value fence of rule (iv) (DESIGN 5.2 (iv), scope doc 4.6). A JS/TS rest hop proves
//! only that the actual belongs to the rest array, not which element it is, and the graph's rest
//! Def reaches every read of the array (`xs.length`, a sibling index). This is NOT a crossing: it
//! is a local DataFlow cut under the same `iv` switch, applied by the walk to the hop from a rest
//! Def, entered by a membership hop, to a Use that does not read the supplied element.
//!
//! The supplied element's index is the actual's runtime position minus the rest ordinal. The hop
//! is cut only on a contradiction: every occurrence of the rest name the Use stands for is
//! `xs[j]` with `j` a plain decimal literal other than that index, or `xs.length`. Any other
//! read (the bare array, a method call, `for..of`, a spread, a computed or non-normalised index,
//! the witness `xs[k]`) may read the element and passes, so one passing occurrence passes the
//! Use. When the index is unknown (an unknown-length prefix) `xs.length` alone is still cut and
//! literal subscripts are `Unknown` (cut only under `iv+unknown`).

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::formals::formals;
use super::occurrence::{inspect, Outcome};
use super::spread::{expansion, is_spread};
use super::syntax::{args, at, call_at, children, field, owner, span, txt};
use super::Verdict;
use crate::cpg::{CodePropertyGraph, CpgNode, LossReason, Relation, SameLineOrderView, VarAccess};

/// The index of the supplied element when `rest` (a rest Def of `function`) was entered from the
/// caller Use `from`: `Some(Some(k))`, `Some(None)` for an unknown index; `None` when the
/// entering hop has no certified site.
fn entered_element(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    rest: NodeIndex,
    ordinal: usize,
) -> Option<Option<usize>> {
    let Outcome::Site(cert) = inspect(cpg, view, from, rest) else {
        return None;
    };
    let call = call_at(view.ledger_file(&cert.file)?, cert.site)?;
    let args = args(call);
    let selected = *args.get(cert.slot)?;
    let position = expansion(&args, cert.slot, cert.actual);
    let known = position.exact && (position.element.is_some() || !is_spread(selected));
    Some((known && position.minimum >= ordinal).then(|| position.minimum - ordinal))
}

/// How one occurrence of the rest name reads the array.
enum Read {
    /// `xs.length`.
    Length,
    /// `xs[j]` with `j` a plain decimal integer literal.
    Literal(usize),
    /// Anything else, including a witness: it may read the supplied element.
    Other,
}

/// A plain decimal literal: ASCII digits only, `0` or no leading zero.
fn plain_decimal(text: &str) -> Option<usize> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    (digits && (text == "0" || !text.starts_with('0')))
        .then(|| text.parse().ok())
        .flatten()
}

fn classify(parsed: &crate::ast::ParsedFile, ident: Node<'_>) -> Read {
    let Some(parent) = ident.parent() else {
        return Read::Other;
    };
    let is_object =
        |parent: Node<'_>| field(Some(parent), &["object"]).map(span) == Some(span(ident));
    match parent.kind() {
        "member_expression" if is_object(parent) => {
            let property = field(Some(parent), &["property"]);
            let length = property.is_some_and(|p| p.kind() == "property_identifier")
                && txt(parsed, property) == Some("length");
            if length {
                Read::Length
            } else {
                Read::Other
            }
        }
        "subscript_expression" if is_object(parent) => field(Some(parent), &["index"])
            .filter(|index| index.kind() == "number")
            .and_then(|index| plain_decimal(txt(parsed, Some(index))?))
            .map_or(Read::Other, Read::Literal),
        _ => Read::Other,
    }
}

/// Every identifier spelled `name` that the Use stands for: inside its bytes, or on its line
/// when it is a zero-width line anchor.
fn occurrences<'a>(
    parsed: &crate::ast::ParsedFile,
    function: Node<'a>,
    name: &str,
    (start, end): (usize, usize),
    line: usize,
) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        let inside = if start < end {
            node.start_byte() >= start && node.end_byte() <= end
        } else {
            node.start_position().row + 1 == line
        };
        if node.kind() == "identifier" && inside && txt(parsed, Some(node)) == Some(name) {
            found.push(node);
        }
    }
    found
}

/// Is `expr` (an `xs[..]` or `xs.length` read) in a write or call position: left of an assignment
/// or augmented assignment, operand of an update or `delete`, an element of a destructuring
/// pattern, the left of `for..in`/`for..of`, or a callee (`xs[0]()` runs with `this` = `xs`)?
fn in_write_or_call(parsed: &crate::ast::ParsedFile, expr: Node<'_>) -> bool {
    let Some(parent) = expr.parent() else {
        return true;
    };
    let is = |names: &[&str]| field(Some(parent), names).map(span) == Some(span(expr));
    match parent.kind() {
        "assignment_expression" | "augmented_assignment_expression" => is(&["left"]),
        "for_in_statement" => is(&["left"]),
        "call_expression" | "new_expression" => is(&["function", "constructor"]),
        "update_expression" => true,
        "unary_expression" => txt(parsed, field(Some(parent), &["operator"])) == Some("delete"),
        "array_pattern"
        | "object_pattern"
        | "pair_pattern"
        | "assignment_pattern"
        | "rest_pattern"
        | "object_assignment_pattern" => true,
        _ => false,
    }
}

/// The positive certificate under which the fence may cut: EVERY spelling of the rest name in the
/// whole function (nested callables included, the rest binding itself excluded) is `xs.length` or
/// `xs[j]` with a plain decimal literal, outside write and call positions. Any other occurrence (a
/// bare `xs`, a method call, an alias, an argument, a spread, a parenthesised form, a mutator, a
/// swap) may change which element a literal index names, so the fence passes.
pub(in crate::cpg) fn read_only(
    parsed: &crate::ast::ParsedFile,
    function: Node<'_>,
    name: &str,
    def: (usize, usize),
) -> bool {
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        if node.child_count() != 0
            || node.kind() == "property_identifier"
            || txt(parsed, Some(node)) != Some(name)
            || span(node) == def
        {
            continue;
        }
        let expr = node.parent();
        if matches!(classify(parsed, node), Read::Other)
            || expr.is_none_or(|expr| in_write_or_call(parsed, expr))
        {
            return false;
        }
    }
    true
}

/// The fence's verdict for the local hop `node -> next` of a walk that reached `node` by
/// `incoming`; `None` when the fence does not apply (not a rest Def entered by a membership
/// hop, not a read of its array) or the Use is a witness.
pub(in crate::cpg) fn element_fence(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    incoming: (NodeIndex, Relation),
    node: NodeIndex,
    next: NodeIndex,
) -> Option<Verdict> {
    let (from, Relation::CallDescent) = incoming else {
        return None;
    };
    let (
        CpgNode::Variable {
            file,
            function,
            function_start_line,
            start_byte,
            end_byte,
            access: VarAccess::Def,
            ..
        },
        CpgNode::Variable {
            file: use_file,
            function: use_function,
            function_start_line: use_start,
            start_byte: use_from,
            end_byte: use_to,
            line,
            access: VarAccess::Use,
            ..
        },
    ) = (cpg.node(node), cpg.node(next))
    else {
        return None;
    };
    if (file, function, function_start_line) != (use_file, use_function, use_start) {
        return None;
    }
    let parsed = view.ledger_file(file)?;
    if !parsed.language.is_js_family() {
        return None;
    }
    let def = (*start_byte, *end_byte);
    let function_node = owner(at(parsed, def))?;
    let all = formals(function_node)?;
    let last = all.last().filter(|formal| formal.rest)?;
    let name = txt(parsed, last.binding.filter(|b| span(*b) == def))?;
    if !read_only(parsed, function_node, name, def) {
        return None;
    }
    let index = entered_element(cpg, view, from, node, all.len() - 1)?;
    let idents = occurrences(parsed, function_node, name, (*use_from, *use_to), *line);
    if idents.is_empty() {
        // The Use's bytes or line show no spelling of the array (a multi-line statement).
        return Some(Verdict::Unknown("element_use_unbound"));
    }
    let reads: Vec<_> = idents.into_iter().map(|id| classify(parsed, id)).collect();
    let refused = Verdict::Refused(LossReason::UnprovenSlot, "element_not_witnessed");
    // Cut only when every occurrence contradicts the supplied element.
    let contradicts = |read: &Read| match (read, index) {
        (Read::Length, _) => true,
        (Read::Literal(j), Some(k)) => *j != k,
        _ => false,
    };
    if reads.iter().all(contradicts) {
        return Some(refused);
    }
    let unknown_literal = index.is_none()
        && reads.iter().all(|r| !matches!(r, Read::Other))
        && reads.iter().any(|r| matches!(r, Read::Literal(_)));
    unknown_literal.then_some(Verdict::Unknown("element_index_unknown"))
}
