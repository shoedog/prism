//! #1310: a Go parameter list declares its names, it does not read them.
//!
//! The historical receipts hold the pairs into a signature line that main made. Each is named
//! here and taken out, so a row that goes or stays without being named still fails its test.
use serde_json::{json, Value};

/// Fixture file, the lines of the writes, the removed edge rows (a repeated row counts) and
/// the removed labels.
#[rustfmt::skip]
const REMOVED: &[(&str, &[u64], usize, usize)] = &[
    ("00_write_only_lines.go", &[5, 6, 7], 3, 3),
    ("02_case_dollar_only.go", &[7, 10], 2, 2),
    ("14_field_path_not_dominating.go", &[6], 1, 1),
    ("19_loop_carried_child_window.go", &[3, 6], 2, 2),
    ("20_fallthrough.go", &[5, 14, 17], 3, 3),
    ("acyclic_defer.go", &[9], 1, 1),
    ("alias_header_expr.go", &[5], 1, 1),
    ("alias_header_if.go", &[4], 1, 1),
    ("alias_header_type.go", &[6], 1, 1),
    ("case_value_loop.go", &[4, 7], 2, 2),
    ("case_value_second.go", &[4, 7], 2, 2),
    ("condition_expr_assign.go", &[4], 1, 1),
    ("condition_expr_short.go", &[4], 2, 1),
    ("condition_if_assign.go", &[4], 1, 1),
    ("condition_if_short.go", &[4], 2, 1),
    ("condition_type_assign.go", &[4], 1, 1),
    ("condition_type_short.go", &[4], 2, 1),
    ("control_header_expr.go", &[3, 5], 3, 2),
    ("control_header_if.go", &[3, 4], 3, 2),
    ("control_header_type.go", &[3, 6], 3, 2),
    ("control_multi.go", &[5], 2, 1),
    ("control_overwrite.go", &[4], 1, 1),
    ("control_shadow_short.go", &[4], 2, 1),
    ("control_shadow_var_init.go", &[4], 1, 1),
    ("control_shadow_var_plain.go", &[4], 1, 1),
    ("cyclic_defer.go", &[7], 1, 1),
    ("cyclic_goto.go", &[6], 1, 1),
    ("defer_exit.go", &[5, 11], 2, 2),
    ("edge_cases.go", &[7, 11, 18, 20, 27, 29, 39, 41], 8, 8),
    ("else_if.go", &[4, 6, 8], 3, 3),
    ("else_if_kill.go", &[4, 6, 8], 3, 3),
    ("else_if_newline.go", &[4, 7, 9], 3, 3),
    ("expr.go", &[5, 7], 2, 2),
    ("expr_empty.go", &[6], 1, 1),
    ("expr_init.go", &[5, 7], 2, 2),
    ("expr_multi.go", &[5, 7], 2, 2),
    ("expr_no_default.go", &[5], 1, 1),
    ("fallthrough.go", &[5], 1, 1),
    ("fallthrough_comment.go", &[5], 1, 1),
    ("fallthrough_empty_next.go", &[5, 9], 2, 2),
    ("if_empty_else.go", &[4], 1, 1),
    ("if_empty_then.go", &[5], 1, 1),
    ("if_init.go", &[4, 6], 2, 2),
    ("if_killed.go", &[11, 13], 2, 2),
    ("if_no_else.go", &[4], 1, 1),
    ("init_expr_assign_0.go", &[4], 1, 1),
    ("init_expr_assign_1.go", &[4], 1, 1),
    ("init_expr_short_0.go", &[4], 2, 1),
    ("init_expr_short_1.go", &[4], 2, 1),
    ("init_if_assign_0.go", &[4], 1, 1),
    ("init_if_assign_1.go", &[4], 1, 1),
    ("init_if_short_0.go", &[4], 2, 1),
    ("init_if_short_1.go", &[4], 2, 1),
    ("init_shadow.go", &[3, 5, 7], 4, 3),
    ("init_type_assign_0.go", &[4], 1, 1),
    ("init_type_assign_1.go", &[4], 1, 1),
    ("init_type_short_0.go", &[4], 2, 1),
    ("init_type_short_1.go", &[4], 2, 1),
    ("jumps.go", &[4, 8, 16, 25, 27, 36, 38, 48, 50, 58, 60, 69, 71, 73, 83, 85, 96, 98, 109, 111, 122, 124, 131, 135, 141, 142, 164], 27, 27),
    ("k21.go", &[4, 10], 2, 2),
    ("killed.go", &[4, 6], 2, 2),
    ("multi_assignment.go", &[3, 4], 2, 2),
    ("multi_swap.go", &[4, 5], 2, 2),
    ("multiline_init.go", &[6, 8], 2, 2),
    ("nested_callable.go", &[12], 1, 1),
    ("parameter_reuse.go", &[3, 6], 3, 2),
    ("plain_else.go", &[4, 6], 2, 2),
    ("round2.go", &[8, 18, 22, 33, 37, 47, 52, 61, 69, 79, 82, 94, 101, 110, 116, 126], 16, 16),
    ("select_dead_def.go", &[4], 1, 1),
    ("select_default_only.go", &[5], 1, 1),
    ("select_empty_case.go", &[6], 1, 1),
    ("select_killed.go", &[7, 9], 2, 2),
    ("select_no_default.go", &[5], 1, 1),
    ("select_receive.go", &[5, 7], 2, 2),
    ("select_receive_assignment.go", &[5, 7], 2, 2),
    ("select_receive_declaration.go", &[6, 8], 2, 2),
    ("select_send.go", &[5, 7], 2, 2),
    ("sibling_kill.go", &[3, 6, 9], 3, 3),
    ("switch_killed.go", &[12, 14], 2, 2),
    ("tagless.go", &[5, 7], 2, 2),
    ("terminal_expr_assign.go", &[4], 1, 1),
    ("terminal_expr_short.go", &[4], 2, 1),
    ("terminal_if_assign.go", &[4], 1, 1),
    ("terminal_if_short.go", &[4], 2, 1),
    ("terminal_type_assign.go", &[4], 1, 1),
    ("terminal_type_short.go", &[4], 2, 1),
    ("type.go", &[5, 7], 2, 2),
    ("type_alias.go", &[6, 8], 2, 2),
    ("type_empty.go", &[6], 1, 1),
    ("type_init.go", &[6, 8], 2, 2),
    ("type_multi.go", &[5, 7], 2, 2),
    ("type_nil.go", &[5, 7], 2, 2),
    ("type_no_default.go", &[5], 1, 1),
];

