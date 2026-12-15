//! Additional S7 boundaries. Recovery can invent a clean inner method or
//! block and leave the damaged declarator several ancestors above it.
use super::*;

const HEADER: &str = "unproved-header";

fn declaration_scope(definition: Node<'_>) -> bool {
    for parent in std::iter::successors(definition.parent(), |p| p.parent()) {
        match parent.kind() {
            "template_declaration"
            | "preproc_if"
            | "preproc_ifdef"
            | "preproc_else"
            | "preproc_elif"
            | "preproc_elifdef"
            | "declaration_list"
            | "linkage_specification" => (),
            "translation_unit" | "namespace_definition" => return true,
            "field_declaration_list" => {
                return parent.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        "class_specifier" | "struct_specifier" | "union_specifier"
                    )
                })
            }
            _ => return false,
        }
    }
    false
}

fn header(definition: Node<'_>) -> Proof<()> {
    let body = definition.child_by_field_name("body").ok_or(HEADER)?;
    let decl = definition.child_by_field_name("declarator").ok_or(HEADER)?;
    if !declaration_scope(definition)
        || decl.end_byte() > body.start_byte()
        || !std::iter::successors(Some(decl), |n| cpp::declarator_child(*n))
            .any(|n| n.kind() == "function_declarator")
        || body.kind() != "compound_statement"
        || !body.child(0).is_some_and(|open| {
            open.kind() == "{"
                && !open.is_missing()
                && open.start_byte() == body.start_byte()
                && open.end_byte() > open.start_byte()
        })
    {
        return Err(HEADER);
    }
    // Include anonymous and zero-width siblings. A later unrelated error
    // in the body is outside the header. A default can itself host a method.
    for part in definition.children(&mut definition.walk()) {
        if part == body {
            return Ok(());
        }
        if part.has_error() || part.is_missing() || part.is_error() || part.byte_range().is_empty()
        {
            return Err(HEADER);
        }
    }
    Err(HEADER)
}

pub(super) fn check(r: &Request<'_, '_>, assign: Node<'_>) -> Proof<()> {
    let mut child = assign;
    while let Some(parent) = child.parent() {
        if parent.kind() == "function_definition" {
            header(parent)?;
        }
        // Follow the actual value edge, including the second and later
        // defaults of one field declaration. Leave S2 reference binding alone.
        if parent.child_by_field_name("declarator").is_some() {
            let mut cursor = parent.walk();
            if cursor
                .goto_first_child_for_byte(assign.start_byte())
                .is_some()
                && cursor.node() == child
                && matches!(cursor.field_name(), Some("value" | "default_value"))
            {
                let holder = if parent.kind() == "init_declarator" {
                    parent.parent().ok_or("protected-context")?
                } else {
                    parent
                };
                let ty = holder
                    .child_by_field_name("type")
                    .filter(|ty| {
                        !ty.has_error()
                            && !ty.byte_range().is_empty()
                            && ty.end_byte() <= child.start_byte()
                            && assign.end_byte() <= child.end_byte()
                    })
                    .ok_or("protected-context")?;
                macro_free(r, r.file.node_text(&ty), "protected-context")
                    .map_err(|_| "protected-context")?;
            }
        }
        child = parent;
    }
    Ok(())
}
