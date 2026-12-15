//! Require each executed bound's actual emitter records on both discovery
//! routes. The compiler stage runs the same C source and checks all counters.
use super::*;

const SOURCE: &str = include_str!("../../../tests/xread_tools/s4b/vla_bounds.c");

fn check_bound(target: &str, operator: &str) {
    let file = ParsedFile::parse("vla_bounds.c", SOURCE, Language::C).unwrap();
    let census = CMacroCensus::of_file(&file);
    let marker = format!("{target}{operator}");
    let start = SOURCE.find(&marker).unwrap();
    assert_eq!(SOURCE.rfind(&marker), Some(start));
    let end = start + target.len();
    let exact = |c: &AssignmentSpanContribution| {
        c.span.start_byte == start && c.span.end_byte == end && c.span.path.to_string() == target
    };
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
            let lines = (1..=SOURCE.lines().count()).collect();
            let request = Request {
                file: &file,
                owner,
                lines: &lines,
                route,
                census: &census,
            };
            let (_, raw) = legacy::collect(&request, DefSiteDispatch::C, true);
            let expected: Vec<_> = raw
                .iter()
                .filter(|c| exact(c))
                .map(|c| &c.baseline_id)
                .collect();
            assert!(
                !expected.is_empty(),
                "{target} historical {route:?} {owner:?}"
            );
            let (_, got) = collect(request, true);
            let actual: Vec<_> = got
                .iter()
                .filter(|c| exact(c))
                .map(|c| &c.baseline_id)
                .collect();
            assert_eq!(actual, expected, "{target} {route:?} {owner:?}");
        }
    }
}

#[test]
fn xread_s4b_vla_sizeof_type() {
    check_bound("size", "++");
}

#[test]
fn xread_s4b_vla_typeof_vm_type() {
    check_bound("ty", " += 1");
}

#[test]
fn xread_s4b_vla_array_declaration() {
    check_bound("decl", " += 1");
}

#[test]
fn xread_s4b_vla_cast() {
    check_bound("cast", " += 1");
}

#[test]
fn xread_s4b_vla_compound_literal() {
    check_bound("literal", " += 1");
}

#[test]
fn xread_s4b_vla_nested_arrays() {
    check_bound("rows", "++");
    check_bound("cols", "++");
}

#[test]
fn xread_s4b_vla_pointer_declaration() {
    check_bound("ptr", " += 1");
}
