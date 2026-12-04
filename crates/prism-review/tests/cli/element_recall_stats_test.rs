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

/// A small Go program (inline: Go fixtures stay out of `tests/fixtures/`) and the bytes
/// `prism nav --no-cache dfg-stats --repo <it>` printed on `main` (3ed4d382a), recorded before the
/// element-recall projection existed. A repository with no Python must print the same bytes.
const GO_SOURCE: &str = r#"package main

import "fmt"

func twice(n int) int {
	m := n * 2
	return m
}

func main() {
	x := 3
	y := twice(x)
	if y > 4 {
		y = y + x
	}
	fmt.Println(y)
}
"#;
const GO_BASE_DFG_STATS: &str = r#"{
  "dfg_label_exact": 9,
  "dfg_label_loop_carried": 0,
  "dfg_label_nameonly_killed": 0,
  "dfg_label_nameonly_sameline": 0,
  "dfg_label_nameonly_cfg_incomplete": 0,
  "dfg_label_nameonly_alias_unstable": 0,
  "dfg_label_nameonly_call": 0,
  "dfg_label_nameonly_builtin_callback": 0,
  "dfg_rd_functions_over_cap": 0,
  "dfg_rd_functions_without_cfg": 0,
  "dfg_fallback_functions_capped": 0,
  "dfg_fallback_edges_capped": 0,
  "dfg_pruned_write_only": 1,
  "dfg_pruned_scope": 0,
  "dfg_pruned_dominated": 0,
  "dfg_pruned_order": 1,
  "dfg_recall_candidates": 0,
  "dfg_recall_max_candidates": 0,
  "dfg_recall_functions_capped": 0,
  "dfg_recall_candidates_capped": 0,
  "dfg_recall_functions_over_rd_cap": 0,
  "dfg_recall_functions_without_cfg": 0,
  "dfg_recall_receiver_field_refused": 0,
  "dfg_loop_plan": {},
  "dfg_props": {}
}
"#;

fn raw_nav(file: &str, source: &str, query: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(file), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", query, "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn key_order(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("  \""))
        .map(|l| l.trim_start().split('"').nth(1).unwrap().to_string())
        .collect()
}

#[test]
fn dfg_stats_of_a_go_repository_is_byte_identical_to_main() {
    let got = raw_nav("main.go", GO_SOURCE, "dfg-stats");
    assert_eq!(
        got, GO_BASE_DFG_STATS,
        "bytes (key order included) equal main's"
    );
}

#[test]
fn dfg_stats_keeps_main_key_order_and_appends_the_element_keys() {
    let base = key_order(GO_BASE_DFG_STATS);
    assert_eq!(base.len(), 25, "control: the recorded base has 25 keys");
    let got = key_order(&raw_nav("case.py", P14, "dfg-stats"));
    let mut expected = base.clone();
    expected.extend(
        [
            "candidates",
            "max_candidates",
            "functions_capped",
            "candidates_capped",
            "reads_over_fanin",
            "functions_over_edge_cap",
            "edges",
            "functions_over_rd_cap",
            "functions_without_cfg",
        ]
        .iter()
        .map(|n| format!("dfg_element_recall_{n}")),
    );
    assert_eq!(
        got, expected,
        "existing keys in main's order, element keys appended"
    );
}
