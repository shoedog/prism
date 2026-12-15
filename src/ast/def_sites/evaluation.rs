//! The final C-family filter. Input is the completed language adapter's multiset,
//! including captures discovered independently of an enclosing declaration.
use super::*;
use std::collections::BTreeMap;

#[path = "evaluation_boundaries.rs"]
mod boundaries;

#[path = "evaluation_types.rs"]
mod types;
pub(super) use types::{guards::owner_phase_clean, scalar_binder, visible_value};

#[cfg(test)]
#[path = "evaluation_tests.rs"]
mod tests;

fn operands(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|n| n.kind() != "comment")
        .collect()
}

// Only portable, unsuffixed decimal int literals. In particular an octal,
// unsigned or overflowing operand cannot be misinterpreted as signed decimal.
fn small_int(file: &ParsedFile, node: Node<'_>) -> Option<i32> {
    if node.kind() != "number_literal" {
        return None;
    }
    let text = file.node_text(&node);
    if text != "0" && text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|&v| v <= 32767)
}

fn constant(file: &ParsedFile, mut node: Node<'_>) -> Option<bool> {
    while node.kind() == "parenthesized_expression" {
        let children = operands(node);
        let [inner] = children.as_slice() else {
            return None;
        };
        node = *inner;
    }
    if let Some(value) = small_int(file, node) {
        return Some(value != 0);
    }
    if node.kind() != "binary_expression" {
        return None;
    }
    let a = small_int(file, node.child_by_field_name("left")?)?;
    let b = small_int(file, node.child_by_field_name("right")?)?;
    Some(match node.child_by_field_name("operator")?.kind() {
        "==" => a == b,
        "!=" => a != b,
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        ">=" => a >= b,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Never,
    Value,
    Retain,
}

// Prove the controlling type only for a small decimal int literal and a
// closed set of primitive associations. No lookup, promotions or alias guesses.
fn generic(
    request: &Request<'_, '_>,
    node: Node<'_>,
    child: Node<'_>,
    gain: bool,
) -> Option<Region> {
    let file = request.file;
    let args = operands(node);
    let (control, arms) = args.split_first()?;
    if *control == child || child.kind() == "_Generic" {
        return Some(Region::Never);
    }
    let mut selected = None;
    let mut fallback = None;
    let mut proved = small_int(file, *control).is_some();
    for pair in arms.chunks_exact(2) {
        let (label, arm) = (pair[0], pair[1]);
        if label == child && label.kind() == "type_descriptor" {
            return Some(Region::Value);
        }
        if request.census.get(file.node_text(&label)).is_some() {
            proved = false;
        }
        // C 0.24.1 wraps default in type_descriptor(type_identifier).
        match file.node_text(&label) {
            "int" if selected.is_none() => selected = Some(arm),
            "default" if fallback.is_none() => fallback = Some(arm),
            "char" | "float" | "double" | "long" | "short" | "unsigned" => (),
            _ => proved = false,
        }
    }
    if arms.chunks_exact(2).any(|pair| pair[1] == child) {
        if gain && !proved {
            Some(Region::Retain)
        } else if proved && selected.or(fallback).is_some_and(|n| n != child) {
            Some(Region::Never)
        } else {
            // The expression may be selected. Only independently proved value
            // contributions can disappear here, regardless of the control type.
            Some(Region::Value)
        }
    } else {
        None
    }
}

fn unevaluated_builtin(name: &str) -> bool {
    matches!(
        name,
        "__builtin_constant_p"
            | "__builtin_object_size"
            | "__builtin_classify_type"
            | "__builtin_types_compatible_p"
            | "__builtin_assume"
    )
}

pub(super) fn cast_macro_callee<'tree>(
    request: &Request<'_, '_>,
    node: Node<'tree>,
) -> Option<Node<'tree>> {
    if node.kind() != "cast_expression" || request.file.language != Language::Cpp {
        return None;
    }
    boundaries::cast_callee_name(node)
        .filter(|name| request.census.get(request.file.node_text(name)).is_some())
}

