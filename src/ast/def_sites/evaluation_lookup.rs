//! Search backwards from the use, including earlier declarators of its own
//! declaration. A barrier ends this lookup; a completed block owns its locals.
use super::*;

type Binding<'t> = (Node<'t>, Node<'t>);
type Search<'t> = Result<Option<Binding<'t>>, ()>;
const MAX_CANDIDATE_BYTES: usize = 16_384;

// Walk the children of these known grammar carriers. Binding, tag, recovery
// and lexical-scope edges receive the additional checks below. A new wrapper
// cannot silently become a transparent route to an outer declaration.
fn searchable(kind: &str) -> bool {
    matches!(
        kind,
        "translation_unit"
            | "compound_statement"
            | "declaration"
            | "function_definition"
            | "function_declarator"
            | "parameter_declaration"
            | "parameter_list"
            | "expression_statement"
            | "return_statement"
            | "labeled_statement"
            | "case_statement"
            | "if_statement"
            | "else_clause"
            | "while_statement"
            | "do_statement"
            | "for_statement"
            | "switch_statement"
            | "break_statement"
            | "continue_statement"
            | "goto_statement"
            | "init_declarator"
            | "array_declarator"
            | "pointer_declarator"
            | "reference_declarator"
            | "parenthesized_declarator"
            | "abstract_array_declarator"
            | "abstract_pointer_declarator"
            | "abstract_parenthesized_declarator"
            | "abstract_function_declarator"
            | "struct_specifier"
            | "class_specifier"
            | "union_specifier"
            | "enum_specifier"
            | "enumerator_list"
            | "enumerator"
            | "field_declaration_list"
            | "field_declaration"
            | "type_definition"
            | "type_descriptor"
            | "type_qualifier"
            | "storage_class_specifier"
            | "sized_type_specifier"
            | "primitive_type"
            | "placeholder_type_specifier"
            | "macro_type_specifier"
            | "sizeof_expression"
            | "alignof_expression"
            | "argument_list"
            | "parenthesized_expression"
            | "assignment_expression"
            | "call_expression"
            | "cast_expression"
            | "binary_expression"
            | "comma_expression"
            | "pointer_expression"
            | "conditional_expression"
            | "field_expression"
            | "unary_expression"
            | "update_expression"
            | "subscript_expression"
            | "subscript_argument_list"
            | "initializer_list"
            | "initializer_pair"
            | "compound_literal_expression"
            | "null"
            | "string_literal"
            | "char_literal"
    )
}

#[derive(Clone, Copy)]
enum Reach {
    Block,
    Lambda,
}

struct Lookup<'a, 'f, 't> {
    r: &'a Request<'f, 't>,
    name: &'a str,
    tag: bool,
    left: usize,
    stop: &'static str,
}

