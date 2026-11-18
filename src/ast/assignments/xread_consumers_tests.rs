//! Frozen pre-dispatch route, independent of the public collector's future dispatch.
use super::*;
use crate::queries::{get_query, QueryKind};
use tree_sitter::StreamingIterator;

fn writes(p: &ParsedFile, node: Node<'_>, lines: &BTreeSet<usize>, out: &mut Vec<PathSpan>) {
    if lines.contains(&(node.start_position().row + 1)) {
        p.extract_assignment_lvalue_spans(&node, out);
    }
    let mut c = node.walk();
    for child in node.children(&mut c) {
        writes(p, child, lines, out);
    }
}

fn legacy(p: &ParsedFile, node: Node<'_>, lines: &BTreeSet<usize>, query: bool) -> Vec<PathSpan> {
    let mut out = vec![];
    if let Some(q) = get_query(p.language, QueryKind::Assignments).filter(|_| query) {
        let assign = q.capture_index_for_name("assign").unwrap();
        let mut cursor = tree_sitter::QueryCursor::new();
        cursor.set_byte_range(node.byte_range());
        let mut matches = cursor.matches(q, p.tree.root_node(), p.source.as_bytes());
        while let Some(m) = matches.next() {
            for c in m.captures {
                if c.index == assign && lines.contains(&(c.node.start_position().row + 1)) {
                    p.extract_assignment_lvalue_spans(&c.node, &mut out);
                }
            }
        }
        p.collect_assignment_span_gaps(node, lines, &mut out);
        p.collect_go_header_def_spans(node, lines, &mut out);
        p.js_ts_param_default_alias_spans(&node, lines, &mut out);
    } else {
        writes(p, node, lines, &mut out);
        p.collect_assignment_span_gaps(node, lines, &mut out);
    }
    out.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
    out
}

#[test]
fn xread_dispatch_parity() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dfg_xread/parity");
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(root.join("parity_rows.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let mut languages = BTreeSet::new();
    assert_eq!(rows.len(), 14);
    for row in rows {
        let path = root.join(row["fixture"].as_str().unwrap());
        let source = std::fs::read_to_string(&path).unwrap();
        let language =
            Language::from_extension(path.extension().unwrap().to_str().unwrap()).unwrap();
        languages.insert(format!("{language:?}"));
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, language).unwrap();
        for node in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
            for lines in [
                (1..=source.lines().count()).collect(),
                BTreeSet::new(),
                BTreeSet::from([2]),
            ] {
                assert_eq!(
                    p.assignment_lvalue_spans_on_lines(&node, &lines),
                    legacy(&p, node, &lines, true),
                    "public {path:?}"
                );
                let mut actual = vec![];
                p.collect_assignment_spans_manual(node, &lines, &mut actual);
                actual.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
                assert_eq!(actual, legacy(&p, node, &lines, false), "manual {path:?}");
            }
        }
    }
    assert_eq!(languages.len(), 9);
}
