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
        assert!(!root.has_error(), "{case}");
        let written = root.descendant_for_byte_range(start, end).unwrap();
        let owner = if case == "module" || case == "class_level" {
            root
        } else {
            std::iter::successors(Some(written), tree_sitter::Node::parent)
                .find(|n| n.kind() == "function_definition")
                .unwrap()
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
        let use_byte = parsed.line_start_byte(use_line);
        let edge = FlowEdge {
            from: loc.clone(),
            to: VarLocation {
                line: use_line,
                start_byte: use_byte,
                end_byte: use_byte,
                kind: VarAccessKind::Use,
                ..loc.clone()
            },
        };
        let key = (file, loc.function.clone(), loc.function_start_line, path);
        let defs = BTreeMap::from([(key, vec![loc])]);
        for label in [
            FlowConfidence::Exact,
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
        ] {
            let should_drop = drop && !label.is_exact();
            let mut labels = BTreeMap::from([((edge.from.clone(), edge.to.clone()), label)]);
            let mut edges = vec![edge.clone()];
            assert_eq!(
                FileFacts::default().prune(&parsed, owner, &mut edges, 0, &defs, &mut labels),
                usize::from(should_drop),
                "{case} {label:?}"
            );
            assert_eq!(edges.is_empty(), should_drop, "{case} {label:?}");
            assert_eq!(labels.is_empty(), should_drop, "{case} {label:?}");
        }
    }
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
