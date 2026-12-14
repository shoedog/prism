//! Recover a closed set of block-scope builtin declarations parsed as expressions by C++.
use super::*;
use crate::call_graph::c::macro_census::{normalized_texts, spelled_identifiers};
use std::collections::BTreeMap;

const KEYWORDS: [&str; 5] = ["int", "char", "bool", "float", "double"];

pub(super) fn only(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let mut operands = node
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment");
    let first = operands.next()?;
    operands.next().is_none().then_some(first)
}

fn keyword(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    let text = request.file.node_text(&node);
    node.kind() == "primitive_type"
        && KEYWORDS.contains(&text)
        && request.census.get(text).is_none()
}

fn subscript_base(node: Node<'_>) -> Option<Node<'_>> {
    let indices = node.child_by_field_name("indices")?;
    if indices.kind() != "subscript_argument_list"
        || indices
            .named_children(&mut indices.walk())
            .filter(|n| n.kind() != "comment")
            .nth(1)
            .is_some()
    {
        return None;
    }
    node.child_by_field_name("argument")
}

struct Declarator<'t> {
    name: Node<'t>,
    array_object: bool,
}

fn declarator<'t>(r: &Request<'_, '_>, mut node: Node<'t>, first: bool) -> Option<Declarator<'t>> {
    let mut array_object = false;
    if first {
        while node.kind() == "subscript_expression" {
            node = subscript_base(node)?;
            array_object = true;
        }
        if node.kind() != "call_expression" || !keyword(r, node.child_by_field_name("function")?) {
            return None;
        }
        let args = node.child_by_field_name("arguments")?;
        if args.kind() != "argument_list" {
            return None;
        }
        node = only(args)?;
    }
    // The innermost constructor determines what entity the name declares.
    loop {
        node = match node.kind() {
            "identifier" => {
                return Some(Declarator {
                    name: node,
                    array_object,
                })
            }
            "parenthesized_expression" => only(node)?,
            "subscript_expression" => {
                array_object = true;
                subscript_base(node)?
            }
            "pointer_expression"
                if matches!(
                    r.file.node_text(&node.child_by_field_name("operator")?),
                    "*" | "&"
                ) =>
            {
                array_object = false;
                node.child_by_field_name("argument")?
            }
            _ => return None,
        }
    }
}

// Read preprocessing tokens, including anonymous keywords and tokens inside
// otherwise opaque syntax. An incomplete token walk cannot certify a range.
pub(super) fn macro_free(
    r: &Request<'_, '_>,
    text: &str,
    reason: &'static str,
) -> Result<(), &'static str> {
    if text.is_empty() || (r.census.is_empty() && text.is_ascii() && !text.contains('\\')) {
        return Ok(());
    }
    let names = spelled_identifiers(text).ok_or(reason)?;
    if names
        .iter()
        .any(|name| !name.is_ascii() || name.contains('\\'))
    {
        return Err("complex-identifier");
    }
    if names.iter().any(|name| r.census.get(name).is_some()) {
        return Err(reason);
    }
    Ok(())
}

// Follow only callee heads. In particular, an invoked lambda's body and
// the arguments to an ordinary function are not part of its name.
fn macro_head(r: &Request<'_, '_>, head: Node<'_>) -> bool {
    let mut stack = vec![head];
    while let Some(node) = stack.pop() {
        let fields: &[&str] = match node.kind() {
            "call_expression" => &["function"],
            "field_expression" => &["argument", "field"],
            "qualified_identifier" => &["scope", "name"],
            "template_function" | "template_method" => &["name"],
            "parenthesized_expression" => {
                stack.extend(only(node));
                continue;
            }
            _ => {
                if node.child_count() == 0 && r.census.get(r.file.node_text(&node)).is_some() {
                    return true;
                }
                continue;
            }
        };
        stack.extend(
            fields
                .iter()
                .filter_map(|&field| node.child_by_field_name(field)),
        );
    }
    false
}

// cpp_prune's list is private and omits alternative tokens.
pub(super) const CPP_KEYWORDS: &str = "
    alignas alignof and and_eq asm auto bitand bitor bool break case catch char char8_t char16_t
    char32_t class compl concept const consteval constexpr constinit const_cast continue co_await
    co_return co_yield decltype default delete do double dynamic_cast else enum explicit export
    extern false float for friend goto if inline int long mutable namespace new noexcept not
    not_eq nullptr operator or or_eq private protected public register reinterpret_cast requires
    return short signed sizeof static static_assert static_cast struct switch template this
    thread_local throw true try typedef typeid typename union unsigned using virtual void volatile
    wchar_t while xor xor_eq";

