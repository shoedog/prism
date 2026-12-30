//! Go's blank name has no value; all remaining occurrences retain exact spans and labels.
use crate::common::*;
use prism::data_flow::VarLocation;
use serde_json::{json, Value};

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!("../fixtures/go_blank/cases.json")).unwrap()
}

fn graph(case: &Value) -> DataFlowGraph {
    let language = match case["language"].as_str().unwrap() {
        "Go" => Language::Go,
        "Python" => Language::Python,
        "JavaScript" => Language::JavaScript,
        _ => unreachable!(),
    };
    let file = case["file"].as_str().unwrap();
    let source = case["source"].as_str().unwrap();
    let parsed = ParsedFile::parse(file, source, language).unwrap();
    DataFlowGraph::build(&BTreeMap::from([(file.to_owned(), parsed)]))
}

// Field-write recall (#639) adds `Def(p.f) -> Use(prefix)` edges and a per-owner `recall` stats row after this
// population was captured; compare the pre-recall view, as the other frozen Go receipts do (`recall_frozen.rs`).
fn snapshot(dfg: &DataFlowGraph) -> Value {
    let kept =
        |e: &prism::data_flow::FlowEdgeRef<'_>| !super::recall_frozen::is_recall(&e.from, &e.to);
    let mut stats = serde_json::to_value(dfg.rd_function_stats()).unwrap();
    for file in stats.as_object_mut().unwrap().values_mut() {
        let file = file.as_object_mut().unwrap();
        file.remove("recall");
        // The per-file loop-plan counters (#693/#697 slice 2) are JS/TS/TSX telemetry, empty here.
        assert_eq!(file.remove("loop_plan"), Some(serde_json::json!({})));
    }
    let locations = |defs: bool| -> Vec<VarLocation> {
        if defs {
            dfg.defs().flat_map(|(_, v)| v.to_vec()).collect()
        } else {
            super::recall_frozen::recall_only_uses(dfg)
        }
    };
    json!({
        "defs": locations(true),
        "uses": locations(false),
        "edges": dfg.edges().iter().filter(|e| kept(e)).map(|e| e.to_owned()).collect::<Vec<_>>(),
        "labels": dfg.labels().filter(|(e, _)| kept(e)).map(|(e, label)| (e.to_owned(), label)).collect::<Vec<_>>(),
        "stats": stats,
    })
}

fn nonblank(snapshot: &Value) -> Value {
    let mut out = snapshot.clone();
    for field in ["defs", "uses", "edges", "labels"] {
        out[field].as_array_mut().unwrap().retain(|row| {
            let blank = |loc: &Value| loc["path"]["base"] == "_";
            match field {
                "defs" | "uses" => !blank(row),
                "edges" => !blank(&row["from"]) && !blank(&row["to"]),
                "labels" => !blank(&row[0]["from"]) && !blank(&row[0]["to"]),
                _ => unreachable!(),
            }
        });
    }
    // Prune telemetry counts producer candidates; removing blank candidates may lower it.
    for stats in out["stats"].as_object_mut().unwrap().values_mut() {
        for field in [
            "dfg_pruned_write_only",
            "dfg_pruned_scope",
            "dfg_pruned_dominated",
            "dfg_pruned_order",
        ] {
            stats.as_object_mut().unwrap().remove(field);
        }
    }
    out
}

