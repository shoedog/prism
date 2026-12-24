use super::*;

const fn fixture<'a>(
    name: &'static str,
    source: &'a str,
    targets: &'static [&'static str],
) -> Row<'a> {
    Row {
        name,
        source,
        targets,
    }
}
struct Row<'a> {
    name: &'static str,
    source: &'a str,
    targets: &'static [&'static str],
}

macro_rules! row {
    ($name:ident, $($target:literal),+) => {
        fixture(stringify!($name), include_str!(concat!("../../tests/fixtures/go_interface_returns/", stringify!($name), ".go")), &[$($target),+])
    };
}

use std::collections::BTreeMap;

fn singleton(row: &Row<'_>, keep: &str) -> String {
    let file = ParsedFile::parse("a.go", row.source, Language::Go).unwrap();
    let mut bytes = row.source.as_bytes().to_vec();
    let root = file.tree.root_node();
    let mut cursor = root.walk();
    for method in root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "method_declaration")
    {
        let receiver = method.child_by_field_name("receiver").unwrap();
        let mut cursor = receiver.walk();
        let decl = receiver.named_children(&mut cursor).next().unwrap();
        let ty = decl.child_by_field_name("type").unwrap();
        let name = row.source[ty.byte_range()].trim_start_matches('*');
        let method_name = method.child_by_field_name("name").unwrap();
        if name != keep
            && row.targets.contains(&name)
            && (!matches!(
                row.name,
                "entered_call" | "changed_dispatch" | "changed_ascend" | "concrete_ascend"
            ) || &row.source[method_name.byte_range()] == "M")
        {
            for byte in &mut bytes[method.byte_range()] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
    }
    String::from_utf8(bytes).unwrap()
}

fn answers(
    case: &Case,
    additive: bool,
) -> BTreeMap<(usize, usize, usize, String), BTreeSet<usize>> {
    let mut answers = BTreeMap::new();
    let view = AstOrderView::new(&case.cpg, &case.files);
    for index in case.cpg.graph.node_indices() {
        if let CpgNode::Variable {
            line,
            start_byte,
            end_byte,
            path,
            access: VarAccess::Def,
            ..
        } = case.cpg.node(index)
        {
            let trace = case.cpg.taint_trace_nodes_impl(
                &[index],
                Some(&view),
                &|_, _, _| false,
                ReturnFlowMode::On,
                "primary",
                additive,
            );
            let lines = trace
                .frontier()
                .iter()
                .map(|&node| case.cpg.node(node).line())
                .collect();
            answers.insert((*line, *start_byte, *end_byte, path.to_string()), lines);
        }
    }
    answers
}

#[test]
fn fold5_singleton_bounds() {
    let concrete = include_str!("../../tests/fixtures/go_interface_returns/changed_ascend.go")
        .replace("func outer(j J,", "func outer(j B,");
    let rows = [
        row!(p03, "A", "B"),
        row!(p05, "A", "B"),
        row!(p13, "A", "B"),
        row!(p15, "A", "B"),
        row!(fallback_gains, "A", "B"),
        row!(fallback_compound, "A", "B"),
        row!(forward_constant, "A", "B"),
        row!(forward_arithmetic, "A", "B"),
        row!(forward_paren, "A", "B"),
        row!(forward_single, "A", "B"),
        row!(forward_tuple, "A", "B"),
        row!(frontier_place, "A", "B"),
        row!(closure_escape, "A", "B"),
        row!(same_line, "A", "B"),
        row!(different_slots, "A", "B"),
        row!(targets2, "A", "B1"),
        row!(targets5, "A", "B1", "B2", "B3", "B4"),
        row!(entered_call, "A", "B"),
        row!(changed_dispatch, "A", "B"),
        row!(changed_ascend, "A", "B"),
        fixture("concrete_ascend", &concrete, &["A", "B"]),
        fixture("tuple", TUPLE, &["A", "B"]),
        fixture("paired", PAIRED, &["A", "B"]),
    ];
    let mut failures = Vec::new();
    let mut differences = BTreeSet::new();
    // The variants retain the same byte offsets and line numbers for all surviving definitions.
    with_walk_proofs(Some(framed_proofs()), || {
        for row in &rows {
            let all = go(row.source);
            let branch = answers(&all, true);
            let main = answers(&all, false);
            let variants: Vec<_> = row
                .targets
                .iter()
                .map(|target| {
                    let case = go(&singleton(row, target));
                    answers(&case, false)
                })
                .collect();
            for (key, branch) in branch {
                let main = &main[&key];
                let mut upper = main.clone();
                for variant in &variants {
                    upper.extend(variant.get(&key).into_iter().flatten());
                }
                let lost: Vec<_> = main.difference(&branch).collect();
                let excess: Vec<_> = branch.difference(&upper).collect();
                if !lost.is_empty() || !excess.is_empty() {
                    failures.push(format!(
                        "{} {key:?}: lost {lost:?}, excess {excess:?}",
                        row.name
                    ));
                }
                for &line in upper.difference(&branch) {
                    differences.insert((row.name, key.0, key.3.clone(), line));
                }
            }
        }
    });
    let known = [
        ("entered_call", 28, "src", 32, "unentered-call"),
        ("entered_call", 28, "src", 33, "unentered-call"),
        ("concrete_ascend", 12, "src", 23, "unentered-call"),
        ("concrete_ascend", 12, "src", 24, "unentered-call"),
    ];
    let accounted: BTreeSet<_> = known
        .into_iter()
        .map(|(row, source, name, line, _)| (row, source, name.to_owned(), line))
        .collect();
    assert_eq!((failures, differences), (vec![], accounted));
}
