use super::{
    js_order::{without_rule, FileFacts},
    Producer,
};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{FlowEdge, VarAccessKind, VarLocation};
use crate::languages::Language;
use serde::Deserialize;
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Deserialize)]
struct Row {
    name: String,
    syntax: String,
    source: String,
    pair: Option<(String, usize, usize, bool)>,
}

fn span(source: &str, name: &str, line: usize) -> (usize, usize) {
    let mut offset = 0;
    let text = source
        .split_inclusive('\n')
        .take(line)
        .reduce(|prev, next| {
            offset += prev.len();
            next
        })
        .unwrap();
    let word = |ch: char| ch.is_alphanumeric() || matches!(ch, '$' | '_');
    let (relative, _) = text
        .match_indices(name)
        .find(|&(start, _)| {
            !text[..start].chars().next_back().is_some_and(word)
                && !text[start + name.len()..].chars().next().is_some_and(word)
        })
        .unwrap_or_else(|| panic!("missing {name} on {line}: {text}"));
    (offset + relative, offset + relative + name.len())
}

fn check_pair(parsed: &ParsedFile, file: &str, name: &str, def: usize, read: usize, drop: bool) {
    check_pair_with_extra(parsed, file, name, def, read, drop, None);
}

fn check_pair_with_extra(
    parsed: &ParsedFile,
    file: &str,
    name: &str,
    def: usize,
    read: usize,
    drop: bool,
    extra: Option<&str>,
) {
    let root = parsed.tree.root_node();
    let (start_byte, end_byte) = span(&parsed.source, name, def);
    let owners: Vec<_> = std::iter::successors(
        root.descendant_for_byte_range(start_byte, end_byte),
        Node::parent,
    )
    .filter(|n| {
        parsed
            .language
            .callable_boundary_node_types()
            .contains(&n.kind())
    })
    .collect();
    for owner in if owners.is_empty() {
        vec![root]
    } else {
        owners
    } {
        let path = AccessPath::simple(name);
        let from = VarLocation {
            file: file.to_owned(),
            path: path.clone(),
            function: "test owner".into(),
            function_start_line: owner.start_position().row + 1,
            line: def,
            kind: VarAccessKind::Def,
            start_byte,
            end_byte,
        };
        let to = VarLocation {
            line: read,
            start_byte: parsed.line_start_byte(read),
            end_byte: parsed.line_start_byte(read),
            kind: VarAccessKind::Use,
            ..from.clone()
        };
        let edge = FlowEdge {
            from: from.clone(),
            to: to.clone(),
        };
        let mut stores = vec![from.clone()];
        if let Some(extra) = extra {
            let (start_byte, end_byte) = span(&parsed.source, extra, def);
            stores.push(VarLocation {
                start_byte,
                end_byte,
                ..from.clone()
            });
        }
        let defs = BTreeMap::from([(
            (
                file.to_owned(),
                from.function.clone(),
                from.function_start_line,
                path,
            ),
            stores,
        )]);
        for label in [
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
            FlowConfidence::Exact,
            FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: 1 }),
            FlowConfidence::NameOnly(FlowDoubt::SameLine),
            FlowConfidence::NameOnly(FlowDoubt::AliasUnstable),
        ] {
            let mut edges = vec![edge.clone()];
            let mut labels = BTreeMap::from([((from.clone(), to.clone()), label)]);
            let removed =
                FileFacts::default().prune(parsed, owner, &mut edges, 0, &defs, &mut labels);
            let expected =
                usize::from(drop && label == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete));
            assert_eq!(
                (removed, edges.len(), labels.len()),
                (expected, 1 - expected, 1 - expected),
                "{file} {def}->{read}, owner at {}, {label:?}",
                owner.start_position().row + 1,
            );
        }
        if drop {
            // A coalesced copy with a nonempty span on the newline cannot
            // identify the name. Its veto must also keep the anchored copy.
            let mut off_name = edge.clone();
            let end = parsed.line_start_byte(read + 1);
            off_name.to.start_byte = end - 1;
            off_name.to.end_byte = end;
            let mut edges = vec![edge, off_name];
            let mut labels = BTreeMap::from([(
                (from, to),
                FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
            )]);
            let removed =
                FileFacts::default().prune(parsed, owner, &mut edges, 0, &defs, &mut labels);
            assert_eq!((removed, edges.len(), labels.len()), (0, 2, 1), "{file}");
        }
    }
}