impl Lookup<'_, '_, '_> {
    fn spend(&mut self) -> Result<(), ()> {
        self.left = self.left.checked_sub(1).ok_or_else(|| self.budget())?;
        Ok(())
    }

    fn budget(&mut self) {
        self.stop = "direct-init-unproved:budget";
    }

    // ns::T(o), v = typeid(o++); can declare o even when parsed as a call.
    // Admit a simple callee only in the value of a clean declaration, where
    // the call and any enclosing binary operators are expressions.
    fn initializer_callee(&mut self, n: Node<'_>) -> Result<bool, ()> {
        if n.kind() != "qualified_identifier"
            || n.end_byte() - n.start_byte() > MAX_CANDIDATE_BYTES
            || n.child_count() != 3
            || !n
                .child(0)
                .is_some_and(|c| c.kind() == "namespace_identifier")
            || !n.child(1).is_some_and(|c| c.kind() == "::")
            || !n.child(2).is_some_and(|c| c.kind() == "identifier")
        {
            return Ok(false);
        }
        let Some(mut expr) = n.parent().filter(|p| {
            p.kind() == "call_expression" && p.child_by_field_name("function") == Some(n)
        }) else {
            return Ok(false);
        };
        for _ in 0..64 {
            self.spend()?;
            let parent = expr.parent().ok_or(())?;
            if parent.kind() != "binary_expression" {
                return Ok(parent.kind() == "init_declarator"
                    && parent.child_by_field_name("value") == Some(expr)
                    && parent
                        .parent()
                        .is_some_and(|d| d.kind() == "declaration" && !d.has_error()));
            }
            expr = parent;
        }
        Ok(false)
    }

    fn mentions(&mut self, n: Node<'_>) -> Result<bool, ()> {
        if n.end_byte() - n.start_byte() > MAX_CANDIDATE_BYTES {
            return Err(self.budget());
        }
        Ok(self
            .r
            .file
            .node_text(&n)
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
            .any(|s| s == self.name))
    }

    fn scan<'t>(&mut self, n: Node<'t>, depth: usize) -> Search<'t> {
        self.spend()?;
        if depth > 64 {
            return Err(self.budget());
        }
        let k = n.kind();
        if k == "compound_statement" {
            return if n
                .child(n.child_count().saturating_sub(1))
                .is_some_and(|end| end.kind() == "}" && !end.is_missing())
            {
                Ok(None)
            } else {
                Err(())
            };
        }
        if k == "field_declaration_list"
            && guards::member_scope(n, self.r.file.language == Language::Cpp)?
        {
            return Ok(None);
        }
        if matches!(k, "comment" | "string_literal" | "char_literal") {
            return Ok(None);
        }
        if k.starts_with("preproc_")
            || n.is_error()
            || n.is_missing()
            || k == "using_declaration"
            || n.child_count() > 0 && !searchable(k) && !self.initializer_callee(n)?
        {
            return Err(());
        }
        let file = self.r.file;
        if k.ends_with("identifier") {
            let text = file.node_text(&n);
            if !text.is_ascii() || text.contains('\\') {
                return Err(());
            }
        }
        if k == "alignof_expression" && recovered_alignof(self.r, n) {
            return Ok(None); // the closed postfix grammar introduces no name
        }
        if k == "expression_statement" {
            if let Some(call) = n.child(0).filter(|c| c.kind() == "call_expression") {
                if let Some(id) = recovered_typeof_declarator(call).filter(|_| {
                    call.child_by_field_name("function").is_some_and(|f| {
                        matches!(
                            file.node_text(&f),
                            "__typeof__" | "typeof" | "typeof_unqual"
                        )
                    })
                }) {
                    let spelling = file.node_text(&id);
                    if !spelling.is_ascii()
                        || spelling.contains('\\')
                        || spelling == self.name
                        || self.r.census.get(spelling).is_some()
                    {
                        return Err(());
                    }
                    return self.scan(call, depth + 1);
                }
            }
            if !self.tag
                && declaration_shaped(n)
                && self.mentions(n)?
                && self.visible_token(n, n.end_byte(), depth)?
            {
                return Err(());
            }
        }
        if (k.ends_with("_declaration")
            && !matches!(k, "parameter_declaration" | "field_declaration")
            || matches!(
                k,
                "type_definition"
                    | "enumerator"
                    | "namespace_definition"
                    | "namespace_alias_definition"
            ))
            && self.mentions(n)?
        {
            return Err(());
        }
        if tag_kind(n) || k == "class_specifier" {
            if self.tag
                && n.child_by_field_name("name")
                    .is_some_and(|id| file.node_text(&id) == self.name)
            {
                let parent = n.parent().ok_or(())?;
                let bare = matches!(
                    parent.kind(),
                    "translation_unit" | "compound_statement" | "field_declaration_list"
                );
                if bare || n.child_by_field_name("body").is_some() {
                    let direct = matches!(parent.kind(), "translation_unit" | "compound_statement")
                        || matches!(parent.kind(), "declaration" | "parameter_declaration")
                            && parent.parent().is_some_and(|scope| {
                                matches!(
                                    scope.kind(),
                                    "translation_unit" | "compound_statement" | "parameter_list"
                                )
                            });
                    if !direct || n.has_error() {
                        return Err(());
                    }
                    return Ok(Some((n, n)));
                }
            }
        }
        // A prototype's parameter scope and an earlier function body are
        // complete. A return type can still introduce a tag in the outer scope.
        if k == "parameter_list" {
            return if guards::prototype(n) {
                Ok(None)
            } else {
                Err(())
            };
        }
        let parent = n.parent().ok_or(())?;
        let declarator = match parent.kind() {
            "declaration" | "parameter_declaration" => {
                k == "identifier" || k.ends_with("_declarator")
            }
            "init_declarator" | "function_definition" => {
                parent.child_by_field_name("declarator") == Some(n)
            }
            _ => false,
        };
        if !self.tag && declarator && k != "init_declarator" {
            if let Some(found) = self.binding(n, parent)? {
                return Ok(Some(found));
            }
        }
        let mut c = n.child(n.child_count().saturating_sub(1));
        while let Some(part) = c {
            if let Some(found) = self.scan(part, depth + 1)? {
                return Ok(Some(found));
            }
            c = part.prev_sibling();
        }
        Ok(None)
    }

    fn visible_token(&mut self, n: Node<'_>, end: usize, depth: usize) -> Result<bool, ()> {
        self.spend()?;
        if depth > 64 {
            return Err(self.budget());
        }
        if n.start_byte() >= end
            || matches!(
                n.kind(),
                "compound_statement" | "comment" | "string_literal" | "char_literal"
            )
        {
            return Ok(false);
        }
        if n.child_count() == 0 {
            return Ok(self.r.file.node_text(&n) == self.name);
        }
        for child in n.children(&mut n.walk()) {
            if child.start_byte() >= end {
                break;
            }
            if self.visible_token(child, end, depth + 1)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn binding<'t>(&mut self, spine: Node<'t>, parent: Node<'t>) -> Search<'t> {
        if spine.descendant_count() > 256 {
            return Err(self.budget());
        }
        if !self.mentions(spine)? {
            return Ok(None);
        }
        let (id, _) = declarations::binding(spine).ok_or(())?;
        if self.r.file.node_text(&id) != self.name {
            return Ok(None);
        }
        let decl = if parent.kind() == "init_declarator" {
            parent.parent().ok_or(())?
        } else {
            parent
        };
        if decl.has_error() && !self.clean_prefix(decl, spine.end_byte(), 0)? {
            return Err(());
        }
        if !decl.parent().is_some_and(|container| {
            matches!(
                container.kind(),
                "compound_statement" | "translation_unit" | "parameter_list"
            )
        }) {
            return Err(());
        }
        Ok(Some((decl.child_by_field_name("type").ok_or(())?, spine)))
    }

    fn clean_prefix(&mut self, n: Node<'_>, end: usize, depth: usize) -> Result<bool, ()> {
        self.spend()?;
        if depth > 64 {
            return Err(self.budget());
        }
        if n.start_byte() >= end || !n.has_error() {
            return Ok(true);
        }
        if n.end_byte() <= end || n.is_error() {
            return Ok(false);
        }
        let mut c = n.child(0);
        while let Some(part) = c {
            if part.start_byte() >= end {
                break;
            }
            if !self.clean_prefix(part, end, depth + 1)? {
                return Ok(false);
            }
            c = part.next_sibling();
        }
        Ok(true)
    }

    fn parameters<'t>(&mut self, f: Node<'t>) -> Search<'t> {
        if f.kind() != "function_declarator" {
            return Err(());
        }
        let params = f.child_by_field_name("parameters").ok_or(())?;
        let mut suffix = f.child(f.child_count().checked_sub(1).ok_or(())?);
        while let Some(part) = suffix {
            if part == params {
                break;
            }
            if let Some(found) = self.scan(part, 0)? {
                return Ok(Some(found));
            }
            suffix = part.prev_sibling();
        }
        let mut p = params.child(params.child_count().saturating_sub(1));
        while let Some(part) = p {
            self.spend()?;
            if part.is_missing() || part.is_error() {
                return Err(());
            }
            match part.kind() {
                "(" | ")" | "," | "comment" => (),
                "parameter_declaration" => {
                    if let Some(found) = self.scan(part, 0)? {
                        return Ok(Some(found));
                    }
                }
                _ => return Err(()),
            }
            p = part.prev_sibling();
        }
        if !f
            .child_by_field_name("declarator")
            .is_some_and(|id| id.kind() == "identifier")
        {
            if f.child_by_field_name("declarator")
                .is_some_and(|id| matches!(id.kind(), "field_identifier" | "qualified_identifier"))
            {
                self.stop = "direct-init-unproved:class";
            }
            return Err(());
        }
        for first in [params.prev_sibling(), f.prev_sibling()] {
            let mut before = first;
            while let Some(part) = before {
                if let Some(found) = self.scan(part, 0)? {
                    return Ok(Some(found));
                }
                before = part.prev_sibling();
            }
        }
        Ok(None)
    }
}

