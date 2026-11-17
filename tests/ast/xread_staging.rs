use super::*;

pub(super) fn lock(name: &str) -> Value {
    let text = std::fs::read_to_string(dir().join("../../xread_tools").join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn xread_positions_staged() {
    run(false);
}

pub(super) fn run(final_mode: bool) {
    let base = lock("positions_baseline.json");
    let manifest = lock("completed_slices.json");
    let allocation = lock("slice_allocation.json");
    let completed = manifest["completed"].as_array().unwrap();
    let policy = Policy::load();
    let rows = positions();
    let ids: BTreeSet<_> = rows.iter().map(|r| s(&r["id"])).collect();
    assert!(base["rows"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .eq(ids));
    assert!(completed.iter().all(|c| allocation["allocations"]
        .as_object()
        .unwrap()
        .values()
        .any(|v| v == c)));
    let mut failures = Vec::new();
    let n = |v: &Value| v.as_u64().unwrap() as usize;
    for (fixture, group) in by_fixture(&rows) {
        let path = dir()
            .join(&fixture)
            .with_extension(fixture.split('/').next().unwrap());
        let snapshot = observation::observe(&path);
        let actual = &snapshot["observations"];
        let old = &base["files"][&fixture]["observations"];
        assert!(
            actual
                .as_object()
                .unwrap()
                .keys()
                .eq(old.as_object().unwrap().keys()),
            "{fixture}: owner census"
        );
        for r in group {
            let sel = &base["rows"][s(&r["id"])];
            let verdict = derive(&policy, r);
            assert_eq!(sel["verdict"], verdict, "{} historical derivation", r["id"]);
            let future =
                !final_mode && !completed.contains(&allocation["allocations"][s(&r["id"])]);
            if verdict == "PIN" || verdict == "RED" && future {
                if !observation::pin_matches(actual, old, r, sel) {
                    failures.push(r["id"].to_string());
                }
                continue;
            }
            let mut row = r.clone();
            row["bindings"] = sel["bindings"].clone();
            for owner in sel["indices"].as_object().unwrap().keys() {
                let range = &old[owner]["range"];
                if n(&range[0]) > n(&r["start"]) || n(&range[1]) < n(&r["end"]) {
                    continue;
                }
                let spans: Spans = actual[owner]["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| (n(&v[0]), n(&v[1]), s(&v[2]).into()))
                    .collect();
                if let Some(want) = expected_after(&policy, r) {
                    if !holds(&spans, &row, want) {
                        failures.push(format!("{} {owner}: {want}", r["id"]));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "staged failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
