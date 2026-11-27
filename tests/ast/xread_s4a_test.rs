//! S4a contract overlay on the pinned base and candidate. Collect every failing row.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

#[test]
fn xread_s4a_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = [BTreeSet::new(), BTreeSet::new()];
    let mut failures = BTreeSet::new();
    for (fixture, group) in by_fixture(&positions()) {
        let assigned: Vec<_> = group
            .into_iter()
            .filter(|r| allocation["allocations"][s(&r["id"])] == "S4a")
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
    assert_eq!(checked[0].len(), 13);
    assert!(
        failures.is_empty(),
        "S4a failures:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn xread_s4a_additions() {
    let mut rows = staging::lock("s4a/additions.json");
    for (id, control) in staging::lock("s4a/controls.json").as_object().unwrap() {
        assert!(rows
            .as_object_mut()
            .unwrap()
            .insert(id.clone(), control.clone())
            .is_none());
    }
    let mut failures = Vec::new();
    for (id, row) in rows.as_object().unwrap() {
        let (fixture, byte) = id.split_once('@').unwrap();
        let start: usize = byte.parse().unwrap();
        let (ext, stem) = fixture.split_once('/').unwrap();
        let path = if stem == "contexts" {
            dir()
                .join("../../xread_tools/s4a/contexts")
                .with_extension(ext)
        } else {
            dir().join(fixture).with_extension(ext)
        };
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
                if start < owner.start_byte() || end > owner.end_byte() {
                    continue;
                }
                let (lo, hi) = p.node_line_range(&owner);
                let observation =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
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
                println!(
                    "witness {id} {route:?} {}..{} exact={exact} covering={cover}",
                    owner.start_byte(),
                    owner.end_byte()
                );
                let ok = match s(&row[1]) {
                    "absent" | "control-absent" => cover == 0,
                    "present" => exact > 0,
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
        "S4a additions:\n{}",
        failures.join("\n")
    );
}
