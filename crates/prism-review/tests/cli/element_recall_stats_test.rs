//! `nav dfg-stats` and `nav call-stats` project the I2 element-recall counters (lane 10): the nine
//! `dfg_element_recall_*` keys appear bare and under `dfg_labels` together, and are omitted from
//! both when every element counter is zero.
use serde_json::{json, Value};

const P14: &str =
    "def case():\n    t = src()\n    d = {\"a\": \"s0\"}\n    d[\"a\"] = t\n    sink(d)\n";
const NO_STORE: &str = "def case():\n    t = src()\n    d = {\"a\": \"s0\"}\n    sink(d)\n";

fn nav(source: &str, query: &[&str]) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("case.py"), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache"])
        .args(query)
        .arg("--repo")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn surfaces(source: &str) -> (Value, Value) {
    let bare: Value = serde_json::from_slice(&nav(source, &["dfg-stats"])).unwrap();
    let call: Value = serde_json::from_slice(&nav(source, &["call-stats"])).unwrap();
    (bare, call["dfg_labels"].clone())
}

fn element_keys(stats: &Value) -> Vec<String> {
    let keys = stats.as_object().unwrap().keys();
    keys.filter(|k| k.starts_with("dfg_element_recall_"))
        .cloned()
        .collect()
}

#[test]
fn both_surfaces_omit_the_element_block_when_every_counter_is_zero() {
    let (bare, nested) = surfaces(NO_STORE);
    assert_eq!(bare, nested, "control: the two surfaces agree");
    assert!(
        element_keys(&bare).is_empty(),
        "control: no element key without a store"
    );
}

#[test]
fn both_surfaces_project_the_nine_element_counters_and_the_weak_label() {
    let (bare, nested) = surfaces(P14);
    assert_eq!(bare, nested, "control: the two surfaces agree");
    assert_eq!(
        bare["dfg_label_exact"],
        json!(3),
        "control: legacy exact labels"
    );
    let expected = [
        ("candidates", 1),
        ("max_candidates", 1),
        ("functions_capped", 0),
        ("candidates_capped", 0),
        ("reads_over_fanin", 0),
        ("functions_over_edge_cap", 0),
        ("edges", 1),
        ("functions_over_rd_cap", 0),
        ("functions_without_cfg", 0),
    ];
    for (suffix, value) in expected {
        let key = format!("dfg_element_recall_{suffix}");
        assert_eq!(bare[&key], json!(value), "new: bare {key}");
        assert_eq!(nested[&key], json!(value), "new: dfg_labels {key}");
    }
    assert_eq!(element_keys(&bare).len(), 9, "new: exactly the nine keys");
    assert_eq!(
        bare["dfg_label_nameonly_cfg_incomplete"],
        json!(1),
        "new: the weak label count"
    );
    assert_eq!(
        bare["dfg_recall_candidates"],
        json!(0),
        "new: Go recall units untouched"
    );
}

#[test]
fn edge_dump_lists_the_weak_store_edge() {
    let dump = String::from_utf8(nav(P14, &["dfg-stats", "--edges"])).unwrap();
    let edges: Vec<Value> = dump
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let weak: Vec<_> = edges
        .iter()
        .filter(|e| e["doubt"] == "cfg_incomplete")
        .collect();
    let exact = edges.iter().filter(|e| e["confidence"] == "exact");
    assert_eq!(exact.count(), 3, "control: three legacy exact edges");
    let expected = json!({
        "from": {"file": "case.py", "line": 4, "path": {"base": "d", "fields": ["[]"]}, "access": "def"},
        "to": {"file": "case.py", "line": 5, "path": {"base": "d", "fields": []}, "access": "use"},
        "confidence": "nameonly",
        "doubt": "cfg_incomplete",
    });
    assert_eq!(
        weak,
        vec![&expected],
        "new: one weak edge, Def d[] -> Use d"
    );
}
