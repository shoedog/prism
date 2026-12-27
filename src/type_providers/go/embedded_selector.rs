//! Read the implicit field name of a Go embed from its type syntax.

use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `Listener`, `*Listener`, `pkg.Listener` and `*pkg.Listener[T]` all select as `Listener`.
pub(super) fn name<'a>(parsed: &'a ParsedFile, mut ty: Node<'_>) -> Option<&'a str> {
    loop {
        ty = match ty.kind() {
            "type_identifier" => {
                let name = parsed.node_text(&ty);
                return (!name.is_empty()).then_some(name);
            }
            "qualified_type" => ty.child_by_field_name("name")?,
            "generic_type" => ty.child_by_field_name("type")?,
            // `*T` keeps its `*` outside the type; `**T`, `[]T` and errors are no embed.
            _ => return None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::super::GoTypeProvider;
    use crate::ast::ParsedFile;
    use crate::languages::Language;
    use tree_sitter::Node;

    fn struct_type(node: Node<'_>) -> Option<Node<'_>> {
        if node.kind() == "struct_type" {
            return Some(node);
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        children.into_iter().find_map(struct_type)
    }

    /// The names of the embeds, and how many entries have no readable name.
    fn embeds(body: &str) -> (Vec<String>, usize) {
        let source = format!("package p\n\ntype S struct {{\n{body}\n}}\n");
        let parsed = ParsedFile::parse("p.go", &source, Language::Go).unwrap();
        let node = struct_type(parsed.tree.root_node()).unwrap();
        let (_, embedded, unread) = GoTypeProvider::extract_struct_fields(&node, &parsed);
        let names = embedded.into_iter().map(|embed| embed.name).collect();
        (names, unread.len())
    }

    #[test]
    fn the_name_is_the_last_part_of_the_type() {
        for (body, name) in [
            ("Base", "Base"),
            ("*q.Base", "Base"),
            ("Gen /* [ */ [int]", "Gen"),
            ("* /* c */ q./* a.b */Gen[int]", "Gen"),
        ] {
            assert_eq!(embeds(body), (vec![name.to_string()], 0), "{body}");
        }
    }

    /// Not Go, or not yet: the struct counts as not read completely.
    #[test]
    fn an_entry_without_a_readable_name_is_recorded() {
        for body in ["*", "Base\n~Gen[int]", "Base\n*", "Base\n?"] {
            assert_eq!(embeds(body).1, 1, "{body}");
        }
    }
}
