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
        let defs = BTreeMap::from([(
            (
                file.to_owned(),
                from.function.clone(),
                from.function_start_line,
                path,
            ),
            vec![from.clone()],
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