// Decision 34 applies only to new definitions below the argument edge.
fn refused_gain_argument(
    request: &Request<'_, '_>,
    node: Node<'_>,
    child: Node<'_>,
    selected_arm: impl FnOnce() -> bool,
) -> bool {
    let callee = match node.kind() {
        "call_expression" if node.child_by_field_name("arguments") == Some(child) => node
            .child_by_field_name("function")
            .and_then(boundaries::gain_callee_name),
        "cast_expression"
            if request.file.language == Language::Cpp
                && node.child_by_field_name("value") == Some(child) =>
        {
            boundaries::cast_callee_name(node)
        }
        _ => None,
    };
    callee.is_some_and(|callee| {
        let name = request.file.node_text(&callee);
        match name {
            "__builtin_expect" | "__builtin_expect_with_probability" => {
                request.census.get(name).is_some()
            }
            // Only S4 can prove the selected arm. A header, for example, can
            // prevent that proof, as can a callee shape S4 does not recognize.
            "__builtin_choose_expr" => !selected_arm(),
            _ => name.starts_with("__"),
        }
    })
}

fn call(
    request: &Request<'_, '_>,
    node: Node<'_>,
    child: Node<'_>,
    leaf: Node<'_>,
    builtins: &mut BTreeMap<String, bool>,
) -> Option<Region> {
    let fun = node.child_by_field_name("function")?;
    let name = boundaries::callee_name(fun)?;
    let spelling = request.file.node_text(&name);
    match spelling {
        "noexcept"
            if request.file.language == Language::Cpp
                && fun == name
                && operands(node.child_by_field_name("arguments")?).len() == 1 =>
        {
            (*builtins
                .entry(spelling.to_owned())
                .or_insert_with(|| boundaries::builtin(request, name)))
            .then_some(Region::Never)
        }
        "__alignof__" | "__alignof" | "_Alignof"
            if fun == name && operands(node.child_by_field_name("arguments")?).len() == 1 =>
        {
            Some(Region::Never)
        }
        name_text if unevaluated_builtin(name_text) => (*builtins
            .entry(spelling.to_owned())
            .or_insert_with(|| boundaries::builtin(request, name)))
        .then_some(Region::Never),
        "__builtin_choose_expr" => {
            if boundaries::macro_geometry(
                request,
                node.child_by_field_name("arguments")?,
                Some(leaf),
            ) {
                return Some(Region::Retain);
            }
            if !*builtins
                .entry(spelling.to_owned())
                .or_insert_with(|| boundaries::builtin(request, name))
            {
                return None;
            }
            let args = operands(node.child_by_field_name("arguments")?);
            let [condition, yes, no] = args.as_slice() else {
                return None;
            };
            let selected = constant(request.file, *condition)?;
            let inside =
                |n: Node<'_>| declarations::contains(n, leaf.start_byte(), leaf.end_byte());
            if child == fun || inside(*condition) || inside(if selected { *no } else { *yes }) {
                Some(Region::Never)
            } else if inside(if selected { *yes } else { *no }) {
                Some(Region::Value)
            } else {
                None
            }
        }
        _ => None,
    }
}

// The grammar accepts only type-descriptors here. GNU expression alignof of
// a plain assignment has a complete type_identifier followed by ERROR(= integer).
// Bound the entire recovery, including the real closing delimiter.
fn alignof(request: &Request<'_, '_>, node: Node<'_>, names: &mut BTreeMap<String, bool>) -> bool {
    let Some(keyword) = node.child(0) else {
        return false;
    };
    if !matches!(keyword.kind(), "_Alignof" | "__alignof" | "__alignof__")
        && !(keyword.kind() == "alignof" && request.file.language == Language::Cpp)
    {
        return false;
    }
    if keyword.kind() == "alignof"
        && !*names
            .entry("alignof".into())
            .or_insert_with(|| boundaries::builtin(request, keyword))
    {
        return false;
    }
    if request.census.get(keyword.kind()).is_some() {
        return false;
    }
    if !node.has_error() {
        return true;
    }
    let children: Vec<_> = node
        .children(&mut node.walk())
        .filter(|n| n.kind() != "comment")
        .collect();
    let [_, open, name, error, close] = children.as_slice() else {
        return false;
    };
    let tokens: Vec<_> = error
        .children(&mut error.walk())
        .filter(|n| n.kind() != "comment")
        .collect();
    open.kind() == "("
        && close.kind() == ")"
        && !close.is_missing()
        && name.kind() == "type_descriptor"
        && !name.has_error()
        && name.child_by_field_name("type").is_some_and(|ty| {
            ty.kind() == "type_identifier" && ty.byte_range() == name.byte_range()
        })
        && error.is_error()
        && matches!(tokens.as_slice(), [eq, value] if eq.kind()=="=" && value.kind()=="number_literal" && !value.has_error())
}