fn declaration_shaped(stmt: Node<'_>) -> bool {
    // Default to ambiguous: typedef-led declarators may be wrapped in calls,
    // assignments, comma expressions, subscripts or grammar recovery.
    if stmt.has_error() || stmt.child_count() > 64 {
        return true;
    }
    let Some(expr) = stmt
        .named_children(&mut stmt.walk())
        .find(|c| c.kind() != "comment")
    else {
        return false;
    };
    match expr.kind() {
        "identifier" | "update_expression" => false,
        "call_expression"
            if expr
                .child_by_field_name("function")
                .is_some_and(|f| f.kind() == "identifier") =>
        {
            expr.child_by_field_name("arguments").is_none_or(|args| {
                args.child_count() > 64
                    || args
                        .named_children(&mut args.walk())
                        .filter(|c| c.kind() != "comment")
                        .take(2)
                        .count()
                        == 1
            })
        }
        "assignment_expression" => !expr
            .child_by_field_name("left")
            .is_some_and(|lhs| lhs.kind() == "identifier"),
        _ => true,
    }
}

fn statement_spine(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "comma_expression" | "assignment_expression" | "binary_expression"
    )
}

// Return the full declaration so S6 can certify a binder outside the function too.
pub(in crate::ast::def_sites) fn visible_value<'t>(
    request: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
) -> Result<Node<'t>, &'static str> {
    let (ty, _) = search(request, at, name, false, Reach::Lambda)?;
    let reason = "direct-init-unproved:binder-type";
    let decl = ty.parent().ok_or(reason)?;
    let first = decl.child_by_field_name("declarator").ok_or(reason)?;
    let valid = matches!(decl.kind(), "declaration" | "parameter_declaration")
        && !decl.has_error()
        && ty.end_byte() <= first.start_byte()
        && value_declarator_start(request, first)
        && decl
            .children(&mut decl.walk())
            .take_while(|child| *child != first)
            .all(|child| value_specifier(request, child));
    valid.then_some(decl).ok_or(reason)
}

