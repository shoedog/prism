//! Run the complete returned inventory for each route, including intersecting captures.
use prism::ast::{AssignmentSpanRoute as Route, ParsedFile};
use prism::call_graph::c::macro_census::CMacroCensus;
use prism::languages::Language;
use serde_json::Value;

fn witnesses(group: &str) {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../xread_tools/s4a/fold_cases.json")).unwrap();
    let mut errors = Vec::new();
    let mut checked = 0;
    for case in cases.iter().filter(|c| c["group"] == group) {
        checked += 1;
        let source = case["source"].as_str().unwrap();
        let lang = if case["lang"] == "c" {
            Language::C
        } else {
            Language::Cpp
        };
        let file = ParsedFile::parse("probe", source, lang).unwrap();
        let census = CMacroCensus::of_file(&file);
        let root = file.tree.root_node();
        let owners = file.all_functions();
        assert!(!owners.is_empty(), "{source}");
        let mut method = false;
        for owner in std::iter::once(root).chain(owners) {
            let bounds = owner.byte_range();
            let is_method = source[bounds.clone()].starts_with("int m(int v)");
            method |= is_method;
            let (lo, hi) = file.node_line_range(&owner);
            let lines = (lo..=hi).collect();
            for route in [Route::Manual, Route::Query] {
                let observed = file.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
                if let Some(carrier) = case["carrier"].as_str() {
                    let start = source.find(carrier).unwrap();
                    assert!(
                        observed.iter().any(|c| c.span.start_byte == start
                            && c.span.end_byte == start + carrier.len()
                            && c.span.path.base == "p"),
                        "{route:?} {source}"
                    );
                }
                for disposition in ["keep", "drop"] {
                    for marker in case[disposition].as_array().unwrap() {
                        let marker = marker.as_str().unwrap();
                        let start = source.find(marker).unwrap();
                        let path = marker.trim_end_matches('+').split('=').next().unwrap();
                        let end = start + path.len();
                        let exact = |c: &&prism::ast::AssignmentSpanContribution| {
                            (c.span.start_byte, c.span.end_byte) == (start, end)
                                && c.span.path.to_string() == path
                        };
                        let kept = observed.iter().filter(exact).count();
                        let removed = observed
                            .removed
                            .iter()
                            .filter(exact)
                            .filter(|c| matches!(c.rule_id, "never-evaluated" | "evaluation-value"))
                            .count();
                        let inside = bounds.start <= start && end <= bounds.end;
                        let intersect =
                            is_method && case["intersect"] == true && route == Route::Query;
                        let actual = kept + removed;
                        println!("r1-count {group} {checked} {route:?} {} {} {} {marker} {disposition} {kept} {removed}", owner.kind(), bounds.start, bounds.end);
                        let correct = if disposition == "keep" {
                            removed == 0
                        } else {
                            kept == 0
                        };
                        if !correct
                            || (inside || intersect) && actual == 0
                            || is_method && !inside && !intersect && actual != 0
                        {
                            errors.push(format!("{group} {route:?} {bounds:?} {marker} {disposition} kept={kept} S4a-removed={removed} in {source}"));
                        }
                    }
                }
            }
        }
        assert!(
            group != "owner" || method,
            "missing method inventory: {source}"
        );
    }
    assert!(checked > 0);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

macro_rules! check {
    ($($name:ident),+) => {$(
        #[test]
        fn $name() { witnesses(stringify!($name)); }
    )+};
}
check!(
    member,
    constant,
    macro_arm,
    binding,
    builtin,
    deferred,
    owner,
    target,
    pinned,
    default_arm,
    r2_operands,
    r2_operators,
    r2_object,
    r2_bundles,
    r2_limits
);