#[test]
fn js_order_runtime_rows() {
    let mut count = 0;
    rayon::scope(|scope| {
        for raw in include_str!("../../../tests/fixtures/dfg_prune/js_order.jsonl").lines() {
            count += 1;
            scope.spawn(move |_| {
                let row: Row = serde_json::from_str(raw).unwrap();
                let file = format!("{}.{}", row.name, row.syntax);
                let language = match row.syntax.as_str() {
                    "tsx" => Language::Tsx,
                    "ts" => Language::TypeScript,
                    _ => Language::JavaScript,
                };
                let parsed = ParsedFile::parse(&file, &row.source, language).unwrap();
                if let Some((name, def, read, drop)) = row.pair {
                    check_pair(&parsed, &file, &name, def, read, drop);
                }
                let before = without_rule(|| Producer::file_refs(&file, &parsed));
                let after = Producer::file_refs(&file, &parsed);
                assert_eq!(before.defs, after.defs, "{file}");
                assert_eq!(before.uses, after.uses, "{file}");
                assert_eq!(before.exact_labels, after.exact_labels, "{file}");
                for edge in &after.edges {
                    assert!(before.edges.contains(edge), "{file} added {edge:?}");
                }
                for (key, label) in &after.labels {
                    assert_eq!(before.labels.get(key), Some(label), "{file} {key:?}");
                }
                for edge in before
                    .edges
                    .iter()
                    .filter(|edge| !after.edges.contains(edge))
                {
                    assert_eq!(
                        before.labels.get(&(edge.from.clone(), edge.to.clone())),
                        Some(&FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)),
                        "{file} removed {edge:?}",
                    );
                }
                assert_eq!(
                    after.rd_function_stats.dfg_pruned_order,
                    before.edges.len() - after.edges.len(),
                    "{file}",
                );
            });
        }
    });
    assert_eq!(count, 64);
}

#[test]
fn js_order_checks_statement_start_scope_line_and_terminators() {
    for (case, source, def, read, drop) in [
        (
            "declaration",
            "function f() {\n use(x);\n var x = value();\n}\n",
            3,
            2,
            true,
        ),
        (
            "loop_header",
            "function f() {\n let x = 0;\n use(x);\n for (x = 1; x < 2;) break;\n}\n",
            4,
            3,
            false,
        ),
        (
            "same_line_write",
            "function f() {\n let x = 0;\n use(x);\n x = 1; x++;\n}\n",
            4,
            3,
            false,
        ),
        (
            "mixed_read",
            "function f() {\n let x = 0;\n use(x, () => x);\n x = 1;\n}\n",
            4,
            3,
            false,
        ),
        (
            "separate_binding",
            "function f() {\n let x = 0;\n { let x = 2; use(x); }\n x = 1;\n}\n",
            4,
            3,
            false,
        ),
        (
            "shadow_on_write_line",
            "function f(x) {\n use(x);\n { let x = 1; } x = 2;\n}\n",
            3,
            2,
            false,
        ),
        (
            "same_named_functions",
            "function f(x) {\n use(x);\n x = 2; function f() { let x = 1; }\n}\n",
            3,
            2,
            false,
        ),
        (
            "crlf",
            "function f() {\r\n let x = 0;\r\n use(x);\r\n x = 1;\r\n}\r\n",
            4,
            3,
            true,
        ),
        (
            "bare_cr",
            "// a\rb\nfunction f() {\n let x = 0;\n use(x);\n x = 1;\n}\n",
            5,
            4,
            false,
        ),
        (
            "dynamic_scope",
            "function f(o) {\n let x = 0;\n use(x);\n with (o) { x = 1; }\n}\n",
            4,
            3,
            false,
        ),
    ] {
        let file = format!("{case}.js");
        let parsed = ParsedFile::parse(&file, source, Language::JavaScript).unwrap();
        check_pair(&parsed, &file, "x", def, read, drop);
    }
}