// Match only the complete, declarator-free type argument. GNU typeof in a
// declaration can be parsed as a function declarator with a single parameter.
fn direct_decltype(mut node: Node<'_>, direct: Option<usize>) -> bool {
    while direct.is_some() {
        if Some(node.id()) == direct {
            return !node.has_error();
        }
        if !matches!(
            node.kind(),
            "type_descriptor"
                | "abstract_function_declarator"
                | "parameter_list"
                | "parameter_declaration"
                | "argument_list"
                | "ERROR"
        ) {
            break;
        }
        // typeid(decltype(...)) is recovered as argument_list(ERROR(decltype)).
        // Accept only a transparent wrapper or a literal pair of complete
        // delimiters around the one child. Extra and missing tokens pin the bundle.
        let children: Vec<_> = node
            .children(&mut node.walk())
            .filter(|c| c.kind() != "comment")
            .collect();
        node = match children.as_slice() {
            [inner] if inner.is_named() && inner.byte_range() == node.byte_range() => *inner,
            [open, inner, close]
                if open.kind() == "("
                    && !open.is_missing()
                    && inner.is_named()
                    && close.kind() == ")"
                    && !close.is_missing() =>
            {
                *inner
            }
            _ => break,
        };
    }
    false
}

// An old-dialect ordinary call can be recovered as ERROR(:: decltype(...))
// or a free-standing decltype in expression position. Only allow transparent
// error recovery for the already admitted direct typeid type-operand.
fn decltype_operator(file: &ParsedFile, n: Node<'_>, names: &mut BTreeMap<String, bool>) -> bool {
    let Some(keyword) = n.child(0) else {
        return false;
    };
    if !n.is_named()
        || keyword.kind() != "decltype"
        || !*names
            .entry("decltype".into())
            .or_insert_with(|| boundaries::unbound_spelling(file, keyword))
    {
        return false;
    }
    let Some(parent) = n.parent() else {
        return false;
    };
    if !parent.is_error() {
        return parent.child_by_field_name("type") == Some(n)
            || parent.child_by_field_name("scope") == Some(n);
    }
    parent.parent().is_some_and(|args| {
        args.kind() == "argument_list"
            && direct_decltype(args, Some(n.id()))
            && args
                .parent()
                .and_then(|call| call.child_by_field_name("function"))
                .is_some_and(|name| file.node_text(&name) == "typeid")
    })
}

// Walking outwards, an S4b operand cancels inner S4a decisions. A farther
// outer never-evaluated region can still suppress the entire operand.
fn pinned_operand(
    request: &Request<'_, '_>,
    node: Node<'_>,
    child: Node<'_>,
    direct: Option<usize>,
) -> bool {
    let name = match node.kind() {
        "sizeof_expression" => {
            return !(node.child_by_field_name("type") == Some(child)
                && !node.has_error()
                && direct_decltype(child, direct));
        }
        "typeof_specifier" | "typeid_expression" => return !direct_decltype(child, direct),
        "call_expression" => node.child_by_field_name("function"),
        "macro_type_specifier" => node.child_by_field_name("name"),
        "function_declarator" => node.child_by_field_name("declarator"),
        "type_descriptor" if node.child_by_field_name("declarator") == Some(child) => {
            node.child_by_field_name("type")
        }
        _ => return false,
    };
    !direct_decltype(child, direct)
        && name.is_some_and(|name| match request.file.node_text(&name) {
            "typeof" | "__typeof" | "__typeof__" | "typeof_unqual" | "__typeof_unqual"
            | "__typeof_unqual__" => true,
            "typeid" => request.file.language == Language::Cpp,
            _ => false,
        })
}

#[cfg(test)]
fn rule(
    request: &Request<'_, '_>,
    span: &PathSpan,
    builtins: &mut BTreeMap<String, bool>,
) -> Option<&'static str> {
    assess(request, span, builtins, &mut false, None)
}

pub(super) fn trace_prefix(request: &Request<'_, '_>) {
    let prefix = 0..request.owner.start_byte();
    if std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"))
        && !types::guards::phase_range_clean(request.file.source.as_bytes(), prefix)
    {
        eprintln!(
            "#1057 {}",
            serde_json::json!({"path":request.file.path, "owner":[request.owner.start_byte(), request.owner.end_byte()]})
        );
    }
}

