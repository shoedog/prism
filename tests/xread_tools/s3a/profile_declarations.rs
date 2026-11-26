//! Grammar facts for Java declarations and writes, independent of observed spans.
use prism::access_path::AccessPath;
use prism::ast::ParsedFile;
use serde_json::{json, Value};
use tree_sitter::Node;

pub(super) fn inventory(p: &ParsedFile, spelling_end: usize) -> (Vec<Value>, Vec<Value>) {
    let mut declarations = Vec::new();
    let mut writes = Vec::new();
    let mut stack = vec![p.tree.root_node()];
    while let Some(node) = stack.pop() {
        stack.extend(node.named_children(&mut node.walk()));
        let target = match node.kind() {
            "assignment_expression" => node.child_by_field_name("left"),
            "update_expression" => node
                .named_children(&mut node.walk())
                .find(|n| !n.is_extra()),
            _ => None,
        };
        if let Some(target) = target {
            if let Some(spelling) = storage_spelling(p, target) {
                writes.push(json!([
                    target.start_byte(),
                    target.end_byte(),
                    AccessPath::from_expr(&spelling).to_string()
                ]));
            }
        }
        if node.kind() != "variable_declarator" {
            continue;
        }
        let parent = node.parent().unwrap();
        let first = parent
            .named_children(&mut parent.walk())
            .find(|n| n.kind() == "variable_declarator");
        let damage = std::iter::successors(Some(node), |n| n.parent()).find(|n| {
            n.is_error()
                || (n.has_error()
                    && matches!(
                        n.kind(),
                        "local_variable_declaration"
                            | "field_declaration"
                            | "constant_declaration"
                            | "variable_declarator"
                    ))
        });
        let name = node.child_by_field_name("name").filter(|n| !n.is_missing());
        declarations.push(json!({
            "range":node.byte_range(), "first":first==Some(node), "parent":parent.kind(),
            "damage":damage.map(|n| [n.start_byte(),n.end_byte()]),
            "spelling_eligible":node.end_byte() <= spelling_end,
            "initialized":node.child_by_field_name("value").is_some(),
            "name_kind":name.map(|n| n.kind()),
            "name":name.map(|n| json!([n.start_byte(),n.end_byte(),p.node_text(&n)]))
        }));
    }
    (declarations, writes)
}

// Reconstruct the target spelling from syntax, omitting trivia and all index
// expressions before applying the public access-path normalization.
fn storage_spelling(p: &ParsedFile, node: Node<'_>) -> Option<String> {
    match node.kind() {
        "identifier" | "this" | "super" => Some(p.node_text(&node).to_owned()),
        "parenthesized_expression" => storage_spelling(
            p,
            node.named_children(&mut node.walk())
                .find(|n| !n.is_extra())?,
        ),
        "array_access" => Some(format!(
            "{}[]",
            storage_spelling(p, node.child_by_field_name("array")?)?
        )),
        "field_access" => {
            let field = node.child_by_field_name("field")?;
            let object = node.child_by_field_name("object")?;
            let mut spelling = storage_spelling(p, object)?;
            if node
                .named_children(&mut node.walk())
                .any(|n| n.kind() == "super" && n != object)
            {
                spelling.push_str(".super");
            }
            spelling.push('.');
            spelling.push_str(p.node_text(&field));
            Some(spelling)
        }
        _ => None,
    }
}