#[test]
fn js_order_review_runtime_bindings() {
    rayon::scope(|scope| {
        for kind in ["let", "var", "const"] {
            scope.spawn(move |_| {
                let file = format!("ambient_{kind}.ts");
                let source = format!(
                    "let x = 0;\nfunction f() {{\n declare {kind} x: number;\n let local = 0;\n use(x, local);\n x = 1; local = 1;\n}}\n"
                );
                let parsed = ParsedFile::parse(&file, &source, Language::TypeScript).unwrap();
                assert!(!parsed.tree.root_node().has_error(), "{file}");
                check_pair(&parsed, &file, "local", 6, 5, true);
                check_pair(&parsed, &file, "x", 6, 5, false);
            });
        }
        for declaration in [
            "type x = number;",
            "interface x {}",
            "declare function x(): number;",
        ] {
            scope.spawn(move |_| {
                let file = format!("{declaration}.ts");
                let source =
                    format!("let x = 0;\nfunction f() {{\n {declaration}\n use(x);\n x = 1;\n}}\n");
                let parsed = ParsedFile::parse(&file, &source, Language::TypeScript).unwrap();
                assert!(!parsed.tree.root_node().has_error(), "{file}");
                check_pair(&parsed, &file, "x", 5, 4, false);
            });
        }
    });
}

#[test]
fn js_order_review_coalesced_targets() {
    rayon::scope(|scope| {
        for (case, write) in [
            ("object_default", "({ x = 1 } = {});"),
            ("array_default", "([x = 1] = []);"),
            ("for_object_default", "for ({ x = 1 } of xs) {}"),
            ("for_array_default", "for ([x = 1] of xs) {}"),
            ("array", "[x] = xs;"),
            ("array_rest", "[...x] = xs;"),
            ("object", "({ x } = o);"),
            ("object_renamed", "({ k: x } = o);"),
            ("object_rest", "({ ...x } = o);"),
            ("parenthesized", "(x) = 1;"),
            ("as", "(x as any) = 1;"),
            ("satisfies", "(x satisfies any) = 1;"),
            ("non_null", "x! = 1;"),
            ("type_assertion", "(<any>x) = 1;"),
            ("for_of", "for (x of xs) {}"),
            ("for_in", "for (x in o) {}"),
        ] {
            for (owner, opening, closing) in [
                ("named", "function f(x: any)", "}"),
                ("anon", "register((x: any) =>", "});"),
            ] {
                scope.spawn(move |_| {
                    let file = format!("{owner}_{case}.ts");
                    let source = format!(
                        "{opening} {{\n use(x);\n x = 2; (() => {{ {write} }})();\n{closing}\n"
                    );
                    let parsed = ParsedFile::parse(&file, &source, Language::TypeScript).unwrap();
                    assert!(!parsed.tree.root_node().has_error(), "{file}");
                    // Simulate the line-key copy where the producer has only
                    // registered the plain write and not the nested target.
                    check_pair(&parsed, &file, "x", 3, 2, false);
                });
            }
        }
    });
}

#[test]
fn js_order_review_store_spelling() {
    let file = "alias_store.js";
    let source = "function f(x, y) {\n use(x);\n x = 1; y = 2;\n}\n";
    let parsed = ParsedFile::parse(file, source, Language::JavaScript).unwrap();
    check_pair_with_extra(&parsed, file, "x", 3, 2, false, Some("y"));
}

#[test]
fn js_order_review_html_close_markers() {
    rayon::scope(|scope| {
        for (case, prefix, drop) in [
            ("operator", "while (n-->0) {}\n", true),
            ("string", "const marker = '-->';\n", true),
            ("template", "const marker = `\n -->\n`;\n", true),
            ("line_comment", "// -->\n", true),
            ("block_comment", "/*\n -->\n*/\n", true),
            ("html_close", "  --> legacy comment\n", false),
            ("html_close_feff", " \u{feff}--> legacy comment\n", false),
            (
                "after_comment",
                "/* lead\n tail */ /* second */ --> legacy comment\n",
                false,
            ),
            (
                "after_multiline_comment",
                "/* lead\n tail */ --> legacy comment\n",
                false,
            ),
            (
                "after_multiline_comment_feff",
                "/* lead\n tail */\u{feff}--> legacy comment\n",
                false,
            ),
        ] {
            scope.spawn(move |_| {
                let file = format!("{case}.js");
                let source = format!("{prefix}function f(x) {{\n use(x);\n x = 1;\n}}\n");
                let parsed = ParsedFile::parse(&file, &source, Language::JavaScript).unwrap();
                let read = prefix.lines().count() + 2;
                check_pair(&parsed, &file, "x", read + 1, read, drop);
            });
        }
    });
}