/// Takes the definition of the formal `x` and its edges out of the snapshot: since #1259 a formal
/// that is read only through its fields has them, and the frozen graph is older.
fn take_field_only_formal(name: &str, snapshot: &mut Value) {
    let edges = match name {
        "field_rhs" => 3,
        "blank_field_control" => 1,
        _ => return,
    };
    let formal = |loc: &Value| loc["path"] == json!({"base": "x", "fields": []});
    let take = |snapshot: &mut Value, field: &str, gone: &dyn Fn(&Value) -> bool| {
        let rows = snapshot[field].as_array_mut().unwrap();
        let (taken, kept) = std::mem::take(rows).into_iter().partition(|row| gone(row));
        *rows = kept;
        let taken: Vec<Value> = taken;
        taken
    };
    let defs = take(snapshot, "defs", &|row| formal(row));
    assert_eq!(defs.len(), 1, "{name}: the definition of the formal");
    let added = take(snapshot, "edges", &|row| row["from"] == defs[0]);
    assert_eq!(added.len(), edges, "{name}: edges of the formal");
    let labels = take(snapshot, "labels", &|row| row[0]["from"] == defs[0]);
    let labelled: Vec<&Value> = labels.iter().map(|row| &row[0]).collect();
    assert_eq!(labelled, added.iter().collect::<Vec<_>>(), "{name}: labels");
    // Each edge records its read once more in the list of uses.
    let uses = snapshot["uses"].as_array_mut().unwrap();
    for edge in &added {
        assert_eq!(edge["to"]["path"], json!({"base": "x", "fields": ["f"]}));
        let same = |row: &&Value| **row == edge["to"];
        assert_eq!(uses.iter().filter(same).count(), 2, "{name}: repeated use");
        let last = uses.iter().rposition(|row| *row == edge["to"]).unwrap();
        uses.remove(last);
    }
}

fn check(name: &str) {
    let all = cases();
    let case = all.iter().find(|c| c["name"] == name).unwrap();
    let dfg = graph(case);
    let mut actual = snapshot(&dfg);
    take_field_only_formal(name, &mut actual);
    let baseline: Value =
        serde_json::from_str(include_str!("../fixtures/go_blank/base.json")).unwrap();
    if case["language"] == "Go" {
        // Check every collection, including labels and both endpoints; compare bytes because
        // VarLocation Eq deliberately ignores start/end byte positions.
        let filtered = nonblank(&actual);
        let mut failures = Vec::new();
        for field in ["defs", "uses", "edges", "labels"] {
            if actual[field] != filtered[field] {
                failures.push(format!("blank {field}"));
            }
        }
        // Explicit base-captured twins are the only additional allowed removals.
        // Match the full location value so a real def on the same line survives.
        let twins: Value =
            serde_json::from_str(include_str!("../fixtures/go_blank/twin_defs.json")).unwrap();
        let removed = twins[name].as_array().cloned().unwrap_or_default();
        let mut expected = nonblank(&super::signature_reads::without_signature_reads_of(
            case["file"].as_str().unwrap(),
            baseline[name].clone(),
        ));
        for def in &removed {
            assert!(expected["defs"].as_array().unwrap().contains(def));
            if actual["defs"].as_array().unwrap().contains(def) {
                failures.push(format!("blank-derived twin def at {}", def["line"]));
            }
        }
        for field in ["defs", "edges", "labels"] {
            let twin_row = |row: &Value| match field {
                "defs" => removed.contains(row),
                "edges" => removed.contains(&row["from"]) || removed.contains(&row["to"]),
                "labels" => removed.contains(&row[0]["from"]) || removed.contains(&row[0]["to"]),
                _ => unreachable!(),
            };
            if actual[field].as_array().unwrap().iter().any(twin_row) {
                failures.push(format!("blank-derived twin {field}"));
            }
            expected[field]
                .as_array_mut()
                .unwrap()
                .retain(|row| !twin_row(row));
        }
        if filtered != expected {
            failures.push("nonblank population changed".to_owned());
        }
        assert!(failures.is_empty(), "{name}: {}", failures.join(", "));
    } else {
        assert_eq!(actual, baseline[name], "{name}: language control changed");
        // Recall (#639) is Go-only: a non-Go control has no recall edge and only empty recall rows.
        assert!(!dfg
            .edges()
            .iter()
            .any(|e| super::recall_frozen::is_recall(&e.from, &e.to)));
        let stats = serde_json::to_value(dfg.rd_function_stats()).unwrap();
        for file in stats.as_object().unwrap().values() {
            assert_eq!(
                file["recall"],
                serde_json::json!([[], [], []]),
                "{name}: non-Go recall row"
            );
        }
        // The stored bytes were re-captured with the recall stats row present (empty for non-Go).
        let encoded = bincode::serialize(&dfg).unwrap();
        let expected: Vec<u8> =
            serde_json::from_value(baseline[format!("{name}_bytes")].clone()).unwrap();
        assert_eq!(encoded, expected, "{name}: serialized graph changed");
        let decoded: DataFlowGraph = bincode::deserialize(&encoded).unwrap();
        assert_eq!(
            snapshot(&decoded),
            actual,
            "{name}: serialized graph round trip"
        );
        assert!(!dfg
            .all_defs_of(case["file"].as_str().unwrap(), "_")
            .is_empty());
        assert!(dfg.edges().iter().any(|e| e.from.path.base == "_"));
    }
}