/// A receipt that names its file, without the removed pairs and with its counters adjusted.
pub(super) fn without_signature_reads(receipt: Value) -> Value {
    let Some(file) = receipt["file"].as_str().map(str::to_string) else {
        return receipt;
    };
    without_signature_reads_of(&file, receipt)
}

/// Both ends of an edge row or of a label row.
fn ends(row: &Value) -> (&Value, &Value) {
    if row.is_object() {
        (&row["from"], &row["to"])
    } else if row[0].get("from").is_some() {
        (&row[0]["from"], &row[0]["to"])
    } else {
        (&row[0], &row[1])
    }
}

pub(super) fn without_signature_reads_of(file: &str, mut receipt: Value) -> Value {
    let Some(&(_, writes, edges, labels)) = REMOVED.iter().find(|row| row.0 == file) else {
        return receipt;
    };
    // A removed pair ends in a Use without width on the first line of its function.
    let signature_read = |row: &Value| {
        let (from, to) = ends(row);
        to["kind"] == "Use"
            && to["start_byte"] == to["end_byte"]
            && to["line"] == to["function_start_line"]
            && writes.iter().any(|line| from["line"] == *line)
    };
    let mut reads: Vec<Value> = Vec::new();
    for (field, count) in [("edges", edges), ("labels", labels)] {
        let Some(rows) = receipt.get_mut(field).and_then(Value::as_array_mut) else {
            continue;
        };
        let before = rows.len();
        rows.retain(|row| {
            let gone = signature_read(row);
            if gone && !reads.contains(ends(row).1) {
                reads.push(ends(row).1.clone());
            }
            !gone
        });
        assert_eq!(before - rows.len(), count, "{file}: historical {field}");
    }
    // A receipt with a list of uses also loses the Use of those pairs.
    if let Some(uses) = receipt.get_mut("uses").and_then(Value::as_array_mut) {
        let before = uses.len();
        uses.retain(|row| !reads.contains(row));
        assert_eq!(before - uses.len(), reads.len(), "{file}: historical uses");
    }
    for field in ["stats", "availability"] {
        let Some(mut counters) = receipt.get_mut(field) else {
            continue;
        };
        // Some receipts hold the counters per file.
        if counters.get(file).is_some() {
            counters = &mut counters[file];
        }
        if let Some(n) = counters["dfg_pruned_write_only"].as_u64() {
            counters["dfg_pruned_write_only"] = json!(n + edges as u64);
        }
        if let Some(n) = counters["dfg_label_nameonly_cfg_incomplete"].as_u64() {
            counters["dfg_label_nameonly_cfg_incomplete"] = json!(n - labels as u64);
        }
    }
    receipt
}