#[test]
fn js_order_review_producer_pairs() {
    let switch = "\n switch (0) {\n  default:\n   console.log(x);\n   break;\n  case (";
    for (case, source) in [
        ("a", format!("function f(x) {{{switch}{{ x = 1 }} = {{}}): break; }} x = 2;\n}}\nf(0);\n")),
        ("b", "function f(x) {\n for (let i = 0; i < 2; i++) {\n  try { if (i >= 0) throw 0; } catch (e) {\n   console.log(x);\n  }\n  ({ x = 1 } = {}); } x = 2;\n}\nf(0);\n".to_owned()),
        ("c", format!("const f = (x) => {{{switch}() => {{ [x] = [1]; }})(): break; }} x = 2;\n}};\nf(0);\n")),
    ] {
        let file = format!("neon_{case}.js");
        let parsed = ParsedFile::parse(&file, &source, Language::JavaScript).unwrap();
        let before = without_rule(|| Producer::file_refs(&file, &parsed));
        let after = Producer::file_refs(&file, &parsed);
        let pairs = |result: &super::FileRefs| {
            result.edges.iter().filter(|edge| {
                edge.from.var_name() == "x" && edge.from.line == 6 && edge.to.line == 4
            }).map(|edge| {
                assert_eq!(result.labels.get(&(edge.from.clone(), edge.to.clone())), Some(&FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)), "{case}");
                (edge.from.function.clone(), edge.from.start_byte)
            }).collect::<Vec<_>>()
        };
        let expected = pairs(&before);
        assert!(!expected.is_empty(), "{case}");
        if case == "c" {
            let inner_target = source.find("[x]").unwrap() + 1;
            // The const-bound arrow is reported as f. Both copies are
            // anchored to [x], which the original plain-store proof refused.
            assert_eq!(expected, vec![("f".into(), inner_target); 2]);
        }
        assert_eq!(pairs(&after), expected, "{case}");
    }
}

#[test]
fn js_order_review_work_limits() {
    for (case, middle) in [
        (
            "read_line_limit",
            format!("{};\n x = 1;", "use(x);".repeat(257)),
        ),
        (
            "write_line_limit",
            format!("use(x);\n {}", "x = 1;".repeat(257)),
        ),
        (
            "depth_limit",
            format!("use(x, {}y{});\n x = 1;", "(".repeat(130), ")".repeat(130)),
        ),
    ] {
        let file = format!("{case}.js");
        let source = format!("function f(x) {{\n {middle}\n}}\n");
        let parsed = ParsedFile::parse(&file, &source, Language::JavaScript).unwrap();
        assert!(!parsed.tree.root_node().has_error(), "{file}");
        check_pair(&parsed, &file, "x", 3, 2, false);
    }
}

#[test]
fn js_order_review_bulk_labels_match_the_pair_proof() {
    let file = "bulk_labels.js".to_owned();
    let source = format!(
        "describe('x', () => {{\n it('y', async () => {{\n let x;\n{}\n }});\n}});\n",
        " x = await run();\n expect(x);\n".repeat(96)
    );
    let parsed = ParsedFile::parse(&file, &source, Language::JavaScript).unwrap();
    let before = without_rule(|| Producer::file_refs(&file, &parsed));
    let after = Producer::file_refs(&file, &parsed);
    let mut expected = before.labels.clone();
    expected.retain(|(from, to), label| {
        !(from.var_name() == "x"
            && to.var_name() == "x"
            && from.line > to.line
            && *label == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete))
    });
    let removed = before.labels.len() - expected.len();
    assert_eq!(removed, 96 * 95 / 2);
    assert!(removed >= super::owner_labels::BULK_MIN);
    assert_eq!(after.labels, expected);
    assert_eq!(before.edges.len() - after.edges.len(), removed);
}
