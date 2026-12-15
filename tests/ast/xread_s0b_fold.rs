use super::*;
use serde_json::json;

#[test]
fn xread_positions_s0b_fold_span_identity() {
    let cases: Value =
        serde_json::from_str(include_str!("../xread_tools/s0b_fold_cases.json")).unwrap();
    for c in cases.as_array().unwrap() {
        assert_eq!(
            observation::pin_matches(&c["actual"], &c["baseline"], &c["row"], &c["selector"]),
            c["expect"].as_bool().unwrap(),
            "{}",
            c["label"]
        );
    }
}

#[test]
fn xread_positions_s0b_fold_all_24_gains() {
    let base = staging::lock("positions_baseline.json");
    let allocation = staging::lock("slice_allocation.json");
    let rows = positions();
    let policy = Policy::load();
    let gains: Vec<_> = rows
        .iter()
        .filter(|r| {
            allocation["allocations"][s(&r["id"])].is_string()
                && expected_after(&policy, r) == Some("defined")
        })
        .collect();
    let mut counts = BTreeMap::new();
    let mut failures = Vec::new();
    for gain in gains {
        let slice = &allocation["allocations"][s(&gain["id"])];
        *counts.entry(s(slice)).or_insert(0) += 1;
        let old = &base["files"][s(&gain["fixture"])]["observations"];
        let mut actual = old.clone();
        for obs in actual.as_object_mut().unwrap().values_mut() {
            if obs["range"][0].as_u64() <= gain["start"].as_u64()
                && gain["end"].as_u64() <= obs["range"][1].as_u64()
            {
                obs["spans"].as_array_mut().unwrap().push(json!([
                    gain["start"],
                    gain["end"],
                    core(s(&gain["text"])),
                    gain["line"],
                    gain["text"]
                ]));
            }
        }
        for row in &rows {
            if row["fixture"] != gain["fixture"]
                || allocation["allocations"][s(&row["id"])] == *slice
            {
                continue;
            }
            let sel = &base["rows"][s(&row["id"])];
            if matches!(s(&sel["verdict"]), "PIN" | "RED")
                && !observation::pin_matches(&actual, old, row, sel)
            {
                failures.push((gain["id"].clone(), row["id"].clone()));
            }
        }
    }
    assert_eq!(
        counts,
        [("S1a", 1), ("S2", 1), ("S3a", 16), ("S5", 5), ("S6", 1)]
            .into_iter()
            .collect()
    );
    assert!(
        failures.is_empty(),
        "24 must-define gains; false rejects: {failures:?}"
    );
}

#[test]
fn xread_positions_s0b_fold_allocation_lock() {
    let original = staging::lock("slice_allocation.json");
    assert!(staging::validate_allocation(&original));
    let allocations = original["allocations"].as_object().unwrap();
    let first = allocations.iter().find(|(_, v)| *v == "S1a").unwrap().0;
    let second = allocations.iter().find(|(_, v)| *v == "S7").unwrap().0;
    let mut failures = Vec::new();
    for mutation in ["move-id", "empty-slice", "swap-ids", "plan-hash"] {
        let mut doc = original.clone();
        match mutation {
            "move-id" => doc["allocations"][first] = json!("S7"),
            "empty-slice" => {
                for v in doc["allocations"].as_object_mut().unwrap().values_mut() {
                    if *v == "S1a" {
                        *v = json!("S7");
                    }
                }
            }
            "swap-ids" => {
                doc["allocations"][first] = json!("S7");
                doc["allocations"][second] = json!("S1a");
            }
            _ => doc["plan_sha256"] = json!("0".repeat(64)),
        }
        if staging::validate_allocation(&doc) != (mutation == "swap-ids") {
            failures.push(format!("{mutation}: counts/PLAN"));
        }
        let result = staging::validate_lock("slice_allocation.json", doc.to_string().as_bytes());
        if !result.as_ref().is_err_and(|e| e.contains("SHA-256")) {
            failures.push(format!("{mutation}: digest {result:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "allocation guard failures: {failures:?}"
    );
}

#[test]
fn xread_positions_s0b_fold_baseline_hash() {
    let raw = std::fs::read(dir().join("../../xread_tools/positions_baseline.json")).unwrap();
    assert!(staging::validate_lock("positions_baseline.json", &raw).is_ok());
    let mut reformatted = raw;
    reformatted.push(b' ');
    assert!(
        staging::validate_lock("positions_baseline.json", &reformatted)
            .is_err_and(|e| e.contains("SHA-256"))
    );
    let mut doc: Value = serde_json::from_slice(&reformatted).unwrap();
    doc["source_revision"] = json!("candidate-rebless");
    assert!(
        staging::validate_lock("positions_baseline.json", doc.to_string().as_bytes())
            .is_err_and(|e| e.contains("SHA-256"))
    );
}
