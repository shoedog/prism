//! S4W: Python weaken-only relabel (`reaching/py_weaken.rs`). Rows are copied from the py-dfg
//! matrix and the S4W probe (`tests/fixtures/py_weaken/`). A target moves `exact` or `killed` to
//! `nameonly/cfg_incomplete`; a control keeps its label. Label-only: no key appears or disappears.
use super::*;
use crate::ast::ParsedFile;
use crate::data_flow::test_support::label_snapshot;
use crate::languages::Language;
use std::collections::BTreeMap;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/py_weaken");

/// `owner:path@def_line->path@use_line` -> label, for every label key of the file.
fn labels_of(name: &str, source: &str, language: Language) -> BTreeMap<String, String> {
    let file = ParsedFile::parse(name, source, language).unwrap();
    let cpg = CodePropertyGraph::build(&BTreeMap::from([(name.to_string(), file)]));
    let mut rows = BTreeMap::new();
    for ((from, to), label) in label_snapshot(&cpg.dfg) {
        let row = format!(
            "{}:{}@{}->{}@{}",
            from.function, from.path, from.line, to.path, to.line
        );
        let label = format!("{label:?}");
        rows.entry(row)
            .and_modify(|l: &mut String| *l = format!("{l}|{label}"))
            .or_insert(label);
    }
    rows
}

fn fixture(name: &str) -> BTreeMap<String, String> {
    let path = format!("{DIR}/{name}");
    labels_of(
        name,
        &std::fs::read_to_string(&path).unwrap(),
        Language::Python,
    )
}

fn label<'a>(rows: &'a BTreeMap<String, String>, row: &str) -> &'a str {
    rows.get(row)
        .unwrap_or_else(|| panic!("no label key {row}; keys: {:#?}", rows.keys()))
}

const CFG: &str = "NameOnly(CfgIncomplete)";

fn is_killed(label: &str) -> bool {
    label.starts_with("NameOnly(Killed")
}

/// The nine matrix targets and the three probe targets (S4W-SPEC section 3).
const TARGETS: &[(&str, &str)] = &[
    ("cf_loops.py", "lp03:r@16->r@23"),
    ("cf_loops.py", "lp05:r@35->r@43"),
    ("cf_loops.py", "lp10:r@82->r@87"),
    ("cf_loops.py", "lp10:r@84->r@87"),
    ("st_misc.py", "mi16:x@103->x@108"),
    ("cf_loops.py", "lp11:r@91->r@96"),
    ("probe.py", "p09:i@84->i@89"),
    ("cf_if.py", "if03:x@17->x@24"),
    ("probe.py", "p01:x@2->x@7"),
    ("cf_if.py", "if11:x@85->x@90"),
    ("probe.py", "p06:x@53->x@58"),
    ("cf_try.py", "tr09:x@118->x@123"),
];

#[test]
fn targets_move_to_cfg_incomplete() {
    let mut wrong = Vec::new();
    for (file, row) in TARGETS {
        let rows = fixture(file);
        let got = label(&rows, row);
        if got != CFG {
            wrong.push(format!("{file} {row}: {got}"));
        }
    }
    assert!(wrong.is_empty(), "targets not moved: {wrong:#?}");
}

