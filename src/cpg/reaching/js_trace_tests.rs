use super::{publish, rows, FileTrace, Published};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::reaching::{RdOutcome, RdResult, RdUnavailable};
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{FlowEdge, VarAccessKind, VarLocation};
use crate::languages::Language;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SOURCE: &str = "function f() {\n  let x = 1;\n  rx(x);\n}\n";

fn end(line: usize, name: &str, byte: usize, kind: VarAccessKind) -> VarLocation {
    VarLocation {
        file: "m.js".to_owned(),
        function: "f".to_owned(),
        function_start_line: 1,
        line,
        path: AccessPath::from_expr(name),
        start_byte: byte,
        end_byte: byte + 1,
        kind,
    }
}

fn edge(from: &str, to: &str) -> FlowEdge {
    let def = SOURCE.find("x = 1").unwrap();
    let read = SOURCE.find("x);").unwrap();
    FlowEdge {
        from: end(2, from, def, VarAccessKind::Def),
        to: end(3, to, read, VarAccessKind::Use),
    }
}

fn parsed(source: &str) -> ParsedFile {
    ParsedFile::parse("m.js", source, Language::JavaScript).unwrap()
}

fn lines(source: &str, edges: &[FlowEdge], outcome: &RdOutcome) -> Vec<Value> {
    let parsed = parsed(source);
    let function = parsed.all_functions().into_iter().next().unwrap();
    let mut published = Published::new();
    if let RdOutcome::Available(result) = outcome {
        for ((from, to), &label) in &result.labels {
            publish(
                &mut published,
                (&from.function, from.function_start_line),
                &from.path.base,
                from.start_byte,
                &to.path.base,
                to.line,
                label,
            );
        }
    }
    let mut text = String::new();
    rows(&parsed, function, edges, &[], outcome).render(&published, &mut text);
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn stored(label: FlowConfidence) -> RdOutcome {
    let edge = edge("x", "x");
    RdOutcome::Available(RdResult {
        labels: BTreeMap::from([((edge.from, edge.to), label)]),
        exact_labels: BTreeMap::new(),
        loop_carried_edges: BTreeSet::new(),
        reaching_edges: BTreeSet::new(),
        recall: Default::default(),
    })
}

#[test]
fn a_certified_function_has_its_graph_and_one_row_per_pair() {
    let cut = FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: 2 });
    let edges = [edge("x", "x"), edge("x", "x"), edge("x.y", "x")];
    let got = lines(SOURCE, &edges, &stored(cut));
    let span = [0, SOURCE.trim_end().len()];
    assert_eq!(
        got,
        [
            json!({
                "file": "m.js", "owner": span, "refused": null, "solver": "available",
                "nodes": [[21, 26], [30, 36]],
                "edges": [["entry", [21, 26]], [[21, 26], [30, 36]]],
            }),
            json!({
                "file": "m.js", "owner": span, "pair": ["x", 21, 3],
                "failed": null, "graph": "exact", "today": "killed",
            }),
        ]
    );
}

#[test]
fn a_pair_of_two_names_gives_way_to_the_pair_of_one_name() {
    let unavailable = RdOutcome::Unavailable(RdUnavailable::NoCfgEdges);
    let alone = lines(SOURCE, &[edge("x", "y")], &unavailable);
    assert_eq!(alone[1]["failed"], "other_name");
    assert_eq!(alone[1]["graph"], Value::Null);
    for edges in [
        [edge("x", "y"), edge("x", "x")],
        [edge("x", "x"), edge("x", "y")],
    ] {
        let got = lines(SOURCE, &edges, &unavailable);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1]["graph"], "exact");
        assert_eq!(got[1]["today"], "no_edge");
    }
}

#[test]
fn a_refused_function_has_its_reason_and_no_graph() {
    let source = "function f() {\n  for (;;) {}\n}\n";
    for (reason, solver) in [
        (
            RdUnavailable::DefinitionsCapExceeded { actual: 3000 },
            "definitions_cap",
        ),
        (
            RdUnavailable::StatementLinesCapExceeded { actual: 5000 },
            "statement_lines_cap",
        ),
        (RdUnavailable::NoCfgEdges, "no_cfg_edges"),
    ] {
        let got = lines(source, &[], &RdOutcome::Unavailable(reason));
        let row = json!({
            "file": "m.js", "owner": [0, source.trim_end().len()], "refused": "loop", "solver": solver,
        });
        assert_eq!(got, [row]);
    }
}

#[test]
fn without_the_switch_nothing_is_written() {
    // The switch is off in the test process; the CLI test turns it on.
    assert!(FileTrace::new(&parsed(SOURCE)).is_none());
}
