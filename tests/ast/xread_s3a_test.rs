//! Same test overlay on the S3a base (3539d59a) and the S3a candidate. Accumulate all failing IDs.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

#[test]
fn xread_s3a_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S3a")
            .collect();
        if assigned.is_empty() {
            continue;
        }
        let path = dir().join(&fixture).with_extension("java");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Java).unwrap();
        let census = CMacroCensus::of_file(&p);
        for (index, route) in [Route::Manual, Route::Query].into_iter().enumerate() {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let observation =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                let spans: Spans = observation
                    .iter()
                    .map(|c| (c.span.start_byte, c.span.end_byte, c.span.path.to_string()))
                    .collect();
                for &r in &assigned {
                    if owner.start_byte() > r["start"].as_u64().unwrap() as usize
                        || owner.end_byte() < r["end"].as_u64().unwrap() as usize
                    {
                        continue;
                    }
                    let id = s(&r["id"]);
                    checked[index].insert(id.to_owned());
                    let mut row = r.clone();
                    row["bindings"] = baseline["rows"][id]["bindings"].clone();
                    let exact = observation
                        .iter()
                        .filter(|c| {
                            c.span.start_byte as u64 == r["start"].as_u64().unwrap()
                                && c.span.end_byte as u64 == r["end"].as_u64().unwrap()
                                && c.span.path.to_string() == s(&r["text"])
                        })
                        .count();
                    if exact != 1 || !holds(&spans, &row, expected_after(&policy, r).unwrap()) {
                        failures.insert(format!(
                            "{id} {route:?} {}..{}",
                            owner.start_byte(),
                            owner.end_byte()
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(checked[0], checked[1]);
    assert_eq!(checked[0].len(), 16);
    assert!(
        failures.is_empty(),
        "S3a failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn xread_s3a_negative_positions() {
    for (fixture, bytes) in [
        ("w40_later_uninitialised_declarator", &[63][..]),
        ("w49_var_lambda_parameter", &[166][..]),
        ("w46_pattern_variable_comparison", &[121][..]),
        ("p22_pattern_variable", &[244, 487][..]),
    ] {
        let path = dir().join("java").join(fixture).with_extension("java");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Java).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Manual, Route::Query] {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let observed =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                assert!(observed.removed.is_empty());
                assert!(observed
                    .iter()
                    .filter(|c| bytes.contains(&c.span.start_byte))
                    .all(|c| c.rule_id == "legacy"));
            }
        }
    }
}