pub(super) fn enclosing(r: &Request<'_, '_>, host: Node<'_>) -> Result<(), &'static str> {
    if r.census.incomplete() {
        return Err("macro-census-incomplete");
    }
    let mut top = host;
    for parent in std::iter::successors(host.parent(), |n| n.parent()) {
        if parent.is_error() {
            return Err("enclosing-error");
        }
        if parent.kind() == "translation_unit" {
            break;
        }
        top = parent;
        if r.census.is_empty() {
            continue;
        }
        // DISCARD(void g(){...}) recovers as a function named DISCARD with
        // a missing ')' in its declarator. The ERROR is a sibling.
        let head = match parent.kind() {
            "call_expression" => parent.child_by_field_name("function"),
            "function_definition" => parent
                .child_by_field_name("declarator")
                .filter(Node::has_error)
                .and_then(|d| d.child_by_field_name("declarator")),
            _ => None,
        };
        if head.is_some_and(|n| macro_head(r, n)) {
            return Err("enclosing-macro");
        }
    }
    if !r.census.is_empty() {
        let prefix = &r.file.source[top.start_byte()..host.end_byte()];
        let mut keywords = CPP_KEYWORDS
            .split_ascii_whitespace()
            .filter(|&word| r.census.get(word).is_some() && prefix.contains(word))
            .peekable();
        if keywords.peek().is_some() {
            let names = spelled_identifiers(prefix).ok_or("keyword-macro")?;
            if keywords.any(|word| names.contains(word)) {
                return Err("keyword-macro");
            }
        }
    }
    Ok(())
}

pub(super) fn directive_free(text: &str) -> Result<(), &'static str> {
    if normalized_texts(text).iter().any(|t| {
        t.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with('#') || line.starts_with("%:")
        })
    }) {
        return Err("preprocessor-directive");
    }
    Ok(())
}

// A bare object macro defined here as exactly 'void' cannot supply C::.
// Check the actual definition as well as the union of repository facts.
fn plain_void_return(r: &Request<'_, '_>, function: Node<'_>, ty: Node<'_>) -> bool {
    let name = r.file.node_text(&ty);
    if ty.start_byte() != function.start_byte()
        || !name.is_ascii()
        || name.contains('\\')
        || r.census.get("void").is_some()
        || !r.census.get(name).is_some_and(|facts| {
            !facts.poisoned
                && facts.params.is_empty()
                && facts.free.len() == 1
                && facts.free.contains("void")
        })
    {
        return false;
    }
    std::iter::successors(function.prev_named_sibling(), |n| n.prev_named_sibling())
        .find(|n| {
            n.kind() == "preproc_def"
                && n.child_by_field_name("name")
                    .is_some_and(|id| r.file.node_text(&id) == name)
        })
        .is_some_and(|def| {
            !def.has_error()
                && def
                    .child_by_field_name("value")
                    .is_some_and(|v| r.file.node_text(&v).trim() == "void")
                && directive_free(&r.file.source[def.end_byte()..function.start_byte()]).is_ok()
        })
}