/// Controls (S4W-SPEC section 3): rd_oracle-true labels, and out-of-scope rows that keep today's
/// label (try/with K3-K4, match K5, walrus K6, the KB known limit `p03 r 24->28`). An owner listed
/// whole (`lp08`, `tr01`, `tr04`, `tr07`, `tr10`, `tr12`, `wa02`, `wa04`, `wa06`, `co13`) has
/// every key here.
const CONTROLS: &[(&str, &str, &str)] = &[
    ("cf_if.py", "if01:x@2->x@5", "Exact"),
    ("cf_if.py", "if01:x@4->x@5", "Exact"),
    ("cf_if.py", "if02:x@10->x@13", "Exact"),
    ("cf_if.py", "if02:x@12->x@13", "Exact"),
    ("cf_if.py", "if06:x@40->x@46", "Exact"),
    ("cf_if.py", "if06:x@43->x@46", "Exact"),
    ("cf_if.py", "if06:x@45->x@46", "Exact"),
    ("cf_if.py", "if07:x@52->x@53", "Exact"),
    ("cf_if.py", "if07:x@54->x@55", "Exact"),
    (
        "cf_if.py",
        "if08:x@59->x@64",
        "NameOnly(Killed { kill_line: 63 })",
    ),
    ("cf_if.py", "if08:x@63->x@64", "Exact"),
    (
        "cf_if.py",
        "if12:x@95->x@100",
        "NameOnly(Killed { kill_line: 97 })",
    ),
    ("cf_if.py", "if12:x@97->x@100", "Exact"),
    ("cf_if.py", "if12:x@99->x@100", "Exact"),
    ("cf_if.py", "if03:x@19->x@24", "Exact"),
    ("cf_if.py", "if11:x@89->x@90", "Exact"),
    ("cf_loops.py", "lp01:t@2->t@4", "Exact"),
    ("cf_loops.py", "lp01:t@2->t@5", "Exact"),
    ("cf_loops.py", "lp01:t@4->t@5", "Exact"),
    ("cf_loops.py", "lp04:i@27->i@28", "Exact"),
    ("cf_loops.py", "lp04:i@27->i@29", "Exact"),
    ("cf_loops.py", "lp04:i@27->i@30", "Exact"),
    ("cf_loops.py", "lp04:i@29->i@28", "Exact"),
    ("cf_loops.py", "lp04:i@29->i@30", "Exact"),
    ("cf_loops.py", "lp06:r@47->r@52", "Exact"),
    ("cf_loops.py", "lp06:r@51->r@52", "Exact"),
    ("cf_loops.py", "lp08:r@64->r@70", "Exact"),
    ("cf_loops.py", "lp08:r@66->r@69", "Exact"),
    ("cf_loops.py", "lp08:r@66->r@70", "Exact"),
    ("cf_loops.py", "lp08:r@68->r@69", "Exact"),
    ("cf_loops.py", "lp08:r@68->r@70", "Exact"),
    ("cf_loops.py", "lp08:xs@63->xs@65", "Exact"),
    ("cf_loops.py", "lp08:ys@63->ys@67", "Exact"),
    ("cf_loops.py", "lp09:r@74->r@78", "Exact"),
    ("cf_loops.py", "lp03:r@22->r@23", "Exact"),
    ("cf_loops.py", "lp05:r@42->r@43", "Exact"),
    ("cf_loops.py", "lp10:r@86->r@87", "Exact"),
    ("st_misc.py", "mi16:x@107->x@108", "Exact"),
    ("cf_loops.py", "lp11:r@91->r@93", "Exact"),
    ("cf_loops.py", "lp11:r@93->r@94", "Exact"),
    ("cf_loops.py", "lp11:r@93->r@96", "Exact"),
    ("probe.py", "p04:buf@32->buf@38", "Exact"),
    ("probe.py", "p04:buf@37->buf@38", "Exact"),
    ("probe.py", "p05:r@42->r@49", "Exact"),
    ("probe.py", "p08:r@72->r@80", "Exact"),
    (
        "probe.py",
        "p02:x@11->x@18",
        "NameOnly(Killed { kill_line: 13 })",
    ),
    (
        "cf_try.py",
        "tr09:x@116->x@123",
        "NameOnly(Killed { kill_line: 118 })",
    ),
    ("cf_try.py", "tr09:x@120->x@123", "Exact"),
    (
        "cf_try.py",
        "tr08:x@105->x@109",
        "NameOnly(Killed { kill_line: 107 })",
    ),
    ("cf_try.py", "tr01:c@23->c@27", "Exact"),
    ("cf_try.py", "tr01:x@24->x@30", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr01:x@24->x@31", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr01:x@26->x@30", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr01:x@26->x@31", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr01:x@28->x@30", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr01:x@28->x@31", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr04:c@56->c@59", "Exact"),
    ("cf_try.py", "tr04:x@57->x@64", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr04:x@57->x@65", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr04:x@60->x@64", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr04:x@60->x@65", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr04:x@62->x@64", "Exact"),
    ("cf_try.py", "tr04:x@62->x@65", "Exact"),
    ("cf_try.py", "tr07:c@88->c@92", "Exact"),
    ("cf_try.py", "tr07:x@89->x@96", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@89->x@98", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@91->x@96", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@91->x@98", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@94->x@96", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@94->x@98", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@97->x@96", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr07:x@97->x@98", "Exact"),
    ("cf_try.py", "tr10:c@126->c@129", "Exact"),
    ("cf_try.py", "tr10:x@127->x@131", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr10:x@127->x@132", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr10:x@129->x@131", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr10:x@129->x@132", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:c@148->c@151", "Exact"),
    ("cf_try.py", "tr12:x@149->x@157", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:x@149->x@158", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:x@152->x@157", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:x@152->x@158", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:x@154->x@157", "NameOnly(CfgIncomplete)"),
    ("cf_try.py", "tr12:x@154->x@158", "NameOnly(CfgIncomplete)"),
    (
        "cf_try.py",
        "wi02:x@173->x@176",
        "NameOnly(Killed { kill_line: 175 })",
    ),
    (
        "cf_try.py",
        "wi05:x@199->x@203",
        "NameOnly(Killed { kill_line: 201 })",
    ),
    (
        "cf_match.py",
        "ma06:x@64->x@70",
        "NameOnly(Killed { kill_line: 67 })",
    ),
    ("sc_walrus.py", "wa02:a@8->a@10", "Exact"),
    ("sc_walrus.py", "wa02:c@8->c@10", "Exact"),
    ("sc_walrus.py", "wa02:x@10->x@11", "Exact"),
    ("sc_walrus.py", "wa02:x@10->x@12", "Exact"),
    ("sc_walrus.py", "wa02:x@9->x@10", "Exact"),
    (
        "sc_walrus.py",
        "wa02:x@9->x@11",
        "NameOnly(Killed { kill_line: 10 })",
    ),
    (
        "sc_walrus.py",
        "wa02:x@9->x@12",
        "NameOnly(Killed { kill_line: 10 })",
    ),
    ("sc_walrus.py", "wa04:a@22->a@24", "Exact"),
    ("sc_walrus.py", "wa04:c@22->c@24", "Exact"),
    ("sc_walrus.py", "wa04:x@23->x@24", "Exact"),
    (
        "sc_walrus.py",
        "wa04:x@23->x@25",
        "NameOnly(Killed { kill_line: 24 })",
    ),
    ("sc_walrus.py", "wa04:x@24->x@25", "Exact"),
    ("sc_walrus.py", "wa06:a@34->a@36", "Exact"),
    ("sc_walrus.py", "wa06:c@34->c@36", "Exact"),
    ("sc_walrus.py", "wa06:x@35->x@36", "Exact"),
    (
        "sc_walrus.py",
        "wa06:x@35->x@37",
        "NameOnly(Killed { kill_line: 36 })",
    ),
    ("sc_walrus.py", "wa06:x@36->x@37", "Exact"),
    (
        "sc_comp.py",
        "co13:acc@79->acc@80",
        "NameOnly(Killed { kill_line: 80 })",
    ),
    ("sc_comp.py", "co13:acc@79->acc@81", "Exact"),
    (
        "sc_comp.py",
        "co13:acc@80->acc@81",
        "NameOnly(Killed { kill_line: 80 })",
    ),
    ("sc_comp.py", "co13:xs@78->xs@80", "Exact"),
    (
        "probe.py",
        "p03:r@24->r@28",
        "NameOnly(Killed { kill_line: 27 })",
    ),
];

#[test]
fn controls_keep_their_labels() {
    let mut wrong = Vec::new();
    for (file, row, want) in CONTROLS {
        let rows = fixture(file);
        let got = label(&rows, row);
        if got != *want {
            wrong.push(format!("{file} {row}: {got}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "controls moved: {wrong:#?}");
}

#[test]
#[ignore = "manual: print every label of the S4W fixtures"]
fn dump_fixture_labels() {
    for name in [
        "cf_if.py",
        "cf_loops.py",
        "cf_try.py",
        "st_misc.py",
        "probe.py",
        "cf_match.py",
        "sc_walrus.py",
        "sc_comp.py",
    ] {
        for (row, label) in fixture(name) {
            eprintln!("{name}\t{row}\t{label}");
        }
    }
}