pub(super) fn evaluated(
    request: &Request<'_, '_>,
    span: &PathSpan,
    builtins: &mut BTreeMap<String, bool>,
) -> bool {
    let mut eligible = false;
    assess(request, span, builtins, &mut false, Some(&mut eligible)).is_none() && eligible
}

fn assess(
    request: &Request<'_, '_>,
    span: &PathSpan,
    builtins: &mut BTreeMap<String, bool>,
    unresolved: &mut bool,
    mut eligible: Option<&mut bool>,
) -> Option<&'static str> {
    let leaf = request
        .file
        .tree
        .root_node()
        .descendant_for_byte_range(span.start_byte, span.end_byte)?;
    if let Some(ok) = eligible.as_deref_mut() {
        *ok = types::guards::owner_phase_clean(request.file, leaf);
    }
    let mut evaluated_bound = None;
    let mut child = leaf;
    let mut never = None;
    let mut inherit = true;
    let mut bound_host = None;
    let mut fixed_host = None;
    let mut released_body = false;
    let mut direct = None;
    let mut retained_operand = false;
    let mut ordinary_regions = Vec::new();
    for n in std::iter::successors(Some(leaf), |n| n.parent()) {
        if request.file.language == Language::Cpp && boundaries::deferred(request.file, n, child) {
            // The body has its own evaluation context. Outer argument edges still
            // gate S5 gains, and the S4b bundle still owns every enclosed span.
            let mut body = n;
            while let Some(parent) = body.parent() {
                if let Some(ok) = eligible.as_deref_mut() {
                    *ok &= !cpp::deferred(request, parent)
                        && cast_macro_callee(request, parent).is_none()
                        && !refused_gain_argument(request, parent, body, || {
                            !parent.has_error()
                                && call(request, parent, body, leaf, builtins)
                                    == Some(Region::Value)
                        })
                        && !pinned_operand(request, parent, body, None);
                }
                if pinned_operand(request, parent, body, None) {
                    let proof = types::proof(request, parent, leaf);
                    if proof != Some(true) {
                        *unresolved |= proof.is_some();
                        return None;
                    }
                    released_body = true;
                }
                body = parent;
            }
            break;
        }
        if eligible.is_some()
            && n.kind() == "abstract_array_declarator"
            && n.child_by_field_name("size") == Some(child)
        {
            evaluated_bound = types::evaluated_bound_host(request, n);
        }
        if eligible.is_none() && boundaries::constant_context(request, n, child) {
            bound_host = inherit.then(|| types::bound_host(n, child)).flatten();
            inherit = false;
        }
        let operand = pinned_operand(request, n, child, direct);
        let proof = operand.then(|| types::proof(request, n, leaf)).flatten();
        let fixed = (inherit || bound_host == Some(n.id()))
            && (proof == Some(true) || types::recovered_alignof(request, n));
        let syntax = match n.kind() {
            _ if fixed => Some(Region::Never),
            _ if !inherit => None,
            "alignof_expression" if alignof(request, n, builtins) => Some(Region::Never),
            _ if n.has_error() => None,
            "decltype"
                if request.file.language == Language::Cpp
                    && decltype_operator(request.file, n, builtins) =>
            {
                Some(Region::Never)
            }
            "requires_expression"
                if request.file.language == Language::Cpp
                    && n.child_by_field_name("requirements").is_some() =>
            {
                Some(Region::Never)
            }
            "attribute" if boundaries::assume_attribute(request, n) => Some(Region::Never),
            "call_expression" => call(request, n, child, leaf, builtins),
            "generic_expression" | "conditional_expression"
                if boundaries::macro_geometry(request, n, Some(leaf)) =>
            {
                Some(Region::Retain)
            }
            "generic_expression" if request.census.get("_Generic").is_none() => {
                generic(request, n, child, eligible.is_some())
            }
            "conditional_expression" => n
                .child_by_field_name("condition")
                .and_then(|c| constant(request.file, c))
                .and_then(|truth| {
                    n.child_by_field_name(if truth { "alternative" } else { "consequence" })
                })
                .filter(|arm| *arm == child)
                .map(|_| Region::Never),
            _ => None,
        };
        // An expansion with unmatched delimiters can escape even an operator's
        // own parentheses. Keep every contribution in that raw operand.
        let syntax =
            if syntax == Some(Region::Never) && boundaries::macro_geometry(request, n, None) {
                Some(Region::Retain)
            } else {
                syntax
            };
        if let Some(ok) = eligible.as_deref_mut() {
            *ok &= !matches!(syntax, Some(Region::Retain | Region::Never))
                && cast_macro_callee(request, n).is_none()
                && !refused_gain_argument(request, n, child, || syntax == Some(Region::Value));
            if syntax.is_none() && !operand {
                *ok &= !cpp::deferred(request, n) && n.kind() != "macro_type_specifier";
            }
        }
        match syntax {
            Some(Region::Retain) => {
                never = None;
                direct = None;
                ordinary_regions.clear();
                retained_operand = true;
            }
            Some(Region::Never) => {
                fixed_host = (fixed && n.kind() == "sizeof_expression").then_some(n.id());
                never = Some(if fixed {
                    "fixed-evaluation"
                } else {
                    "never-evaluated"
                });
                if n.kind() == "decltype" && child.is_named() && n != child {
                    direct = Some(n.id());
                }
            }
            Some(Region::Value) => ordinary_regions.push(n.id()),
            None => (),
        }
        // A known invocation can substitute tokens into a different context.
        // A proved outer never-evaluated operand still dominates its argument.
        let pinned = operand && !fixed;
        retained_operand |= pinned;
        *unresolved |= pinned && proof.is_some();
        let opaque = values::opaque_invocation(request, n)
            || matches!(
                n.kind(),
                "decltype"
                    | "noexcept"
                    | "requires_expression"
                    | "requires_clause"
                    | "alignof_expression"
                    | "generic_expression"
            ) && n
                .child(0)
                .is_some_and(|token| request.census.get(request.file.node_text(&token)).is_some());
        if let Some(ok) = eligible.as_deref_mut() {
            *ok &=
                !opaque && (!pinned || (proof == Some(false) && evaluated_bound == Some(n.id())));
        }
        if pinned || opaque {
            never = None;
            direct = None;
            ordinary_regions.clear();
        }
        child = n;
    }
    if let Some(rule) = never {
        // A wide text fallback can straddle a separately evaluated method.
        // Its geometry cannot authorize removal of the enclosed method body.
        if crosses_body(request, leaf, span, fixed_host) {
            return None;
        }
        return Some(if released_body {
            "fixed-evaluation"
        } else {
            rule
        });
    }
    if retained_operand || ordinary_regions.is_empty() {
        return None;
    }
    let lexical = Request {
        owner: request.file.tree.root_node(),
        ..*request
    };
    let request = &lexical;
    let ordinary = if request.file.language == Language::C {
        declarations::ordinary_value(request, leaf, span, &ordinary_regions)
    } else {
        cpp::ordinary_value(request, leaf, span, &ordinary_regions)
    };
    ordinary.then_some(if released_body {
        "fixed-evaluation"
    } else {
        "evaluation-value"
    })
}

