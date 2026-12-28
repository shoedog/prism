//! JavaScript/TypeScript taint sources, sinks and sanitizers.

use prism::languages::Language;
use std::borrow::Cow;
use tree_sitter::Node;

pub(super) mod alias_edges;
pub(super) mod bindings;
pub(super) mod exec_sql;
pub(super) mod framework_params;
pub(super) mod guards;
pub(super) mod imports_ssrf;
pub(super) mod request_aliases;
pub(super) mod request_targets;
pub(super) mod sanitizers;
pub(super) mod sink_index;
pub(super) mod sink_tables;
pub(super) mod sinks;
pub(super) mod source_access;
pub(super) mod source_ranges;

/// Blank comment bytes while preserving line breaks and byte offsets. The tree
/// distinguishes comments inside template substitutions from literal text.
fn node_text_without_comments<'s>(node: &Node<'_>, source: &'s str) -> Cow<'s, str> {
    let original = node.utf8_text(source.as_bytes()).unwrap_or_default();
    let mut masked = None;
    let mut cursor = node.walk();
    loop {
        let child = cursor.node();
        if Language::is_comment_node(child.kind()) {
            let bytes = masked.get_or_insert_with(|| original.as_bytes().to_vec());
            let start = child.start_byte() - node.start_byte();
            let end = child.end_byte() - node.start_byte();
            for byte in &mut bytes[start..end] {
                if !matches!(*byte, b'\r' | b'\n') {
                    *byte = b' ';
                }
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return match masked {
                    Some(bytes) => {
                        Cow::Owned(String::from_utf8(bytes).expect("valid masked source"))
                    }
                    None => Cow::Borrowed(original),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        exec_sql, node_text_without_comments, sinks::collect_nodes_of_kind, source_access,
    };
    use prism::ast::ParsedFile;
    use prism::languages::Language;
    use std::borrow::Cow;

    #[test]
    fn comment_round2_mask_preserves_literals_and_line_breaks() {
        for (source, expected, borrowed) in [
            (
                r#"f("/* string */", `/* template */ ${ value}`)"#,
                r#"f("/* string */", `/* template */ ${ value}`)"#,
                true,
            ),
            (
                "f(\"/* string */\", `/* template */ ${/* é\r\nc */ value}`)",
                "f(\"/* string */\", `/* template */ ${     \r\n     value}`)",
                false,
            ),
        ] {
            let parsed = ParsedFile::parse("test.ts", source, Language::TypeScript).unwrap();
            assert!(!parsed.tree.root_node().has_error(), "{source}");
            let text = node_text_without_comments(&parsed.tree.root_node(), source);
            assert_eq!(text, expected);
            assert_eq!(matches!(text, Cow::Borrowed(_)), borrowed);
        }
    }

    #[test]
    fn comment_round2_prisma_raw_gate() {
        for comment in ["", "/* Prisma.raw */"] {
            let source = format!("prisma.$queryRaw`SELECT ${{{comment} value}}`");
            let parsed = ParsedFile::parse("test.ts", &source, Language::TypeScript).unwrap();
            let call = parsed
                .tree
                .root_node()
                .named_child(0)
                .unwrap()
                .named_child(0)
                .unwrap();
            assert!(
                exec_sql::js_ts_prisma_tagged_template_is_safe(&parsed, &call),
                "{source}"
            );
        }
    }

    #[test]
    fn comment_round2_computed_property_key() {
        for comment in ["", "/* reason */"] {
            let source = format!("const {{ [{comment} 'body']: data }} = req;");
            let parsed = ParsedFile::parse("test.ts", &source, Language::TypeScript).unwrap();
            let mut keys = Vec::new();
            collect_nodes_of_kind(parsed.tree.root_node(), "computed_property_name", &mut keys);
            assert_eq!(keys.len(), 1, "{source}");
            assert_eq!(
                source_access::js_ts_normalized_property_key(&parsed, &keys[0]).as_deref(),
                Some("body"),
                "{source}"
            );
        }
    }
}
