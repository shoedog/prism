//! Grammar facts for each declarator, independent of the observed gains.
use prism::ast::ParsedFile;
use serde_json::{json, Value};

pub(super) fn declarations(p: &ParsedFile, spelling_end: usize) -> Vec<Value> {
    let mut declarations = Vec::new();
    let mut stack = vec![p.tree.root_node()];
    while let Some(node) = stack.pop() {
        stack.extend(node.named_children(&mut node.walk()));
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
    declarations
}