fn crosses_body(
    request: &Request<'_, '_>,
    node: Node<'_>,
    span: &PathSpan,
    fixed_host: Option<usize>,
) -> bool {
    node.named_children(&mut node.walk()).any(|child| {
        child.start_byte() < span.end_byte
            && span.start_byte < child.end_byte()
            && ((request.file.language == Language::Cpp
                && boundaries::deferred(request.file, node, child))
                || boundaries::constant_context(request, node, child)
                    && !(fixed_host.is_some() && types::bound_host(node, child) == fixed_host)
                || crosses_body(request, child, span, fixed_host))
    })
}

pub(super) fn finish(
    request: &Request<'_, '_>,
    (mut spans, mut observation): (Vec<PathSpan>, AssignmentSpanObservation),
    observe: bool,
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let mut records = std::mem::take(&mut observation.emitted).into_iter();
    let mut builtins = BTreeMap::new();
    spans.retain(|s| {
        let mut unresolved = false;
        let suppression = assess(request, s, &mut builtins, &mut unresolved, None);
        if observe {
            let mut record = records.next().expect("one observation per emitted span");
            debug_assert_eq!(record.span, *s);
            if let Some(rule) = suppression {
                record.rule_id = rule;
                record.disposition = "read-or-nonvariable";
                observation.removed.push(record);
            } else {
                if unresolved {
                    record.disposition = "unresolved-evaluation";
                }
                observation.emitted.push(record);
            }
        }
        suppression.is_none()
    });
    debug_assert_eq!(records.len(), 0);
    (spans, observation)
}
