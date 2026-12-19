//! Every `from M import N [as n]` of one Python file, with the source region where its name is visible.

use super::{FileImports, MemberImport, Visible};
use crate::ast::ParsedFile;
use tree_sitter::Node;

pub(super) fn file(parsed: &ParsedFile) -> FileImports {
    let mut out = FileImports::default();
    visit(parsed.tree.root_node(), parsed.source.as_bytes(), &mut out);
    out
}

fn visit(node: Node<'_>, src: &[u8], out: &mut FileImports) {
    if node.kind() == "import_from_statement" {
        record(node, src, out);
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        visit(child, src, out);
    }
}

fn record(node: Node<'_>, src: &[u8], out: &mut FileImports) {
    let Some(module) = node.child_by_field_name("module_name") else {
        return;
    };
    let module = text(&module, src);
    let scope = visibility(node);
    let mut cursor = node.walk();
    if node
        .named_children(&mut cursor)
        .any(|c| c.kind() == "wildcard_import")
    {
        out.star = true;
        if scope == Visible::Module {
            out.module_stars.push(module.clone());
        }
    }
    let mut cursor = node.walk();
    for name in node.children_by_field_name("name", &mut cursor) {
        let (member, local) = match name.kind() {
            "aliased_import" => {
                let (Some(member), Some(alias)) = (
                    name.child_by_field_name("name"),
                    name.child_by_field_name("alias"),
                ) else {
                    continue;
                };
                (text(&member, src), text(&alias, src))
            }
            _ => (text(&name, src), text(&name, src)),
        };
        out.members.push(MemberImport {
            module: module.clone(),
            member,
            local,
            scope: scope.clone(),
        });
    }
}

/// Python binds an import in the innermost function or class scope around it. A function's names
/// are visible in its whole body, nested functions included; a class body's names are not visible
/// inside the functions and lambdas nested in it.
fn visibility(node: Node<'_>) -> Visible {
    let mut up = node.parent();
    while let Some(n) = up {
        match n.kind() {
            "function_definition" => {
                if let Some(body) = n.child_by_field_name("body") {
                    return Visible::Region {
                        start: body.start_byte(),
                        end: body.end_byte(),
                        holes: Vec::new(),
                    };
                }
            }
            "class_definition" => {
                if let Some(body) = n.child_by_field_name("body") {
                    let mut holes = Vec::new();
                    nested_bodies(body, &mut holes);
                    return Visible::Region {
                        start: body.start_byte(),
                        end: body.end_byte(),
                        holes,
                    };
                }
            }
            _ => {}
        }
        up = n.parent();
    }
    Visible::Module
}

fn nested_bodies(node: Node<'_>, out: &mut Vec<(usize, usize)>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if matches!(child.kind(), "function_definition" | "lambda") {
            if let Some(body) = child.child_by_field_name("body") {
                out.push((body.start_byte(), body.end_byte()));
                continue;
            }
        }
        nested_bodies(child, out);
    }
}

fn text(n: &Node<'_>, src: &[u8]) -> String {
    n.utf8_text(src).unwrap_or_default().to_string()
}
