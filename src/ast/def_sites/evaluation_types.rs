//! Bounded positive type evidence for evaluation operands. Unknown declarators,
//! names and scopes end the proof, including shadowing declarations.
use super::*;

#[derive(Clone)]
enum Type {
    Scalar,
    Object,
    Pointer(Box<Type>),
    Array,
}

fn only(n: Node<'_>) -> Option<Node<'_>> {
    let children = operands(n);
    match children.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

fn primitive(r: &Request<'_, '_>, n: Node<'_>) -> bool {
    matches!(n.kind(), "primitive_type" | "sized_type_specifier")
        && r.file.node_text(&n).split_whitespace().all(|w| {
            matches!(
                w,
                "bool"
                    | "_Bool"
                    | "char"
                    | "short"
                    | "int"
                    | "long"
                    | "signed"
                    | "unsigned"
                    | "float"
                    | "double"
                    | "wchar_t"
                    | "char16_t"
                    | "char32_t"
            ) && r.census.get(w).is_none()
        })
}

fn fixed_size(r: &Request<'_, '_>, n: Node<'_>) -> bool {
    n.child_by_field_name("size")
        .and_then(|s| small_int(r.file, s))
        .is_some_and(|v| v > 0)
}

// Declarators nest outside-in. Reject a variable dimension even behind a
// pointer: typeof of a pointer to VLA is itself variably modified.
fn declared(mut d: Node<'_>, mut ty: Type, spelling: &str, r: &Request<'_, '_>) -> Option<Type> {
    loop {
        match d.kind() {
            "identifier" | "field_identifier" => {
                return (r.file.node_text(&d) == spelling).then_some(ty)
            }
            "array_declarator" if fixed_size(r, d) => ty = Type::Array,
            "pointer_declarator" => ty = Type::Pointer(Box::new(ty)),
            "parenthesized_declarator" => {
                d = only(d)?;
                continue;
            }
            _ => return None,
        }
        d = d.child_by_field_name("declarator")?;
    }
}

fn mentions(file: &ParsedFile, n: Node<'_>, name: &str) -> bool {
    file.node_text(&n)
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .any(|w| w == name)
}

fn tag_kind(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "struct_specifier" | "union_specifier" | "enum_specifier"
    )
}

// Visit declarations in reverse visibility order, including the declarator
// currently being initialized. Do not search into siblings' nested scopes.
fn visible<'t>(
    r: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
    tag: bool,
) -> Option<(Node<'t>, Node<'t>)> {
    let file = r.file;
    let mut child = at;
    while let Some(scope) = child.parent() {
        let candidates = match scope.kind() {
            "compound_statement" | "translation_unit" => operands(scope)
                .into_iter()
                .take_while(|n| n.start_byte() <= child.start_byte())
                .collect::<Vec<_>>(),
            "function_definition" if scope.child_by_field_name("body") == Some(child) => {
                let f = scope.child_by_field_name("declarator")?;
                if f.kind() != "function_declarator" {
                    return None;
                }
                operands(f.child_by_field_name("parameters")?)
            }
            // These may introduce a binding outside an ordinary declaration.
            "lambda_expression"
            | "for_statement"
            | "if_statement"
            | "while_statement"
            | "switch_statement"
            | "catch_clause"
            | "for_range_loop"
            | "template_declaration"
            | "field_declaration_list"
            | "namespace_definition" => return None,
            _ => {
                child = scope;
                continue;
            }
        };
        for decl in candidates.into_iter().rev() {
            if !mentions(file, decl, name) {
                continue;
            }
            if matches!(decl.kind(), "declaration" | "parameter_declaration") {
                let ty = decl.child_by_field_name("type")?;
                if tag {
                    if tag_kind(ty)
                        && ty.child_by_field_name("body").is_some()
                        && ty
                            .child_by_field_name("name")
                            .is_some_and(|n| file.node_text(&n) == name)
                        && ty.end_byte() <= at.start_byte()
                    {
                        return Some((ty, ty));
                    }
                    continue;
                }
                for d in decl.children_by_field_name("declarator", &mut decl.walk()) {
                    let spine = if d.kind() == "init_declarator" {
                        d.child_by_field_name("declarator")?
                    } else {
                        d
                    };
                    if spine.end_byte() <= at.start_byte()
                        && declarations::binding(spine).map_or_else(
                            || mentions(file, spine, name),
                            |(id, _)| file.node_text(&id) == name,
                        )
                    {
                        // Even an unsupported declarator shadows an outer proof.
                        return (!decl.has_error()).then_some((ty, spine));
                    }
                }
            } else if tag
                && tag_kind(decl)
                && decl
                    .child_by_field_name("name")
                    .is_some_and(|n| file.node_text(&n) == name)
            {
                return Some((decl, decl)); // includes an incomplete forward declaration
            } else if r.file.language == Language::Cpp
                && decl.kind() == "expression_statement"
                && decl != child
                && operands(decl).iter().any(|n| {
                    n.kind() == "call_expression"
                        || n.child_by_field_name("left")
                            .is_some_and(|left| left.kind() == "call_expression")
                })
            {
                return None;
            } else if decl.is_error()
                || matches!(
                    decl.kind(),
                    "type_definition"
                        | "alias_declaration"
                        | "using_declaration"
                        | "preproc_if"
                        | "preproc_ifdef"
                )
            {
                return None;
            } else if !tag && tag_kind(decl) && decl.kind() == "enum_specifier" {
                return None;
            }
        }
        if scope.kind() == "function_definition"
            && r.file.language == Language::Cpp
            && !scope
                .child_by_field_name("declarator")
                .and_then(|d| d.child_by_field_name("declarator"))
                .is_some_and(|d| d.kind() == "identifier")
        {
            return None; // a qualified definition can find members through its class
        }
        child = scope;
    }
    None
}

