//! Recover a closed set of block-scope builtin declarations parsed as expressions by C++.
use super::*;
use std::collections::BTreeMap;

const KEYWORDS: [&str; 5] = ["int", "char", "bool", "float", "double"];

fn only(node: Node<'_>) -> Option<Node<'_>> {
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

fn value_operand(r: &Request<'_, '_>, root: Node<'_>, arg: Node<'_>) -> bool {
    match arg.kind() {
        "number_literal"
        | "char_literal"
        | "string_literal"
        | "concatenated_string"
        | "raw_string_literal"
        | "true"
        | "false"
        | "null" => true,
        "identifier" => {
            let name = r.file.node_text(&arg);
            let file = r.file.tree.root_node();
            evaluation::visible_value(r, root, name)
                && r.file.source.match_indices(name).all(|(start, _)| {
                    let end = start + name.len();
                    !file.descendant_for_byte_range(start, end).is_some_and(|n| {
                        n.kind() == "type_identifier"
                            && n.start_byte() == start
                            && n.end_byte() == end
                    })
                })
        }
        _ => false,
    }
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
                if operands.peek().is_none()
                    || (callee.kind() != "subscript_expression"
                        && !operands.all(|arg| value_operand(r, root, arg)))
                {
                    return Err("direct-init-unproved");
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

fn statement<'t>(r: &Request<'_, '_>, root: Node<'t>) -> Result<Vec<Item<'t>>, &'static str> {
    let mut items = Vec::new();
    let mut rest = root;
    while rest.kind() == "comma_expression" {
        let left = rest.child_by_field_name("left").ok_or("unsupported-form")?;
        items.push(item(r, root, left, items.is_empty())?);
        rest = rest
            .child_by_field_name("right")
            .ok_or("unsupported-form")?;
    }
    items.push(item(r, root, rest, items.is_empty())?);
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
