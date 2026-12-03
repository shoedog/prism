//! Edges across which an outer unevaluated expression cannot classify a write.
use super::*;

pub(super) fn unparenthesized(mut n: Node<'_>) -> Option<Node<'_>> {
    while n.kind() == "parenthesized_expression" {
        let children = operands(n);
        let [inner] = children.as_slice() else {
            return None;
        };
        n = *inner;
    }
    Some(n)
}

pub(super) fn callee_name(n: Node<'_>) -> Option<Node<'_>> {
    let mut n = unparenthesized(n)?;
    if n.kind() == "qualified_identifier"
        && n.child_by_field_name("scope").is_none()
        && n.child(0).is_some_and(|c| c.kind() == "::")
    {
        n = n.child_by_field_name("name")?;
    }
    (n.kind() == "identifier").then_some(n)
}

// A reserved spelling alone does not establish lookup. Veto any other use
// which could introduce the name, including a later class member. Deliberately
// over-approximate scope. Includes and token pastes can introduce unseen names.
pub(super) fn builtin(request: &Request<'_, '_>, name: Node<'_>) -> bool {
    let file = request.file;
    let text = file.node_text(&name);
    if request.census.incomplete()
        || request.census.get(text).is_some()
        || file
            .source
            .lines()
            .any(|line| line.trim_end().ends_with('\\'))
        || file.source.contains("??/")
        || file.source.contains("\\u")
        || file.source.contains("\\U")
    {
        return false;
    }
    let root = file.tree.root_node();
    if file.source.contains('#') || file.source.contains("%:") {
        let mut pending = vec![root];
        while let Some(n) = pending.pop() {
            if matches!(n.kind(), "preproc_include" | "preproc_call") {
                return false;
            }
            if n.kind() == "preproc_arg"
                && ["##", "%:%:"]
                    .iter()
                    .any(|s| file.node_text(&n).contains(s))
            {
                return false;
            }
            pending.extend(n.named_children(&mut n.walk()));
        }
    }
    file.source.match_indices(text).all(|(start, _)| {
        let Some(token) = root.descendant_for_byte_range(start, start + text.len()) else {
            return false;
        };
        token == name
            || matches!(token.kind(), "comment" | "string_content")
            || std::iter::successors(token.parent(), |n| n.parent())
                .take_while(|n| {
                    matches!(
                        n.kind(),
                        "parenthesized_expression" | "qualified_identifier" | "call_expression"
                    )
                })
                .find(|n| n.kind() == "call_expression")
                .and_then(|call| call.child_by_field_name("function"))
                .and_then(callee_name)
                == Some(token)
    })
}

// A parenthesized sibling cannot move this arm's delimiter when every
// expansion inside the sibling preserves its own bracket nesting.
pub(super) fn macro_geometry(
    request: &Request<'_, '_>,
    node: Node<'_>,
    arm_leaf: Option<Node<'_>>,
) -> bool {
    if request.census.incomplete() {
        return true;
    }
    if request.census.is_empty() {
        return false;
    }
    for part in operands(node) {
        let shielded = arm_leaf.is_none()
            || part.kind() == "parenthesized_expression"
                && !part.has_error()
                && arm_leaf.is_some_and(|leaf| {
                    !declarations::contains(part, leaf.start_byte(), leaf.end_byte())
                });
        let mut pending = vec![part];
        while let Some(n) = pending.pop() {
            if matches!(
                n.kind(),
                "comment" | "string_literal" | "char_literal" | "raw_string_literal"
            ) {
                continue;
            }
            if n.child_count() == 0
                && request
                    .census
                    .get(request.file.node_text(&n))
                    .is_some_and(|f| !shielded || f.poisoned || f.unbalanced || f.paren_open)
            {
                return true;
            }
            pending.extend(n.children(&mut n.walk()));
        }
    }
    false
}

fn member_definition(n: Node<'_>) -> bool {
    if n.kind() != "function_definition" {
        return false;
    }
    std::iter::successors(n.parent(), |p| p.parent())
        .find(|p| {
            !matches!(
                p.kind(),
                "template_declaration"
                    | "preproc_if"
                    | "preproc_ifdef"
                    | "preproc_elif"
                    | "preproc_elifdef"
                    | "preproc_else"
            )
        })
        .is_some_and(|p| p.kind() == "field_declaration_list")
}

fn invoked_lambda(mut n: Node<'_>) -> bool {
    while let Some(parent) = n.parent() {
        if parent.kind() == "call_expression" {
            return parent.child_by_field_name("function") == Some(n);
        }
        if parent.kind() != "parenthesized_expression" {
            break;
        }
        n = parent;
    }
    false
}

fn field(n: Node<'_>, child: Node<'_>, name: &str) -> bool {
    n.children_by_field_name(name, &mut n.walk())
        .any(|c| c == child)
}

pub(super) fn deferred(n: Node<'_>, child: Node<'_>) -> bool {
    match n.kind() {
        "function_definition" => {
            matches!(
                child.kind(),
                "compound_statement" | "field_initializer_list" | "try_statement"
            ) && member_definition(n)
        }
        "lambda_expression" => n.child_by_field_name("body") == Some(child) && !invoked_lambda(n),
        "field_declaration" | "optional_parameter_declaration" => field(n, child, "default_value"),
        _ => false,
    }
}

// The one bound we can prove is a VLA here is a direct store of a literal to
// an int parameter in the outermost block. No inner scope or overloaded target.
fn alignof_vla_store(file: &ParsedFile, bound: Node<'_>) -> bool {
    let Some(store) = unparenthesized(bound).filter(|n| n.kind() == "assignment_expression") else {
        return false;
    };
    let Some(lhs) = store
        .child_by_field_name("left")
        .filter(|n| n.kind() == "identifier")
    else {
        return false;
    };
    if !store
        .child_by_field_name("right")
        .is_some_and(|n| n.kind() == "number_literal")
    {
        return false;
    }
    let mut ancestors = std::iter::successors(bound.parent(), |n| n.parent());
    if !ancestors
        .by_ref()
        .take_while(|n| {
            matches!(
                n.kind(),
                "array_declarator"
                    | "abstract_array_declarator"
                    | "type_descriptor"
                    | "alignof_expression"
            )
        })
        .any(|n| n.kind() == "alignof_expression")
    {
        return false;
    }
    let Some(block) = ancestors.find(|n| {
        matches!(
            n.kind(),
            "compound_statement"
                | "lambda_expression"
                | "field_declaration_list"
                | "for_statement"
                | "if_statement"
                | "switch_statement"
                | "while_statement"
        )
    }) else {
        return false;
    };
    let Some(params) = block
        .parent()
        .filter(|n| block.kind() == "compound_statement" && n.kind() == "function_definition")
        .and_then(|n| n.child_by_field_name("declarator"))
        .and_then(|n| n.child_by_field_name("parameters"))
    else {
        return false;
    };
    operands(params).into_iter().any(|p| {
        p.child_by_field_name("type")
            .is_some_and(|n| n.kind() == "primitive_type" && file.node_text(&n) == "int")
            && p.child_by_field_name("declarator").is_some_and(|n| {
                n.kind() == "identifier" && file.node_text(&n) == file.node_text(&lhs)
            })
    })
}

pub(super) fn constant_context(file: &ParsedFile, n: Node<'_>, child: Node<'_>) -> bool {
    match n.kind() {
        "noexcept"
        | "requires_clause"
        | "type_requirement"
        | "template_argument_list"
        | "alignas_qualifier"
        | "bitfield_clause"
        | "static_assert_declaration"
        | "explicit_function_specifier"
        | "template_parameter_list" => true,
        "enumerator" => field(n, child, "value"),
        "array_declarator" | "abstract_array_declarator" | "new_declarator" => {
            (field(n, child, "size") || field(n, child, "length"))
                && !alignof_vla_store(file, child)
        }
        "argument_list" => {
            let name = n
                .parent()
                .and_then(|call| call.child_by_field_name("function"))
                .and_then(callee_name);
            let index = match name.map(|name| file.node_text(&name)) {
                Some("__builtin_choose_expr") => 0,
                Some("__builtin_object_size" | "__builtin_dynamic_object_size") => 1,
                _ => return false,
            };
            operands(n).get(index) == Some(&child)
        }
        "compound_requirement" => child.kind() == "trailing_return_type",
        "requires_expression" => field(n, child, "parameters"),
        "case_statement" => field(n, child, "value"),
        "if_statement" => {
            field(n, child, "condition")
                && n.children(&mut n.walk()).any(|c| c.kind() == "constexpr")
        }
        "declaration" => operands(n)
            .into_iter()
            .any(|c| matches!(file.node_text(&c), "constexpr" | "constinit" | "const")),
        _ => false,
    }
}
