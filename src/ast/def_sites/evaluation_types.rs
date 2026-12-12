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
            (matches!(
                w,
                "char" | "short" | "int" | "long" | "signed" | "unsigned" | "float" | "double"
            ) || w == "bool" && r.file.language == Language::Cpp)
                && r.census.get(w).is_none()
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

#[path = "evaluation_lookup_guards.rs"]
pub(super) mod guards;
#[path = "evaluation_lookup.rs"]
mod lookup;
use lookup::visible;

// S6 needs evidence that the declaration introduces a value. The grammar can
// hide a storage specifier inside the type (long typedef x). Check the whole
// specifier sequence, including anonymous tokens and comments between them.
fn value_specifier(r: &Request<'_, '_>, n: Node<'_>) -> bool {
    match n.kind() {
        "comment" => true,
        "sized_type_specifier"
        | "placeholder_type_specifier"
        | "type_qualifier"
        | "storage_class_specifier" => {
            n.child_count() > 0
                && n.children(&mut n.walk())
                    .all(|part| value_specifier(r, part))
        }
        "primitive_type" => {
            primitive(r, n) || r.file.node_text(&n) == "void" && r.census.get("void").is_none()
        }
        "short" | "long" | "signed" | "unsigned" | "auto" | "const" | "volatile" | "constexpr"
        | "constinit" | "static" | "extern" | "register" | "thread_local" => {
            r.file.node_text(&n) == n.kind() && r.census.get(n.kind()).is_none()
        }
        _ => false,
    }
}

// The first declarator must also establish where the specifiers end. In
// "int typedef (a), x" the apparent first declarator is a function named
// "typedef", and the apparent type of x is just "int".
fn value_declarator_start(r: &Request<'_, '_>, mut first: Node<'_>) -> bool {
    while matches!(first.kind(), "init_declarator" | "array_declarator") {
        let Some(inner) = first.child_by_field_name("declarator") else {
            return false;
        };
        first = inner;
    }
    if first.kind() == "identifier" {
        let name = r.file.node_text(&first);
        return name != "typedef" && r.census.get(name).is_none();
    }
    first
        .child(0)
        .is_some_and(|n| matches!(n.kind(), "(" | "*" | "&" | "&&"))
}

// Return the full declaration so S6 can certify a binder outside the function too.
pub(in crate::ast::def_sites) fn visible_value<'t>(
    request: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
) -> Option<Node<'t>> {
    let (ty, _) = visible(request, at, name, false)?;
    let decl = ty.parent()?;
    let first = decl.child_by_field_name("declarator")?;
    let valid = matches!(decl.kind(), "declaration" | "parameter_declaration")
        && !decl.has_error()
        && ty.end_byte() <= first.start_byte()
        && value_declarator_start(request, first)
        && decl
            .children(&mut decl.walk())
            .take_while(|child| *child != first)
            .all(|child| value_specifier(request, child));
    valid.then_some(decl)
}

fn tag_kind(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "struct_specifier" | "union_specifier" | "enum_specifier"
    )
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
        || stmt.child_count() > 64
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
            if err.child_count() > 64 {
                return None;
            }
            only(*err).filter(|id| id.byte_range() == err.byte_range())?
        }
        [expr, semi] if *expr == call && semi.kind() == ";" && semi.is_missing() => {
            let next = std::iter::successors(stmt.next_sibling(), |n| n.next_sibling())
                .take(64)
                .find(|n| n.kind() != "comment")?;
            if next.kind() != "expression_statement" || next.child_count() > 64 || next.has_error()
            {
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
                (p.kind() == "macro_type_specifier"
                    && p.parent().is_some_and(|decl| {
                        // A bare adjacent identifier cannot multiply, invoke or
                        // subscript the call result in an older C dialect.
                        decl.kind() == "declaration"
                            && decl.child_by_field_name("type") == Some(p)
                            && std::iter::successors(p.next_sibling(), |n| n.next_sibling())
                                .take(64)
                                .find(|n| n.kind() != "comment")
                                .is_some_and(|d| {
                                    d.kind() == "identifier"
                                        && decl.child_by_field_name("declarator") == Some(d)
                                        && r.census.get(r.file.node_text(&d)).is_none()
                                })
                            && !decl.has_error()
                    }))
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
    let descriptor = array_descriptor(n)?;
    let host = descriptor.parent()?;
    (host.kind() == "sizeof_expression" && host.child_by_field_name("type") == Some(descriptor))
        .then_some(host.id())
}

fn array_descriptor(n: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(n.parent(), |p| p.parent()).find(|p| {
        !matches!(
            p.kind(),
            "abstract_array_declarator"
                | "abstract_pointer_declarator"
                | "abstract_parenthesized_declarator"
        )
    })
}

// Decision 32 releases the dimensions evaluated by this particular operator.
pub(super) fn evaluated_bound_host(r: &Request<'_, '_>, array: Node<'_>) -> Option<usize> {
    let descriptor = array_descriptor(array)?;
    let host = descriptor.parent()?;
    if descriptor.kind() != "type_descriptor"
        || host.child_by_field_name("type") != Some(descriptor)
        || !matches!(host.kind(), "sizeof_expression" | "macro_type_specifier")
        || !operator(r, host)
        || host.has_error()
        || r.census.incomplete()
        || boundaries::macro_geometry(r, host, None)
    {
        return None;
    }
    // An inner pointer makes this dimension irrelevant to sizeof. GNU typeof
    // evaluates a variably modified type name, including a pointer to a VLA.
    let mut evaluated = false;
    let mut spine = descriptor.child_by_field_name("declarator");
    while let Some(d) = spine {
        match d.kind() {
            "abstract_array_declarator" => evaluated |= d == array,
            "abstract_pointer_declarator" => evaluated &= host.kind() != "sizeof_expression",
            "abstract_parenthesized_declarator" => {
                spine = Some(only(d)?);
                continue;
            }
            _ => return None,
        }
        spine = d.child_by_field_name("declarator");
    }
    evaluated.then_some(host.id())
}

// None means the spelling lacks operator authority. A retained operand of an
// admitted operator stays distinguishable in the observation ledger.
pub(super) fn proof(r: &Request<'_, '_>, n: Node<'_>, leaf: Node<'_>) -> Option<bool> {
    operator(r, n).then(|| suppress(r, n, leaf))
}

fn suppress(r: &Request<'_, '_>, n: Node<'_>, leaf: Node<'_>) -> bool {
    if n.has_error()
        || r.census.incomplete()
        || !guards::phase_clean(r.file, n.start_byte(), n.end_byte())
        || !guards::owner_phase_clean(r.file, n)
        || boundaries::macro_geometry(r, n, None)
    {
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
        || !guards::owner_phase_clean(r.file, n)
        || !n.child_by_field_name("type").is_some_and(|d| {
            d.child_by_field_name("type").is_some_and(|t| {
                t.kind() == "type_identifier" && r.file.node_text(&t) == "__typeof__"
            })
        })
    {
        return false;
    }
    let mut pending = vec![n];
    let mut leaves = Vec::new();
    let mut budget = 64;
    while let Some(part) = pending.pop() {
        if part.kind() == "comment" {
            continue;
        }
        if part.is_missing() || part.child_count() == 0 {
            if leaves.len() == 9 {
                return false;
            }
            leaves.push(part);
        } else {
            if part.child_count() > budget {
                return false;
            }
            budget -= part.child_count();
            pending.extend((0..part.child_count()).rev().filter_map(|i| part.child(i)));
        }
    }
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