fn value_operand(r: &Request<'_, '_>, root: Node<'_>, arg: Node<'_>) -> Result<(), &'static str> {
    let unproved = "direct-init-unproved:other";
    let valid = match arg.kind() {
        "number_literal"
        | "char_literal"
        | "string_literal"
        | "concatenated_string"
        | "raw_string_literal" => true,
        "true" | "false" | "null" | "nullptr" => {
            let text = r.file.node_text(&arg);
            matches!(
                (arg.kind(), text),
                ("true", "true") | ("false", "false") | ("null" | "nullptr", "nullptr")
            ) && r.census.get(text).is_none()
        }
        "identifier" => {
            // This proof depends on the raw binder remaining visible. Include
            // specifiers, the return type, all scopes, and even the last item's
            // bounds and copy value. The request owner may be the entire file.
            let mut ancestors = std::iter::successors(root.parent(), |n| n.parent());
            let lambda = ancestors
                .clone()
                .take_while(|n| n.kind() != "function_definition")
                .find(|n| n.kind() == "lambda_expression");
            let macro_reason = if lambda.is_some() {
                "direct-init-unproved:macro"
            } else {
                "macro-interval"
            };
            let header = ancestors
                .find(|n| n.kind() == "function_definition")
                .filter(|f| f.child_by_field_name("declarator").is_some())
                .ok_or(unproved)?;
            let interval = &r.file.source[header.start_byte()..root.end_byte()];
            directive_free(interval)?;
            let start = header
                .child_by_field_name("type")
                .filter(|&ty| plain_void_return(r, header, ty))
                .map_or(header.start_byte(), |ty| ty.end_byte());
            macro_free(r, &r.file.source[start..root.end_byte()], macro_reason)?;
            let name = r.file.node_text(&arg);
            let binder = evaluation::visible_value(r, root, name)?;
            // A local class may put another function around the member.
            // Extend only proofs that actually left a lambda body.
            if lambda.is_some_and(|l| binder.start_byte() < l.start_byte()) {
                if let Some(outer) = ancestors
                    .filter(|n| n.kind() == "function_definition")
                    .last()
                {
                    let prefix = &r.file.source[outer.start_byte()..start];
                    directive_free(prefix)?;
                    macro_free(r, prefix, macro_reason)?;
                }
            }
            if binder.start_byte() < header.start_byte() {
                let text = &r.file.source[binder.start_byte()..header.start_byte()];
                directive_free(text)?;
                macro_free(r, text, macro_reason)?;
            }
            if binder.end_byte() > root.end_byte() {
                directive_free(r.file.node_text(&binder))?;
                macro_free(r, r.file.node_text(&binder), macro_reason)?;
            }
            let file = r.file.tree.root_node();
            r.file.source.match_indices(name).all(|(start, _)| {
                let end = start + name.len();
                !file.descendant_for_byte_range(start, end).is_some_and(|n| {
                    n.kind() == "type_identifier" && n.start_byte() == start && n.end_byte() == end
                })
            })
        }
        _ => false,
    };
    valid.then_some(()).ok_or(unproved)
}

struct Item<'t> {
    capture: Node<'t>,
    binding: Declarator<'t>,
    initialized: bool,
}

fn item<'t>(
    r: &Request<'_, '_>,
    root: Node<'t>,
    node: Node<'t>,
    first: bool,
) -> Result<Item<'t>, &'static str> {
    let unsupported = "unsupported-form";
    let (binding, initialized) = match node.kind() {
        "assignment_expression" => {
            let op = node.child_by_field_name("operator").ok_or(unsupported)?;
            if r.file.node_text(&op) != "=" {
                return Err(unsupported);
            }
            let lhs = node.child_by_field_name("left").ok_or(unsupported)?;
            (declarator(r, lhs, first).ok_or(unsupported)?, true)
        }
        "call_expression" => {
            let callee = node.child_by_field_name("function").ok_or(unsupported)?;
            if let Some(binding) = declarator(r, callee, first) {
                let args = node
                    .child_by_field_name("arguments")
                    .filter(|n| n.kind() == "argument_list")
                    .ok_or(unsupported)?;
                let mut cursor = args.walk();
                let mut operands = args
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() != "comment")
                    .peekable();
                if operands.peek().is_none() {
                    return Err("direct-init-unproved:other");
                }
                if callee.kind() != "subscript_expression" {
                    for arg in operands {
                        value_operand(r, root, arg)?;
                    }
                }
                (binding, true)
            } else {
                (declarator(r, node, first).ok_or(unsupported)?, false)
            }
        }
        _ => (declarator(r, node, first).ok_or(unsupported)?, false),
    };
    Ok(Item {
        capture: node,
        binding,
        initialized,
    })
}

// Walk outward along the validated last spine. Its subscript lists and
// optional '=' value occur in source order. Skip only those ranges, never
// direct arguments or any part of a preceding item, even one with no gain.
fn statement_macros(
    r: &Request<'_, '_>,
    root: Node<'_>,
    last: &Item<'_>,
) -> Result<(), &'static str> {
    let mut start = root.start_byte();
    let mut node = last.binding.name;
    loop {
        let value = match node.kind() {
            "subscript_expression" => node.child_by_field_name("indices"),
            "assignment_expression" => node.child_by_field_name("right"),
            _ => None,
        };
        if let Some(value) = value {
            macro_free(
                r,
                &r.file.source[start..value.start_byte()],
                "macro-statement",
            )?;
            start = value.end_byte();
        }
        if node == last.capture {
            return macro_free(r, &r.file.source[start..root.end_byte()], "macro-statement");
        }
        node = node.parent().ok_or("unsupported-form")?;
    }
}

