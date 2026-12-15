use super::*;

pub(super) fn lock(name: &str) -> Value {
    // Controller preview runs the full staged gate before durable admission.
    // Only the completion manifest is replaceable; all historical locks stay pinned.
    let path = if name == "completed_slices.json" {
        std::env::var_os("XREAD_STAGING_COMPLETION").map(std::path::PathBuf::from)
    } else {
        None
    }
    .unwrap_or_else(|| dir().join("../../xread_tools").join(name));
    let text = std::fs::read_to_string(path).unwrap();
    validate_lock(name, text.as_bytes()).unwrap()
}

pub(super) fn validate_allocation(doc: &Value) -> bool {
    let mut counts = BTreeMap::new();
    for slice in doc["allocations"].as_object().unwrap().values() {
        *counts.entry(s(slice)).or_insert(0) += 1;
    }
    doc["plan_sha256"] == "25cf28b5bcee33e4a06a973d9be246ef7f4b9861bcd2c2f466a201d598f7e379"
        && counts
            == [
                ("S1a", 76),
                ("S1m", 2),
                ("S2", 67),
                ("DEFERRED-818-REF", 4),
                ("S3a", 16),
                ("S3b", 53),
                ("S4a", 13),
                ("S4b", 11),
                ("S5", 5),
                ("S6", 1),
                ("S7", 1),
            ]
            .into_iter()
            .collect()
}

pub(super) fn validate_lock(name: &str, raw: &[u8]) -> Result<Value, String> {
    use sha2::{Digest, Sha256};
    let digest = match name {
        "slice_allocation.json" => {
            // Decisions 18 and 20. The 249 IDs include four deferred reference operands.
            Some("65915c0750c55fd7b9d650ad1b9c15d7c8f03e159b05180d41d3f7addff0affb")
        }
        // S1p fold 2: owner-line observation correction; see baseline provenance.
        "positions_baseline.json" => {
            Some("f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8")
        }
        _ => None,
    };
    if digest.is_some_and(|want| format!("{:x}", Sha256::digest(raw)) != want) {
        return Err(format!(
            "{name}: frozen SHA-256 changed; record update reason"
        ));
    }
    let doc: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    if name == "slice_allocation.json" && !validate_allocation(&doc) {
        return Err("allocation PLAN hash or slice counts changed".into());
    }
    Ok(doc)
}

#[test]
fn xread_positions_staged() {
    run(false);
}

// Decisions 20 and 39. Keep main's def in both owners until the C++
// reference-twin follow-up can kill the aliased value in reaching definitions.
const DECISION_20_V1: [&str; 4] = [
    "cpp/s01_expressions@1145",
    "cpp/t08_scope@103-104",
    "cpp/w20_reference_binding@62",
    "cpp/w21_pointer_reference@61",
];

fn valid_allowance(ids: &[&str], allocation: &Value) -> bool {
    let deferred: BTreeSet<_> = allocation["allocations"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, v)| *v == "DEFERRED-818-REF")
        .map(|(id, _)| id.as_str())
        .collect();
    ids.len() == 4
        && deferred.len() == 4
        && ids.iter().copied().collect::<BTreeSet<_>>() == deferred
}

#[test]
fn decision_20_v1_rejects_extension_and_owner_drift() {
    let allocation = lock("slice_allocation.json");
    let mut ids = DECISION_20_V1.to_vec();
    assert!(valid_allowance(&ids, &allocation));
    ids.push("cpp/s02_scope@206");
    assert!(!valid_allowance(&ids, &allocation));
    let base = lock("positions_baseline.json");
    for id in DECISION_20_V1 {
        let row = positions().into_iter().find(|r| r["id"] == id).unwrap();
        let sel = &base["rows"][id];
        let old = &base["files"][s(&row["fixture"])]["observations"];
        assert!(observation::pin_matches(old, old, &row, sel));
        let mut checked = 0;
        for (owner, indices) in sel["indices"].as_object().unwrap() {
            if let Some(index) = indices[0].as_u64() {
                let mut changed = old.clone();
                changed[owner]["spans"]
                    .as_array_mut()
                    .unwrap()
                    .remove(index as usize);
                assert!(!observation::pin_matches(&changed, old, &row, sel));
                let mut gained = old.clone();
                gained[owner]["spans"]
                    .as_array_mut()
                    .unwrap()
                    .push(old[owner]["spans"][index as usize].clone());
                assert!(!observation::pin_matches(&gained, old, &row, sel));
                checked += 1;
            }
        }
        assert_eq!(checked, 2, "{id}");
    }
}

/// Final closure is also mandatory in normal test runs once every slice is delivered.
#[test]
fn xread_positions_s0b_final_closure_when_complete() {
    let manifest = lock("completed_slices.json");
    let completed: BTreeSet<_> = manifest["completed"]
        .as_array()
        .unwrap()
        .iter()
        .map(s)
        .collect();
    let allocation = lock("slice_allocation.json");
    let all: BTreeSet<_> = allocation["allocations"]
        .as_object()
        .unwrap()
        .values()
        .map(s)
        .filter(|slice| *slice != "DEFERRED-818-REF")
        .collect();
    if completed == all {
        run(true);
    }
}

pub(super) fn run(final_mode: bool) {
    let base = lock("positions_baseline.json");
    let manifest = lock("completed_slices.json");
    let allocation = lock("slice_allocation.json");
    if final_mode {
        assert!(valid_allowance(&DECISION_20_V1, &allocation));
    }
    // Require the candidate rows while its native admission receipts are pending.
    let mut completed = manifest["completed"].as_array().unwrap().clone();
    if let Some(required) = manifest.get("required_before_admission") {
        completed.extend(required.as_array().unwrap().iter().cloned());
    }
    assert!(!completed.iter().any(|s| s == "DEFERRED-818-REF"));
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
            let deferred = final_mode && DECISION_20_V1.contains(&s(&r["id"]));
            if verdict == "PIN" || verdict == "RED" && (future || deferred) {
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