// A returned function's prototype can name an unrelated parameter. Only
// accept the defining function's direct, name-bearing parameter list.
fn defining_parameter(decl: Node<'_>, at: Node<'_>) -> bool {
    let Some(d) = std::iter::successors(at.parent(), |n| n.parent())
        .find(|n| n.kind() == "function_definition")
        .and_then(|f| f.child_by_field_name("declarator"))
    else {
        return false;
    };
    d.kind() == "function_declarator"
        && d.child_by_field_name("parameters") == decl.parent()
        && d.child_by_field_name("declarator").is_some_and(|name| {
            matches!(
                name.kind(),
                "identifier" | "field_identifier" | "qualified_identifier"
            )
        })
}

// S7 needs the declared type and the full declaration inside the certified
// interval. Keep S4b's block reach even for an empty lambda header.
pub(in crate::ast::def_sites) fn scalar_binder<'t>(
    request: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
) -> Result<Node<'t>, &'static str> {
    let (ty, spine) = search(request, at, name, false, Reach::Block)?;
    let reason = "binder-type";
    let decl = ty.parent().ok_or(reason)?;
    let first = decl.child_by_field_name("declarator").ok_or(reason)?;
    let valid = (decl.kind() == "declaration"
        || decl.kind() == "parameter_declaration" && defining_parameter(decl, at))
        && !decl.has_error()
        && ty.end_byte() <= first.start_byte()
        && value_declarator_start(request, first)
        && decl
            .children(&mut decl.walk())
            .take_while(|child| *child != first)
            .all(|child| value_specifier(request, child))
        && primitive(request, ty)
        && std::iter::successors(Some(spine), |d| cpp::declarator_child(*d))
            .filter(|d| d.kind() == "pointer_declarator")
            .all(|d| {
                d.named_children(&mut d.walk()).all(|child| {
                    Some(child) == d.child_by_field_name("declarator")
                        || child.kind() == "comment"
                        || child.kind() == "type_qualifier" && value_specifier(request, child)
                })
            })
        && matches!(
            declared(spine, Type::Scalar, name, request),
            Some(Type::Scalar | Type::Pointer(_))
        );
    valid.then_some(decl).ok_or(reason)
}

