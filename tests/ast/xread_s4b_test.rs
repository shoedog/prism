//! S4b contract overlay on the pinned base and candidate. Collect every failing row.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

#[test]
fn xread_s4b_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S4b")
            .collect();
        if assigned.is_empty() {
            continue;
        }
        let ext = fixture.split_once('/').unwrap().0;
        let lang = if ext == "c" {
            Language::C
        } else {
            Language::Cpp
        };
        let path = dir().join(&fixture).with_extension(ext);
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, lang).unwrap();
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
    assert_eq!(checked[0].len(), 11);
    assert!(
        failures.is_empty(),
        "S4b failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn xread_s4b_additions() {
    let mut rows = staging::lock("s4b/additions.json");
    for (id, control) in staging::lock("s4b/controls.json").as_object().unwrap() {
        assert!(rows
            .as_object_mut()
            .unwrap()
            .insert(id.clone(), control.clone())
            .is_none());
    }
    let mut failures = Vec::new();
    let regions = staging::lock("s4b/retain-regions.json");
    for (id, row) in rows.as_object().unwrap() {
        let (fixture, byte) = id.split_once('@').unwrap();
        let start: usize = byte.parse().unwrap();
        let (ext, stem) = fixture.split_once('/').unwrap();
        let path = dir()
            .join("../../xread_tools/s4b")
            .join(stem)
            .with_extension(ext);
        let source = std::fs::read_to_string(&path).unwrap();
        let token = s(&row[0]);
        let end = start + token.len();
        assert_eq!(&source[start..end], token, "{id}");
        let lang = if ext == "c" {
            Language::C
        } else {
            Language::Cpp
        };
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, lang).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Manual, Route::Query] {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let inside = owner.start_byte() <= start && end <= owner.end_byte();
                let (lo, hi) = p.node_line_range(&owner);
                let observation =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                let selection: Vec<_> = observation
                    .iter()
                    .filter(|c| c.span.start_byte < end && start < c.span.end_byte)
                    .map(|c| {
                        (
                            c.span.start_byte,
                            c.span.end_byte,
                            c.span.path.to_string(),
                            c.span.line,
                            c.baseline_id.emitter,
                            c.baseline_id.capture,
                            c.baseline_id.discovery,
                            c.baseline_id.emission,
                        )
                    })
                    .collect();
                println!(
                    "selection {id} {route:?} {}..{} {}",
                    owner.start_byte(),
                    owner.end_byte(),
                    serde_json::to_string(&selection).unwrap()
                );
                if let Some(region) = regions[id].as_array() {
                    let a = region[0].as_u64().unwrap() as usize;
                    let b = region[1].as_u64().unwrap() as usize;
                    let selected: Vec<_> = observation
                        .iter()
                        .filter(|r| r.span.start_byte < b && a < r.span.end_byte)
                        .map(|r| {
                            (
                                r.span.start_byte,
                                r.span.end_byte,
                                r.span.path.to_string(),
                                r.span.line,
                                r.baseline_id.emitter,
                                r.baseline_id.capture,
                                r.baseline_id.discovery,
                                r.baseline_id.emission,
                            )
                        })
                        .collect();
                    println!(
                        "bundle {id} {route:?} {}..{} {}",
                        owner.start_byte(),
                        owner.end_byte(),
                        serde_json::to_string(&selected).unwrap()
                    );
                }
                let exact = observation
                    .iter()
                    .filter(|c| {
                        c.span.start_byte == start
                            && c.span.end_byte == end
                            && c.span.path.to_string() == token
                    })
                    .count();
                let cover = observation
                    .iter()
                    .filter(|c| c.span.start_byte <= start && c.span.end_byte >= end)
                    .count();
                let scope = if inside { "witness" } else { "outside" };
                println!(
                    "{scope} {id} {route:?} {}..{} exact={exact} covering={cover}",
                    owner.start_byte(),
                    owner.end_byte()
                );
                let ok = match s(&row[1]) {
                    "absent" | "control-absent" => cover == 0,
                    // This postfix has no historical exact origin. S4b owns
                    // the fabricated descriptor. Restoration of the missing
                    // declaration-contained update belongs to S5.
                    "remove-type-carrier" => {
                        let removed: Vec<_> = observation
                            .removed
                            .iter()
                            .filter(|c| c.span.start_byte < end && start < c.span.end_byte)
                            .map(|c| {
                                (
                                    serde_json::json!([
                                        c.span.start_byte,
                                        c.span.end_byte,
                                        c.span.path.to_string()
                                    ]),
                                    c.rule_id,
                                )
                            })
                            .collect();
                        cover == 0
                            && if inside {
                                removed == [(row[3].clone(), "fixed-evaluation")]
                            } else {
                                removed.is_empty()
                            }
                    }
                    "present" => !inside || exact > 0,
                    "either" => true,
                    other => panic!("unknown expectation {other}"),
                };
                if !ok {
                    failures.push(format!(
                        "{id} {route:?} {}..{}",
                        owner.start_byte(),
                        owner.end_byte()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "S4b additions:\n{}",
        failures.join("\n")
    );
}
