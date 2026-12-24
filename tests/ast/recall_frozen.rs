//! Pre-S1 view of a DFG for receipts frozen before the field-write recall lane.
//!
//! Recall edges are `Def(p.f) -> Use(ancestor)` (a strict path prefix), which
//! no earlier producer emitted. Receipts that pin an existing population
//! compare everything else, so each pre-existing edge, label, counter and
//! availability row stays byte-identical. The recall lane itself is pinned in
//! `src/data_flow/build/field_recall*_tests.rs`.
use prism::cpg::{CodePropertyGraph, FlowConfidence, FlowDoubt};
use prism::data_flow::VarLocation;
use serde_json::{json, Value};

pub(super) fn is_recall(from: &VarLocation, to: &VarLocation) -> bool {
    to.path != from.path && to.path.is_prefix_of(&from.path)
}

pub(super) fn edges(graph: &CodePropertyGraph) -> Vec<Value> {
    let mut edges: Vec<_> = graph
        .dfg
        .edges()
        .iter()
        .filter(|e| !is_recall(&e.from, &e.to))
        .map(|e| json!([e.from, e.to]))
        .collect();
    edges.sort_by_key(Value::to_string);
    edges
}

pub(super) fn labels(graph: &CodePropertyGraph) -> Vec<Value> {
    let mut labels: Vec<_> = graph
        .dfg
        .labels()
        .filter(|(e, _)| !is_recall(&e.from, &e.to))
        .map(|(e, l)| json!([e.from, e.to, l]))
        .collect();
    labels.sort_by_key(Value::to_string);
    labels
}

/// Label counters without the recall lane's labels and its own counters.
pub(super) fn stats(graph: &CodePropertyGraph) -> Value {
    let mut stats = serde_json::to_value(&graph.dfg_label_stats).unwrap();
    let object = stats.as_object_mut().unwrap();
    assert_eq!(
        object.remove("dfg_label_nameonly_builtin_callback"),
        Some(json!(0))
    );
    // `dfg_loop_plan` (#693/#697 slice 2) is JS/TS/TSX loop-plan telemetry: empty for every Go receipt.
    // `dfg_props` (lane 3 S2b) is JS/TS/TSX props-binding telemetry, empty for every Go receipt.
    object.retain(|k, _| !k.starts_with("dfg_recall_") && k != "dfg_loop_plan" && k != "dfg_props");
    let mut sub = |key: &str, n: u64| {
        let v = object.get_mut(key).unwrap();
        *v = json!(v.as_u64().unwrap() - n);
    };
    for (e, l) in graph.dfg.labels() {
        if !is_recall(&e.from, &e.to) {
            continue;
        }
        if l.is_exact() {
            sub("dfg_label_exact", 1);
            if e.to.line <= e.from.line {
                sub("dfg_label_loop_carried", 1);
            }
        } else if l == FlowConfidence::NameOnly(FlowDoubt::SameLine) {
            sub("dfg_label_nameonly_sameline", 1);
        } else {
            sub("dfg_label_nameonly_cfg_incomplete", 1);
        }
    }
    stats
}

/// Availability rows without the recall lane's per-owner status.
pub(super) fn availability(graph: &CodePropertyGraph) -> Value {
    let mut all = serde_json::to_value(graph.dfg.rd_function_stats()).unwrap();
    for file in all.as_object_mut().unwrap().values_mut() {
        let file = file.as_object_mut().unwrap();
        file.remove("recall");
        // The per-file loop-plan counters (#693/#697 slice 2): empty for every Go file.
        assert_eq!(file.remove("loop_plan"), Some(json!({})));
    }
    all
}

/// Uses that exist only as recall endpoints: S2 creates a Use at a call
/// receiver's span (`cmd.Run()`) when, and only when, a recall edge is
/// admitted into it. A Use that also ends a non-recall edge is pre-existing
/// and stays. Compare existing populations with these removed.
pub(super) fn recall_only_uses(dfg: &prism::data_flow::DataFlowGraph) -> Vec<VarLocation> {
    let ordinary: std::collections::BTreeSet<_> = dfg
        .edges()
        .iter()
        .filter(|e| !is_recall(&e.from, &e.to))
        .map(|e| (e.to.line, e.to.start_byte, e.to.path.clone()))
        .collect();
    let recall: std::collections::BTreeSet<_> = dfg
        .edges()
        .iter()
        .filter(|e| is_recall(&e.from, &e.to))
        .map(|e| (e.to.line, e.to.start_byte, e.to.path.clone()))
        .collect();
    dfg.uses()
        .flat_map(|(_, v)| v.to_vec())
        .filter(|u| {
            let key = (u.line, u.start_byte, u.path.clone());
            !(recall.contains(&key) && !ordinary.contains(&key))
        })
        .collect()
}

/// #1187 removes three write-only target pairs from these historical receipts.
pub(super) fn without_literal_write_targets(mut receipt: Value) -> Value {
    let (defs, use_line, use_byte): (&[u64], u64, u64) = match receipt["file"].as_str() {
        Some("09_closure_writer_before.go") => (&[8], 6, 75),
        Some("nested_callable.go") => (&[2, 12], 7, 121),
        _ => return receipt,
    };
    for field in ["edges", "labels"] {
        let rows = receipt[field].as_array_mut().unwrap();
        let before = rows.len();
        rows.retain(|row| {
            !(row[0]["function"] == "f"
                && row[0]["path"] == json!({"base": "x", "fields": []})
                && row[0]["line"]
                    .as_u64()
                    .is_some_and(|line| defs.contains(&line))
                && row[1]["line"] == use_line
                && row[1]["start_byte"] == use_byte)
        });
        assert_eq!(
            before - rows.len(),
            defs.len(),
            "missing historical {field}"
        );
    }
    let count = defs.len() as u64;
    let stats = &mut receipt["stats"];
    let incomplete = &mut stats["dfg_label_nameonly_cfg_incomplete"];
    *incomplete = json!(incomplete.as_u64().unwrap() - count);
    for field in ["stats", "availability"] {
        let pruned = &mut receipt[field]["dfg_pruned_write_only"];
        *pruned = json!(pruned.as_u64().unwrap() + count);
    }
    receipt
}