// Evaluation callers can only request the original block-bounded lookup.
pub(in crate::ast::def_sites::evaluation) fn visible<'t>(
    r: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
    tag: bool,
) -> Option<Binding<'t>> {
    search(r, at, name, tag, Reach::Block).ok()
}

fn search<'t>(
    r: &Request<'_, '_>,
    at: Node<'t>,
    name: &str,
    tag: bool,
    reach: Reach,
) -> Result<Binding<'t>, &'static str> {
    let mut search = Lookup {
        r,
        name,
        tag,
        left: 2048,
        stop: "direct-init-unproved:other",
    };
    if !name.is_ascii() || name.contains('\\') {
        return Err(search.stop);
    }
    ascend(&mut search, at, reach).ok_or(search.stop)
}

fn ascend<'t>(search: &mut Lookup<'_, '_, '_>, at: Node<'t>, reach: Reach) -> Option<Binding<'t>> {
    let r = search.r;
    // A raw spelling prefilter may have skipped the true binder. Validate the
    // entire search interval before returning *any* candidate, including tags.
    let checked = |found: Binding<'t>| {
        let (ty, spine) = found;
        let first = if ty == spine { ty } else { ty.parent()? };
        guards::binding_clean(
            r.file,
            first.start_byte(),
            at.end_byte().max(spine.end_byte()).max(ty.end_byte()),
        )
        .then_some(found)
    };
    let mut child = at;
    while let Some(scope) = child.parent() {
        search.spend().ok()?;
        // Check the whole statement before searching earlier operands of its
        // comma/assignment/binary spine. Look ahead once per contiguous spine.
        if child == at || !statement_spine(child) {
            let mut stmt = scope;
            while statement_spine(stmt) {
                search.spend().ok()?;
                stmt = stmt.parent()?;
            }
            if stmt.kind() == "expression_statement"
                && declaration_shaped(stmt)
                && search.visible_token(stmt, at.start_byte(), 0).ok()?
            {
                return None;
            }
        }
        match scope.kind() {
            "lambda_expression"
                if matches!(reach, Reach::Lambda) && guards::plain_lambda(scope, child) =>
            {
                // Skip the checked, declaration-free header and ascend from the lambda.
            }
            "lambda_expression" => {
                search.stop = "direct-init-unproved:lambda-header";
                return None;
            }
            "field_declaration_list" => {
                search.stop = "direct-init-unproved:class";
                return None;
            }
            "for_statement" | "if_statement" | "while_statement" | "switch_statement"
            | "catch_clause" | "for_range_loop" => {
                search.stop = "direct-init-unproved:statement-header";
                return None;
            }
            "function_declarator"
            | "parameter_list"
            | "parameter_declaration"
            | "optional_parameter_declaration"
            | "variadic_parameter_declaration"
            | "template_declaration"
            | "namespace_definition"
            | "labeled_statement"
            | "ERROR" => return None,
            k if !searchable(k) => return None,
            "function_definition" => {
                let f = scope.child_by_field_name("declarator")?;
                if scope.child_by_field_name("body") != Some(child) {
                    return None;
                }
                let mut prev = child.prev_named_sibling();
                while let Some(p) = prev {
                    search.spend().ok()?;
                    if p == f {
                        break;
                    }
                    if p.kind() != "comment" {
                        return None;
                    } // K&R declaration list
                    prev = p.prev_named_sibling();
                }
                if let Some(found) = search.parameters(f).ok()? {
                    return checked(found);
                }
            }
            _ => {
                let mut prior = child.prev_sibling();
                while let Some(n) = prior {
                    if let Some(found) = search.scan(n, 0).ok()? {
                        return checked(found);
                    }
                    prior = n.prev_sibling();
                }
            }
        }
        child = scope;
    }
    None
}