fn statement<'t>(r: &Request<'_, '_>, root: Node<'t>) -> Result<Vec<Item<'t>>, &'static str> {
    enclosing(r, root.parent().ok_or("not-a-host")?)?;
    directive_free(r.file.node_text(&root))?;
    let mut items = Vec::new();
    let mut rest = root;
    while rest.kind() == "comma_expression" {
        let left = rest.child_by_field_name("left").ok_or("unsupported-form")?;
        items.push(item(r, root, left, items.is_empty())?);
        rest = rest
            .child_by_field_name("right")
            .ok_or("unsupported-form")?;
    }
    let last = item(r, root, rest, items.is_empty())?;
    statement_macros(r, root, &last)?;
    items.push(last);
    Ok(items)
}

fn starts_with_head(r: &Request<'_, '_>, mut node: Node<'_>) -> bool {
    loop {
        let field = match node.kind() {
            "comma_expression" | "assignment_expression" => "left",
            "call_expression" => "function",
            "subscript_expression" => "argument",
            _ => return false,
        };
        let Some(next) = node.child_by_field_name(field) else {
            return false;
        };
        if node.kind() == "call_expression" && keyword(r, next) {
            return true;
        }
        node = next;
    }
}

fn trace(r: &Request<'_, '_>, node: Node<'_>, reason: &str) {
    eprintln!(
        "#1075 {}",
        serde_json::json!({"path":r.file.path,"start":node.start_byte(),"end":node.end_byte(),"reason":reason})
    );
}

fn block_scope(host: Node<'_>) -> bool {
    std::iter::successors(host.parent(), |n| n.parent())
        .find(|n| {
            matches!(
                n.kind(),
                "compound_statement"
                    | "translation_unit"
                    | "declaration_list"
                    | "field_declaration_list"
            )
        })
        .is_some_and(|n| n.kind() == "compound_statement")
}

pub(super) fn collect(
    r: &Request<'_, '_>,
    observe: bool,
    (mut spans, mut observation): (Vec<PathSpan>, AssignmentSpanObservation),
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let text = r.file.node_text(&r.owner);
    if !KEYWORDS.iter().any(|&kw| {
        text.match_indices(kw)
            .any(|(i, _)| text[i + kw.len()..].trim_start().starts_with(['(', '/']))
    }) {
        return (spans, observation);
    }
    let tracing =
        std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"));
    let original = spans.len();
    let mut builtins = BTreeMap::new();
    let mut stack = vec![r.owner];
    while let Some(host) = stack.pop() {
        if host.is_error() {
            continue;
        }
        stack.extend(host.named_children(&mut host.walk()));
        let root = match host.kind() {
            "expression_statement" => only(host),
            "for_statement" => host.child_by_field_name("initializer"),
            "condition_clause" if tracing => host.child_by_field_name("value"),
            _ => continue,
        };
        let Some(root) = root else {
            continue;
        };
        if !starts_with_head(r, root) {
            continue;
        }
        if host.kind() == "condition_clause"
            || (host.kind() == "expression_statement" && !block_scope(host))
        {
            if tracing {
                trace(
                    r,
                    root,
                    if host.kind() == "condition_clause" {
                        "not-a-host"
                    } else {
                        "not-block-scope"
                    },
                );
            }
            continue;
        }
        if host.has_error() {
            continue;
        }
        let items = match statement(r, root) {
            Ok(items) => items,
            Err(reason) => {
                if tracing {
                    trace(r, root, reason);
                }
                continue;
            }
        };
        for item in items.into_iter().filter(|i| i.initialized) {
            let name = item.binding.name;
            let spelling = r.file.node_text(&name);
            if name.is_missing() || !crate::ast::is_plain_ident(spelling) {
                continue;
            }
            let represented = spans[..original].iter().any(|s| {
                s.path.base == spelling
                    && s.start_byte <= name.start_byte()
                    && name.end_byte() <= s.end_byte
            });
            if represented {
                continue;
            }
            if item.binding.array_object {
                if tracing {
                    trace(r, name, "array-object");
                }
                continue;
            }
            let line = name.start_position().row + 1;
            if !r.lines.contains(&line) {
                continue;
            }
            let span = PathSpan {
                path: crate::access_path::AccessPath::simple(spelling),
                line,
                start_byte: name.start_byte(),
                end_byte: name.end_byte(),
            };
            if evaluation::evaluated(r, &span, &mut builtins) {
                if observe {
                    observation.emitted.push(r.binding_write(
                        &span,
                        item.capture,
                        DefSiteDispatch::Cpp,
                        "cpp.builtin-declarator",
                        "builtin-recovery",
                    ));
                }
                spans.push(span);
            }
        }
    }
    if original != spans.len() {
        let order = |s: &PathSpan| (s.line, s.start_byte, s.end_byte);
        spans.sort_by_key(order);
        observation.emitted.sort_by_key(|r| order(&r.span));
    }
    (spans, observation)
}