fn base_type(r: &Request<'_, '_>, n: Node<'_>) -> Option<Type> {
    if primitive(r, n) {
        return Some(Type::Scalar);
    }
    if !tag_kind(n) {
        return None;
    }
    let name = n.child_by_field_name("name")?;
    let name = r.file.node_text(&name);
    if r.census.get(name).is_some() {
        return None;
    }
    let def = if n.child_by_field_name("body").is_some() {
        n
    } else {
        visible(r, n, name, true)?.0
    };
    if def.kind() != n.kind() || def.has_error() {
        return None;
    }
    let body = def.child_by_field_name("body")?;
    if n.kind() == "enum_specifier" {
        return Some(Type::Object);
    }
    for member in operands(body) {
        if member.kind() != "field_declaration"
            || !primitive(r, member.child_by_field_name("type")?)
        {
            return None;
        }
        for mut d in member.children_by_field_name("declarator", &mut member.walk()) {
            while matches!(d.kind(), "array_declarator" | "pointer_declarator") {
                if d.kind() == "array_declarator" && !fixed_size(r, d) {
                    return None;
                }
                d = d.child_by_field_name("declarator")?;
            }
            if d.kind() != "field_identifier" {
                return None;
            }
        }
    }
    Some(Type::Object)
}

// In C23, typeof(expr) name; is a declaration. The C grammar can recover
// its declarator inside ERROR or after an inserted semicolon. In both cases
// require the complete source declaration, including the real terminator.
fn recovered_typeof_declarator(call: Node<'_>) -> Option<Node<'_>> {
    let stmt = call.parent()?;
    if call.kind() != "call_expression"
        || call.has_error()
        || stmt.kind() != "expression_statement"
        || !matches!(
            stmt.parent()?.kind(),
            "compound_statement" | "translation_unit"
        )
    {
        return None;
    }
    fn parts(n: Node<'_>) -> Vec<Node<'_>> {
        n.children(&mut n.walk())
            .filter(|c| c.kind() != "comment")
            .collect()
    }
    let name = match parts(stmt).as_slice() {
        [expr, err, semi]
            if *expr == call && err.is_error() && semi.kind() == ";" && !semi.is_missing() =>
        {
            only(*err).filter(|id| id.byte_range() == err.byte_range())?
        }
        [expr, semi] if *expr == call && semi.kind() == ";" && semi.is_missing() => {
            let next = std::iter::successors(stmt.next_sibling(), |n| n.next_sibling())
                .find(|n| n.kind() != "comment")?;
            if next.kind() != "expression_statement" || next.has_error() {
                return None;
            }
            match parts(next).as_slice() {
                [id, end] if end.kind() == ";" && !end.is_missing() => *id,
                _ => return None,
            }
        }
        _ => return None,
    };
    (name.kind() == "identifier").then_some(name)
}

fn typeof_name(r: &Request<'_, '_>, name: Node<'_>) -> bool {
    if name.kind() != "identifier" || r.census.get(r.file.node_text(&name)).is_some() {
        return false;
    }
    match r.file.node_text(&name) {
        "__typeof__" => true,
        "typeof" | "typeof_unqual" if r.file.language == Language::C => {
            // Both spellings can name an ordinary function in earlier dialects.
            // Require a declaration type slot (or its narrow grammar recovery).
            let typed = name.parent().is_some_and(|p| {
                p.kind() == "macro_type_specifier"
                    || recovered_typeof_declarator(p)
                        .is_some_and(|id| r.census.get(r.file.node_text(&id)).is_none())
            });
            typed && boundaries::builtin(r, name)
        }
        _ => false,
    }
}

// Old-dialect functions and recovery-shaped declarations share S4a's shielding.
// Only an admitted operator can change its retained contribution's metadata.
fn operator(r: &Request<'_, '_>, n: Node<'_>) -> bool {
    if n.kind() == "sizeof_expression" {
        return r.census.get("sizeof").is_none();
    }
    let name = match n.kind() {
        "call_expression" => n.child_by_field_name("function"),
        "macro_type_specifier" => n.child_by_field_name("name"),
        _ => None,
    };
    name.is_some_and(|id| {
        typeof_name(r, id)
            || n.kind() == "call_expression"
                && r.file.language == Language::Cpp
                && id.kind() == "identifier"
                && r.file.node_text(&id) == "typeid"
                && r.census.get("typeid").is_none()
    })
}

fn expression(r: &Request<'_, '_>, node: Node<'_>, depth: usize) -> Option<Type> {
    if depth > 12 || node.has_error() {
        return None;
    }
    let n = boundaries::unparenthesized(node)?;
    let sub = |n| expression(r, n, depth + 1);
    match n.kind() {
        "identifier" => {
            let name = r.file.node_text(&n);
            if r.census.get(name).is_some() {
                return None;
            }
            let (ty, d) = visible(r, n, name, false)?;
            declared(d, base_type(r, ty)?, name, r)
        }
        "number_literal" if small_int(r.file, n).is_some() => Some(Type::Scalar),
        "pointer_expression" if n.child_by_field_name("operator")?.kind() == "*" => {
            match sub(n.child_by_field_name("argument")?)? {
                Type::Pointer(ty) => Some(*ty),
                _ => None,
            }
        }
        "assignment_expression"
            if n.child_by_field_name("operator")?.kind() != "="
                || !matches!(
                    sub(n.child_by_field_name("right")?)?,
                    Type::Scalar | Type::Pointer(_)
                ) =>
        {
            None
        }
        "update_expression" | "assignment_expression" => {
            let arg = n
                .child_by_field_name("argument")
                .or_else(|| n.child_by_field_name("left"))?;
            let t = sub(arg)?;
            matches!(t, Type::Scalar | Type::Pointer(_)).then_some(t)
        }
        "call_expression" if typeof_name(r, n.child_by_field_name("function")?) => {
            sub(only(n.child_by_field_name("arguments")?)?)
        }
        "compound_statement" => {
            let last = operands(n).last().copied()?;
            if last.kind() != "expression_statement" {
                return None;
            }
            sub(only(last)?)
        }
        _ => None,
    }
}

fn type_descriptor(r: &Request<'_, '_>, n: Node<'_>, leaf: Node<'_>) -> bool {
    let Some(base) = n.child_by_field_name("type") else {
        return false;
    };
    if base_type(r, base).is_none() {
        return false;
    }
    let Some(mut d) = n.child_by_field_name("declarator") else {
        return true;
    };
    let mut retain = false;
    let mut known_bounds = true;
    loop {
        match d.kind() {
            "abstract_array_declarator" => {
                let Some(size) = d.child_by_field_name("size") else {
                    return false;
                };
                let ordinary_read = size.kind() == "identifier"
                    && matches!(expression(r, size, 0), Some(Type::Scalar));
                retain |= declarations::contains(size, leaf.start_byte(), leaf.end_byte())
                    && !fixed_size(r, d)
                    && !ordinary_read;
                known_bounds &= fixed_size(r, d)
                    || ordinary_read
                    || size.kind() == "update_expression"
                        && matches!(expression(r, size, 0), Some(Type::Scalar));
            }
            "abstract_parenthesized_declarator" => {
                let Some(inner) = only(d) else {
                    return false;
                };
                d = inner;
                continue;
            }
            "abstract_pointer_declarator" => {
                // Only pointer as the innermost declarator makes every bound irrelevant.
                if d.child_by_field_name("declarator").is_none() {
                    return true;
                }
            }
            _ => return false,
        }
        let Some(next) = d.child_by_field_name("declarator") else {
            return known_bounds && !retain;
        };
        d = next;
    }
}

// C++ treats array sizes as constant-evaluation boundaries by default.
// Only the enclosing sizeof type operand can override this one edge.
pub(super) fn bound_host(n: Node<'_>, child: Node<'_>) -> Option<usize> {
    if n.kind() != "abstract_array_declarator" || n.child_by_field_name("size") != Some(child) {
        return None;
    }
    let descriptor = std::iter::successors(n.parent(), |p| p.parent()).find(|p| {
        !matches!(
            p.kind(),
            "abstract_array_declarator"
                | "abstract_pointer_declarator"
                | "abstract_parenthesized_declarator"
        )
    })?;
    let host = descriptor.parent()?;
    (host.kind() == "sizeof_expression" && host.child_by_field_name("type") == Some(descriptor))
        .then_some(host.id())
}

// None means the spelling lacks operator authority. A retained operand of an
// admitted operator stays distinguishable in the observation ledger.
pub(super) fn proof(r: &Request<'_, '_>, n: Node<'_>, leaf: Node<'_>) -> Option<bool> {
    operator(r, n).then(|| suppress(r, n, leaf))
}

fn suppress(r: &Request<'_, '_>, n: Node<'_>, leaf: Node<'_>) -> bool {
    if n.has_error() || r.census.incomplete() || boundaries::macro_geometry(r, n, None) {
        return false;
    }
    match n.kind() {
        "sizeof_expression" => {
            n.child_by_field_name("type")
                .is_some_and(|t| type_descriptor(r, t, leaf))
                || n.child_by_field_name("value")
                    .is_some_and(|v| expression(r, v, 0).is_some())
        }
        "macro_type_specifier" => n
            .child_by_field_name("type")
            .and_then(only)
            .is_some_and(|t| {
                if primitive(r, t) {
                    return true;
                }
                let name = r.file.node_text(&t);
                t.kind() == "type_identifier"
                    && r.census.get(name).is_none()
                    && visible(r, t, name, false)
                        .and_then(|(ty, d)| declared(d, base_type(r, ty)?, name, r))
                        .is_some()
            }),
        "call_expression" => {
            let Some(name) = n.child_by_field_name("function") else {
                return false;
            };
            let Some(arg) = n.child_by_field_name("arguments").and_then(only) else {
                return false;
            };
            if r.file.node_text(&name) != "typeid" {
                return expression(r, arg, 0).is_some();
            }
            boundaries::unparenthesized(arg).is_some_and(|v| {
                (v.kind() == "number_literal"
                    || v.kind() == "update_expression"
                        && v.child_by_field_name("operator")
                            .is_some_and(|op| op.end_byte() == v.end_byte()))
                    && matches!(expression(r, v, 0), Some(Type::Scalar))
            })
        }
        _ => false,
    }
}

// C's type-only alignof grammar recovers a GNU typeof expression as an
// abstract declarator. Admit exactly the balanced postfix update witnesses.
pub(super) fn recovered_alignof(r: &Request<'_, '_>, n: Node<'_>) -> bool {
    if n.kind() != "alignof_expression"
        || !n.has_error()
        || r.file.language != Language::C
        || !n.child(0).is_some_and(|k| k.kind() == "_Alignof")
        || r.census.get("_Alignof").is_some()
        || r.census.get("__typeof__").is_some()
        || !n.child_by_field_name("type").is_some_and(|d| {
            d.child_by_field_name("type").is_some_and(|t| {
                t.kind() == "type_identifier" && r.file.node_text(&t) == "__typeof__"
            })
        })
    {
        return false;
    }
    fn tokens<'t>(n: Node<'t>, out: &mut Vec<Node<'t>>) {
        if n.is_missing() || n.child_count() == 0 {
            out.push(n);
        } else {
            for c in n.children(&mut n.walk()).filter(|c| c.kind() != "comment") {
                tokens(c, out);
            }
        }
    }
    let mut leaves = Vec::new();
    tokens(n, &mut leaves);
    let kinds: Vec<_> = leaves.iter().map(|n| r.file.node_text(n)).collect();
    let ident = match kinds.as_slice() {
        ["_Alignof", "(", "__typeof__", "(", v, "++" | "--", ")", ")"]
        | ["_Alignof", "(", "__typeof__", "(", "*", v, "++" | "--", ")", ")"] => *v,
        _ => return false,
    };
    !ident.is_empty()
        && ident
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && r.census.get(ident).is_none()
        && !boundaries::macro_geometry(r, n, None)
}