macro_rules! fixtures {
    ($($name:ident),* $(,)?) => {$(#[test] fn $name() { check(stringify!($name)); })*};
}
fixtures!(
    discard_call,
    short_declaration,
    multi_assignment,
    range_value,
    range_assignment,
    range_map,
    range_both_assignment,
    select_assignment,
    select_declaration,
    var_inferred,
    var_typed,
    var_grouped,
    const_iota,
    package_assertion,
    parameter,
    grouped_parameter,
    variadic_parameter,
    receiver,
    pointer_receiver,
    named_results,
    multi_swap,
    literal_parameter,
    literal_body,
    field_rhs,
    plain_rhs,
    if_initializer,
    switch_initializer,
    loop_init_post,
    comma_ok,
    type_assertion,
    named_controls,
    blank_field_control,
    blank_import_control,
    invalid_blank_read,
    invalid_blank_field,
    invalid_blank_update,
    python_underscore,
    javascript_underscore,
);

#[test]
fn cpg_dataflow_endpoints() {
    use petgraph::visit::EdgeRef;
    use prism::cpg::{CpgEdge, CpgNode};
    let mut failures = Vec::new();
    for case in cases().iter().filter(|c| c["language"] == "Go") {
        let cpg = build_cpg(
            case["file"].as_str().unwrap(),
            case["source"].as_str().unwrap(),
            Language::Go,
        );
        for edge in cpg
            .graph
            .edge_references()
            .filter(|e| matches!(e.weight(), CpgEdge::DataFlow(_)))
        {
            for node in [edge.source(), edge.target()] {
                if matches!(cpg.node(node), CpgNode::Variable { path, .. } if path.base == "_") {
                    failures.push(case["name"].as_str().unwrap().to_owned());
                }
            }
        }
    }
    failures.sort();
    failures.dedup();
    assert!(
        failures.is_empty(),
        "blank CPG DataFlow endpoints: {failures:?}"
    );
}

// Preserve the historical branch/join receipts. Subtract only six pinned blank
// twins from expectations; actual output is always compared without filtering.
pub(super) fn expected_without_blank_twins(mut receipt: Value) -> Value {
    let twins: Value =
        serde_json::from_str(include_str!("../fixtures/go_blank/receipt_twins.json")).unwrap();
    let Some(defs) = twins[receipt["file"].as_str().unwrap()].as_array() else {
        return receipt;
    };
    let twin_row = |row: &Value| defs.contains(&row[0]) || defs.contains(&row[1]);
    let removed_labels: Vec<_> = receipt["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| twin_row(row))
        .cloned()
        .collect();
    for field in ["edges", "labels"] {
        if let Some(rows) = receipt[field].as_array_mut() {
            rows.retain(|row| !twin_row(row));
        }
    }
    if let Some(stats) = receipt["stats"].as_object_mut() {
        for row in removed_labels {
            let counter = match row[2]["NameOnly"].as_str() {
                Some("CfgIncomplete") => "dfg_label_nameonly_cfg_incomplete",
                Some("AliasUnstable") => "dfg_label_nameonly_alias_unstable",
                other => panic!("unexpected pinned twin label: {other:?}"),
            };
            let count = stats[counter].as_u64().unwrap();
            stats[counter] = json!(count.checked_sub(1).unwrap());
        }
    }
    receipt
}
