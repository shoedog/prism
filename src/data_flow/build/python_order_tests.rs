use super::{
    python_order::{without_rule, FileFacts},
    Producer,
};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{FlowEdge, VarAccessKind, VarLocation};
use crate::languages::Language;
use std::collections::BTreeMap;

#[test]
fn python_order_runtime_rows() {
    let mut failures = Vec::new();
    for row in include_str!("../../../tests/fixtures/dfg_prune/python_order.jsonl").lines() {
        let (case, source, start, end, use_line, path, drop): (
            String,
            String,
            usize,
            usize,
            usize,
            String,
            bool,
        ) = serde_json::from_str(row).unwrap();
        let file = "row.py".to_owned();
        let parsed = ParsedFile::parse(&file, &source, Language::Python).unwrap();
        let root = parsed.tree.root_node();
        let syntax_error = case == "owner_syntax_error";
        assert_eq!(root.has_error(), syntax_error, "{case}");
        let written = root.descendant_for_byte_range(start, end).unwrap();
        let owner = if case == "module" || case == "class_level" {
            root
        } else {
            let mut functions = std::iter::successors(Some(written), tree_sitter::Node::parent)
                .filter(|n| n.kind() == "function_definition");
            let function = if case.starts_with("nested_") {
                functions.last()
            } else {
                functions.next()
            }
            .unwrap();
            function
                .parent()
                .filter(|node| node.kind() == "decorated_definition")
                .unwrap_or(function)
        };
        assert_eq!(owner.has_error(), syntax_error, "{case}");
        let use_byte = parsed.line_start_byte(use_line);
        let (use_start, use_end) = if case == "nested_write_span" {
            let line = source.lines().nth(use_line - 1).unwrap();
            let start = use_byte + line.find(&path).unwrap();
            (start, start + path.len())
        } else {
            (use_byte, use_byte)
        };
        let path = AccessPath::from_expr(&path);
        let loc = VarLocation {
            file: file.clone(),
            function: "row".into(),
            function_start_line: owner.start_position().row + 1,
            path: path.clone(),
            start_byte: start,
            end_byte: end,
            line: written.start_position().row + 1,
            kind: VarAccessKind::Def,
        };
        let edge = FlowEdge {
            from: loc.clone(),
            to: VarLocation {
                line: use_line,
                start_byte: use_start,
                end_byte: use_end,
                kind: VarAccessKind::Use,
                ..loc.clone()
            },
        };
        let key = (file, loc.function.clone(), loc.function_start_line, path);
        let mut writes = vec![loc.clone()];
        if case == "same_line_mixed_writes" {
            let start_byte = source.find("x +=").unwrap();
            writes.push(VarLocation {
                start_byte,
                end_byte: start_byte + 1,
                ..loc
            });
        }
        let defs = BTreeMap::from([(key, writes)]);
        for label in [
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
            FlowConfidence::Exact,
            FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: 1 }),
            FlowConfidence::NameOnly(FlowDoubt::SameLine),
            FlowConfidence::NameOnly(FlowDoubt::AliasUnstable),
        ] {
            let should_drop = drop && label == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
            let key = (edge.from.clone(), edge.to.clone());
            let mut labels = BTreeMap::from([(key.clone(), label)]);
            let mut edges = vec![edge.clone()];
            let removed =
                FileFacts::default().prune(&parsed, owner, &mut edges, 0, &defs, &mut labels);
            if (removed, edges.is_empty(), labels.get(&key).copied())
                != (
                    usize::from(should_drop),
                    should_drop,
                    (!should_drop).then_some(label),
                )
            {
                failures.push(format!(
                    "{case} {label:?}: removed {removed}, remaining label {:?}, expected drop {should_drop}",
                    labels.get(&key)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn python_order_counts_only_removed_edges_in_the_producer() {
    let file = "row.py".to_owned();
    let source = "def f(flag):\n    x = 0\n    if flag:\n        consume(x)\n        x = replace()\n    return x\n";
    let parsed = ParsedFile::parse(&file, source, Language::Python).unwrap();
    let before = without_rule(|| Producer::file_refs(&file, &parsed));
    let refs = Producer::file_refs(&file, &parsed);
    let removed: Vec<_> = before
        .edges
        .iter()
        .filter(|edge| !refs.edges.contains(edge))
        .collect();
    assert_eq!(removed.len(), 1);
    assert_eq!(
        before
            .labels
            .get(&(removed[0].from.clone(), removed[0].to.clone())),
        Some(&FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete))
    );
    assert!(refs.edges.iter().all(|edge| before.edges.contains(edge)));
    assert!(refs
        .labels
        .iter()
        .all(|(key, label)| before.labels.get(key) == Some(label)));
    assert_eq!(before.defs, refs.defs);
    assert_eq!(before.uses, refs.uses);
    assert!(!refs
        .edges
        .iter()
        .any(|e| e.from.line == 5 && e.to.line == 4));
    assert!(refs
        .edges
        .iter()
        .any(|e| e.from.line == 5 && e.to.line == 6));
    assert_eq!(refs.rd_function_stats.dfg_pruned_order, 1);
}
