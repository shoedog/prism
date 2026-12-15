use super::*;
use serde_json::json;

#[path = "xread_s0b_fold.rs"]
mod fold;

fn cases() -> Value {
    serde_json::from_str(include_str!("../xread_tools/s0b_counterexamples.json")).unwrap()
}

#[test]
fn xread_positions_s0b_identity() {
    let wrong: Vec<_> = cases()["identity"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            observation::pin_matches(&c["actual"], &c["baseline"], &c["row"], &c["selector"])
                != c["expect"].as_bool().unwrap()
        })
        .map(|c| c["label"].to_string())
        .collect();
    assert!(wrong.is_empty(), "incorrect identity results: {wrong:?}");
}

#[test]
fn xread_positions_s0b_binding_path() {
    assert!(!token_defined("exact", &["other".into()], "x"));
    let row = json!({"kind":"token","start":10,"end":11,"text":"x"});
    let spans = [(10, 11, "other".into()), (9, 12, "x".into())]
        .into_iter()
        .collect();
    assert!(!holds(&spans, &row, "defined"));
    assert!(holds(
        &[(10, 11, "x".into())].into_iter().collect(),
        &row,
        "defined"
    ));
}

#[test]
fn xread_positions_s0b_targets() {
    let cases = cases();
    let policy = Policy(
        cases["policy"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), s(v).into()))
            .collect(),
    );
    for c in cases["targets"].as_array().unwrap() {
        assert_eq!(
            cell_consistent(&policy, c["rows"].as_array().unwrap()),
            c["expect"].as_bool(),
            "{c}"
        );
    }
}
