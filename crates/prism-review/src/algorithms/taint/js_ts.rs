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

/// Blank comments and tagged-template type arguments while preserving byte offsets
/// and line breaks. Leave literal text and runtime substitutions visible.
fn node_text_without_comments_or_tag_types<'s>(node: &Node<'_>, source: &'s str) -> Cow<'s, str> {
    let original = node.utf8_text(source.as_bytes()).unwrap_or_default();
    let mut masked = None;
    let mut cursor = node.walk();
    loop {
        let child = cursor.node();
        let tag_types = child.kind() == "type_arguments"
            && child.parent().is_some_and(|call| {
                call.kind() == "call_expression"
                    && call
                        .child_by_field_name("arguments")
                        .is_some_and(|args| args.kind() == "template_string")
            });
        if Language::is_comment_node(child.kind()) || tag_types {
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
        exec_sql, node_text_without_comments_or_tag_types, sinks::collect_nodes_of_kind,
        source_access,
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
            let text = node_text_without_comments_or_tag_types(&parsed.tree.root_node(), source);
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
    fn prisma_tagged_template_checks_runtime_template_only() {
        for (method, result_type, safe_method) in [
            ("$queryRaw", "User[]", true),
            ("$executeRaw", "number", true),
            ("$queryRawUnsafe", "User[]", false),
            ("$executeRawUnsafe", "number", false),
        ] {
            for (template, safe_template) in [
                ("`SELECT ${value}`", true),
                ("`SELECT ${tag<Prisma.raw>`value`}`", true),
                ("`SELECT ${Prisma.raw(value)}`", false),
                ("(Prisma.sql`SELECT ${value}`)", true),
                ("(Prisma.sql<Prisma.raw>`SELECT ${value}`)", true),
                ("(Prisma.sql`SELECT ${Prisma.raw(value)}`)", false),
                ("(Prisma.raw(value))", false),
            ] {
                for types in [
                    String::new(),
                    format!("<{result_type}>"),
                    format!("<{result_type} & Prisma.raw>"),
                ] {
                    // An ordinary call keeps its type arguments in the text, as before.
                    if types.contains("Prisma.raw") && template.starts_with('(') {
                        continue;
                    }
                    let source = format!("prisma.{method}{types}{template}");
                    let parsed =
                        ParsedFile::parse("test.ts", &source, Language::TypeScript).unwrap();
                    let root = parsed.tree.root_node();
                    assert!(!root.has_error(), "{source}: {}", root.to_sexp());
                    let call = root.named_child(0).unwrap().named_child(0).unwrap();
                    assert_eq!(call.kind(), "call_expression", "{source}");
                    assert_eq!(
                        exec_sql::js_ts_prisma_tagged_template_is_safe(&parsed, &call),
                        safe_method && safe_template,
                        "{source}"
                    );
                }
            }
        }
    }

    #[test]
    fn tagged_type_arguments_do_not_supply_sink_semantic_keywords() {
        use super::sink_tables::{JS_CWE78_SINKS, JS_CWE89_SINKS};
        use prism::frameworks::CallSite;

        for (method, table, types, template, accepted) in [
            (
                "spawn",
                JS_CWE78_SINKS,
                "<{ shell: true }>",
                "`value`",
                false,
            ),
            ("spawn", JS_CWE78_SINKS, "<T>", "`shell true`", true),
            ("query", JS_CWE89_SINKS, "<{ bind: T }>", "`value`", true),
            ("query", JS_CWE89_SINKS, "<T>", "`bind value`", false),
        ] {
            let check = table
                .iter()
                .find(|pattern| pattern.call_path == method)
                .and_then(|pattern| pattern.semantic_check)
                .unwrap();
            for types in ["", types] {
                let source = format!("{method}{types}{template}");
                let parsed = ParsedFile::parse("test.ts", &source, Language::TypeScript).unwrap();
                let root = parsed.tree.root_node();
                assert!(!root.has_error(), "{source}: {}", root.to_sexp());
                let call_node = root.named_child(0).unwrap().named_child(0).unwrap();
                assert_eq!(call_node.kind(), "call_expression", "{source}");
                assert_eq!(
                    check(&CallSite {
                        call_node,
                        source: &source
                    }),
                    accepted,
                    "{source}"
                );
            }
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
