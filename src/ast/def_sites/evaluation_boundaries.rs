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

fn global_name(n: Node<'_>) -> Option<Node<'_>> {
    if n.kind() == "qualified_identifier"
        && n.child_by_field_name("scope").is_none()
        && n.child(0).is_some_and(|c| c.kind() == "::")
    {
        n.child_by_field_name("name")
    } else {
        None
    }
}

pub(super) fn callee_name(n: Node<'_>) -> Option<Node<'_>> {
    let n = unparenthesized(n)?;
    let n = global_name(n).unwrap_or(n);
    (n.kind() == "identifier").then_some(n)
}

// S5 also recognizes GNU-wrapped spellings. S4 lookup keeps its own syntax.
pub(super) fn gain_callee_name(mut n: Node<'_>) -> Option<Node<'_>> {
    loop {
        n = unparenthesized(n)?;
        if n.kind() != "extension_expression" {
            return callee_name(n);
        }
        let children = operands(n);
        let [inner] = children.as_slice() else {
            return None;
        };
        n = *inner;
    }
}

// The C++ grammar can parse (::f)(args) as a cast. Only a bare global
// name followed by a parenthesized value can also spell this call.
pub(super) fn cast_callee_name(cast: Node<'_>) -> Option<Node<'_>> {
    if cast.child_by_field_name("value")?.kind() != "parenthesized_expression" {
        return None;
    }
    let parts = operands(cast.child_by_field_name("type")?);
    let [qualified] = parts.as_slice() else {
        return None;
    };
    global_name(*qualified).filter(|n| n.kind() == "type_identifier")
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
    unbound_spelling(file, name)
}

// A name seen in a declaration (including a recovered old-mode keyword) is
// positive evidence of a possible ordinary binding. A grammar keyword used
// in a specifier elsewhere in the same file is not such a declaration.
pub(super) fn unbound_spelling(file: &ParsedFile, name: Node<'_>) -> bool {
    let text = file.node_text(&name);
    let root = file.tree.root_node();
    file.source.match_indices(text).all(|(start, _)| {
        let Some(token) = root.descendant_for_byte_range(start, start + text.len()) else {
            return false;
        };
        let keyword = token.parent().is_some_and(|parent| {
            parent.child(0) == Some(token)
                && matches!(
                    (text, parent.kind()),
                    ("alignof", "alignof_expression")
                        | ("decltype", "decltype")
                        | ("noexcept", "noexcept")
                        | ("requires", "requires_clause" | "requires_expression")
                )
        });
        keyword
            || token == name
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

fn invoked_lambda(file: &ParsedFile, mut n: Node<'_>) -> bool {
    if let Some(declarator) = n.child_by_field_name("declarator") {
        if declarator.has_error() {
            return false;
        }
        if let Some(params) = declarator.child_by_field_name("parameters") {
            // C++ 0.23.4 represents 'this auto' as a constrained placeholder.
            // Inspect the first parameter token, skipping trivia and attributes.
            let mut first = operands(params).first().copied();
            while let Some(part) = first {
                if part.child_count() == 0 {
                    if file.node_text(&part) == "this" {
                        return false;
                    }
                    break;
                }
                first = part.children(&mut part.walk()).find(|c| {
                    !matches!(
                        c.kind(),
                        "comment" | "attribute_declaration" | "attribute_specifier"
                    )
                });
            }
        }
    }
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

pub(super) fn deferred(file: &ParsedFile, n: Node<'_>, child: Node<'_>) -> bool {
    match n.kind() {
        "function_definition" => {
            matches!(
                child.kind(),
                "compound_statement" | "field_initializer_list" | "try_statement"
            ) && member_definition(n)
        }
        "lambda_expression" => {
            n.child_by_field_name("body") == Some(child) && !invoked_lambda(file, n)
        }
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

pub(super) fn assume_attribute(request: &Request<'_, '_>, n: Node<'_>) -> bool {
    request.file.language == Language::Cpp
        && n.child_by_field_name("prefix").is_none()
        && n.child_by_field_name("name")
            .is_some_and(|name| request.file.node_text(&name) == "assume")
        && request.census.get("assume").is_none()
}

pub(super) fn constant_context(request: &Request<'_, '_>, n: Node<'_>, child: Node<'_>) -> bool {
    let file = request.file;
    // GNU attribute names look like ordinary calls in the C and C++ trees,
    // even when the attribute itself is named __builtin_assume.
    if n.parent()
        .filter(|p| p.kind() == "argument_list")
        .and_then(|p| p.parent())
        .is_some_and(|p| p.kind() == "attribute_specifier")
    {
        return true;
    }
    match n.kind() {
        "attribute" => child.kind() == "argument_list" && !assume_attribute(request, n),
        "attribute_specifier" => child.kind() == "argument_list",
        "argument_list" => builtin_constant_operand(file, n, child),
        _ if file.language != Language::Cpp => false,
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

fn builtin_constant_operand(file: &ParsedFile, args: Node<'_>, child: Node<'_>) -> bool {
    let Some(name) = args
        .parent()
        .and_then(|call| call.child_by_field_name("function"))
        .and_then(callee_name)
    else {
        return false;
    };
    let index = match file.node_text(&name) {
        "__builtin_choose_expr" => 0,
        "__builtin_object_size" | "__builtin_dynamic_object_size" => 1,
        "__builtin_assume"
        | "__builtin_classify_type"
        | "__builtin_constant_p"
        | "__builtin_types_compatible_p"
        | "__alignof"
        | "__alignof__"
        | "_Alignof"
        | "__typeof"
        | "__typeof__"
        | "__typeof_unqual"
        | "__typeof_unqual__" => return false,
        // Implementation-reserved callees include target-specific intrinsics
        // outside the __builtin_ namespace. Do not infer their operand modes.
        spelling => {
            let reserved = spelling.starts_with("__")
                || spelling
                    .as_bytes()
                    .strip_prefix(b"_")
                    .and_then(|rest| rest.first())
                    .is_some_and(u8::is_ascii_uppercase);
            return reserved && child.is_named();
        }
    };
    operands(args).get(index) == Some(&child)
}
