//! Same test overlay on 6cbea184 and the S2 candidate. Accumulate all failing IDs.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

#[test]
fn xread_s2_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S2")
            .collect();
        if assigned.is_empty() {
            continue;
        }
        let path = dir().join(&fixture).with_extension("cpp");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Cpp).unwrap();
        let census = CMacroCensus::of_file(&p);
        for (index, route) in [Route::Manual, Route::Query].into_iter().enumerate() {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let spans: Spans = p
                    .observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census)
                    .into_iter()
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
                    if !holds(&spans, &row, expected_after(&policy, r).unwrap()) {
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
    assert_eq!(checked[0].len(), 67);
    assert!(
        failures.is_empty(),
        "S2 failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

/// PIN both original discovery routes, including cases where manual multiplicity
/// differs from the query route in the historical file snapshot.
#[test]
fn xread_s2_cpp_controls_on_both_routes() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut counts = BTreeMap::new();
    for (fixture, group) in by_fixture(&positions()) {
        if !fixture.starts_with("cpp/") {
            continue;
        }
        let path = dir().join(&fixture).with_extension("cpp");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Cpp).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Manual, Route::Query] {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let got =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                let raw: Vec<_> = got
                    .emitted
                    .iter()
                    .filter(|c| c.rule_id == "legacy")
                    .chain(
                        got.removed
                            .iter()
                            .filter(|c| c.baseline_id.emitter != "cpp.declared-name"),
                    )
                    .map(|c| &c.span)
                    .collect();
                // S2 pinned evaluation bundles until their assigned slice.
                // Restore only the rules that slice owns for its historical control.
                let restored = |rules: &[&str]| -> Vec<_> {
                    got.emitted
                        .iter()
                        .chain(got.removed.iter().filter(|c| rules.contains(&c.rule_id)))
                        .map(|c| &c.span)
                        .collect()
                };
                let before_s4a = restored(&["never-evaluated", "evaluation-value"]);
                let before_s4b = restored(&["fixed-evaluation"]);
                let before_gain = |rule: &str| -> Vec<_> {
                    got.emitted
                        .iter()
                        .filter(|c| c.rule_id != rule)
                        .map(|c| &c.span)
                        .collect()
                };
                let before_s5 = before_gain("plain-update");
                let before_s6 = before_gain("builtin-recovery");
                let before_s7 = restored(&["builtin-conditional"]);
                let live: Vec<_> = got.emitted.iter().map(|c| &c.span).collect();
                for &r in &group {
                    let id = s(&r["id"]);
                    let slice = allocation["allocations"][id].as_str();
                    let now = match slice {
                        Some("S4a") => &before_s4a,
                        Some("S4b") => &before_s4b,
                        Some("S5") => &before_s5,
                        Some("S6") => &before_s6,
                        Some("S7") => &before_s7,
                        _ => &live,
                    };
                    if allocation["allocations"][id] == "S2"
                        || owner.start_byte() > r["start"].as_u64().unwrap() as usize
                        || owner.end_byte() < r["end"].as_u64().unwrap() as usize
                    {
                        continue;
                    }
                    let sel = &baseline["rows"][id];
                    let verdict = s(&sel["verdict"]);
                    counts
                        .entry(verdict.to_owned())
                        .or_insert_with(BTreeSet::new)
                        .insert(id.to_owned());
                    if verdict == "GREEN" {
                        let mut row = r.clone();
                        row["bindings"] = sel["bindings"].clone();
                        let want = expected_after(&policy, &row).unwrap();
                        let outcome = |spans: &[&prism::ast::PathSpan]| {
                            let spans = spans
                                .iter()
                                .map(|v| (v.start_byte, v.end_byte, v.path.to_string()))
                                .collect();
                            holds(&spans, &row, want)
                        };
                        assert_eq!(outcome(&raw), outcome(now), "{id} {route:?}");
                    } else {
                        let selected = |spans: &[&prism::ast::PathSpan]| {
                            let mut values: Vec<_> = spans
                                .iter()
                                .filter_map(|v| {
                                    let key = serde_json::json!([
                                        v.start_byte,
                                        v.end_byte,
                                        v.path.to_string(),
                                        v.line
                                    ]);
                                    observation::selected(&key, r, sel).then(|| key.to_string())
                                })
                                .collect();
                            values.sort();
                            values
                        };
                        assert_eq!(selected(&raw), selected(now), "{id} {route:?}");
                        if slice == Some("S4b") {
                            assert!(!selected(&raw).is_empty(), "historical {id} {route:?}");
                            assert!(selected(&live).is_empty(), "current {id} {route:?}");
                        } else if matches!(slice, Some("S5" | "S6")) {
                            let gain =
                                serde_json::json!([r["start"], r["end"], r["text"], r["line"]]);
                            assert!(selected(&raw).is_empty(), "historical {id} {route:?}");
                            assert_eq!(
                                selected(&live),
                                [gain.to_string()],
                                "current {id} {route:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        (
            counts["PIN"].len(),
            counts["GREEN"].len(),
            counts["RED"].len()
        ),
        (94, 29, 16)
    );
}
