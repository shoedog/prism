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

/// The K1 targets (S4W-SPEC section 3, narrowed by the controller to K1): the matrix row, the probe
/// row, and uses of the owner's value inside a comprehension that does not bind the name (`kc3` in
/// the element, `kc4` in the first iterable, which runs in the owner's scope).
const TARGETS: &[(&str, &str)] = &[
    ("cf_if.py", "if03:x@17->x@24"),
    ("probe.py", "p01:x@2->x@7"),
    ("k1_comp.py", "kc3:x@36->x@42"),
    ("k1_comp.py", "kc4:x@48->x@55"),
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
    // The W1, W5 and K2 rows of the first S4W cut keep their base label: those classes are left to
    // the S4 design (blind read 2026-12-22: W1 7/10, W5 3/10, K2 3/6 wrong before).
    ("cf_loops.py", "lp03:r@16->r@23", "Exact"),
    ("cf_loops.py", "lp05:r@35->r@43", "Exact"),
    ("cf_loops.py", "lp10:r@82->r@87", "Exact"),
    ("cf_loops.py", "lp10:r@84->r@87", "Exact"),
    ("st_misc.py", "mi16:x@103->x@108", "Exact"),
    ("cf_loops.py", "lp11:r@91->r@96", "Exact"),
    ("probe.py", "p09:i@84->i@89", "Exact"),
    (
        "cf_if.py",
        "if11:x@85->x@90",
        "NameOnly(Killed { kill_line: 89 })",
    ),
    (
        "probe.py",
        "p06:x@53->x@58",
        "NameOnly(Killed { kill_line: 55 })",
    ),
    (
        "cf_try.py",
        "tr09:x@118->x@123",
        "NameOnly(Killed { kill_line: 120 })",
    ),
    // K1 excludes a use bound by a `for` clause of a comprehension that holds it (another scope
    // than the def; blind rows 25 and 33): the element, the `if` clause, the target itself and a
    // nested comprehension's element keep the base label.
    (
        "k1_comp.py",
        "kc1:node_id@2->node_id@8",
        "NameOnly(Killed { kill_line: 9 })",
    ),
    (
        "k1_comp.py",
        "kc1:node_id@2->node_id@9",
        "NameOnly(Killed { kill_line: 9 })",
    ),
    (
        "k1_comp.py",
        "kc1:node_id@2->node_id@12",
        "NameOnly(Killed { kill_line: 13 })",
    ),
    (
        "k1_comp.py",
        "kc1:node_id@2->node_id@13",
        "NameOnly(Killed { kill_line: 13 })",
    ),
    (
        "k1_comp.py",
        "kc2:fi@19->fi@25",
        "NameOnly(Killed { kill_line: 26 })",
    ),
    (
        "k1_comp.py",
        "kc2:fi@19->fi@26",
        "NameOnly(Killed { kill_line: 26 })",
    ),
    (
        "k1_comp.py",
        "kc2:fi@19->fi@28",
        "NameOnly(Killed { kill_line: 26 })",
    ),
    (
        "k1_comp.py",
        "kc2:fi@19->fi@29",
        "NameOnly(Killed { kill_line: 26 })",
    ),
    (
        "k1_comp.py",
        "kc5:x@60->x@67",
        "NameOnly(Killed { kill_line: 68 })",
    ),
    (
        "k1_comp.py",
        "kc5:x@60->x@68",
        "NameOnly(Killed { kill_line: 68 })",
    ),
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

type Snapshot = (
    BTreeMap<(crate::data_flow::VarLocation, crate::data_flow::VarLocation), FlowConfidence>,
    Vec<crate::data_flow::FlowEdge>,
);

/// The file's DFG labels and edges, with the pass on or off (one-thread pool: the switch is
/// thread-local).
fn snapshot(name: &str, source: &str, language: Language, off: bool) -> Snapshot {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .stack_size(64 * 1024 * 1024)
        .build()
        .unwrap()
        .install(|| {
            let file = ParsedFile::parse(name, source, language).unwrap();
            let files = BTreeMap::from([(name.to_string(), file)]);
            let build = || crate::data_flow::DataFlowGraph::build_on_current_pool(&files);
            let g = if off {
                reaching::py_weaken::with_disabled(build)
            } else {
                build()
            };
            (
                label_snapshot(&g),
                crate::data_flow::test_support::edge_snapshot(&g),
            )
        })
}

const MATRIX: [&str; 9] = [
    "cf_if.py",
    "cf_loops.py",
    "cf_match.py",
    "cf_try.py",
    "sc_comp.py",
    "sc_global.py",
    "sc_walrus.py",
    "st_misc.py",
    "k1_comp.py",
];

#[test]
fn every_python_fixture_moves_only_exact_or_killed_to_cfg_incomplete() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let files =
        crate::fixture_corpus::tree_files(&root, |p| p.extension().is_some_and(|e| e == "py"));
    assert!(files.len() >= 60, "{}", files.len());
    let mut moved = BTreeMap::<String, Vec<String>>::new();
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(path).unwrap();
        let (on, on_edges) = snapshot(&name, &source, Language::Python, false);
        let (off, off_edges) = snapshot(&name, &source, Language::Python, true);
        assert_eq!(on_edges, off_edges, "{}: edges moved", path.display());
        assert_eq!(
            on.keys().collect::<Vec<_>>(),
            off.keys().collect::<Vec<_>>(),
            "{}: label keys moved",
            path.display()
        );
        for (key, new) in &on {
            let old = off[key];
            if old == *new {
                continue;
            }
            let allowed = matches!(
                old,
                FlowConfidence::Exact | FlowConfidence::NameOnly(FlowDoubt::Killed { .. })
            ) && *new == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
            assert!(allowed, "{}: {key:?} {old:?} -> {new:?}", path.display());
            let (d, u) = key;
            moved.entry(name.clone()).or_default().push(format!(
                "{}:{}@{}->{}@{}",
                d.function, d.path, d.line, u.path, u.line
            ));
        }
    }
    // The matrix prediction (S4W-SPEC section 3, K1 only): exactly the targets move in those files.
    for file in MATRIX.iter().chain(["probe.py"].iter()) {
        let mut want: Vec<String> = TARGETS
            .iter()
            .filter(|(f, _)| f == file)
            .map(|(_, row)| row.to_string())
            .collect();
        want.sort();
        let mut got = moved.get(*file).cloned().unwrap_or_default();
        got.sort();
        assert_eq!(got, want, "{file}");
    }
}

#[test]
fn non_python_shapes_are_identical_with_the_pass_on_and_off() {
    let shapes: [(&str, Language, &str); 6] = [
        (
            "a.js",
            Language::JavaScript,
            "function f(a, c, d) {\n  let x = a;\n  if (c) {\n    x = 1;\n  } else if (d) {\n    x = 2;\n  }\n  while (true) {\n    x = x + 1;\n    if (x > 3) break;\n  }\n  {}\n  return x;\n}\n",
        ),
        (
            "a.go",
            Language::Go,
            "package p\n\nfunc f(n int) int {\n\tx := 0\n\tfor {\n\t\tx = x + 1\n\t\tif x > n {\n\t\t\tbreak\n\t\t}\n\t}\n\treturn x\n}\n",
        ),
        (
            "a.rs",
            Language::Rust,
            "fn f(n: i32) -> i32 {\n    let mut x = 0;\n    loop {\n        x = x + 1;\n        if x > n {\n            break;\n        }\n    }\n    x\n}\n",
        ),
        (
            "a.c",
            Language::C,
            "int f(int a, int c, int d) {\n    int x = a;\n    if (c) {\n        x = 1;\n    } else if (d) {\n        x = 2;\n    }\n    return x;\n}\n",
        ),
        (
            "A.java",
            Language::Java,
            "class A {\n    int f(int a, boolean c) {\n        int x = a;\n        if (c) {\n            x = 1;\n        } else if (a > 2) {\n            x = 2;\n        }\n        while (true) {\n            x = x + 1;\n            if (x > 3) break;\n        }\n        return x;\n    }\n}\n",
        ),
        (
            "a.ts",
            Language::TypeScript,
            "function g(a: number, c: boolean): number {\n  let x = a;\n  if (c) {\n  } else {\n    x = 1;\n  }\n  return x;\n}\n",
        ),
    ];
    for (name, language, source) in shapes {
        let on = snapshot(name, source, language, false);
        let off = snapshot(name, source, language, true);
        assert!(!on.0.is_empty(), "{name}: no labels");
        assert_eq!(on, off, "{name}");
    }
}

#[test]
fn counters_count_moved_keys_by_class_and_print_flat() {
    let files: BTreeMap<String, ParsedFile> = MATRIX
        .iter()
        .map(|name| {
            let source = std::fs::read_to_string(format!("{DIR}/{name}")).unwrap();
            let file = ParsedFile::parse(name, &source, Language::Python).unwrap();
            (name.to_string(), file)
        })
        .collect();
    let cpg = CodePropertyGraph::build(&files);
    let ledger = cpg.dfg_label_stats.dfg_py_weaken;
    assert_eq!((ledger.w1, ledger.w5, ledger.k1, ledger.k2), (5, 1, 1, 2));
    let json = serde_json::to_value(&cpg.dfg_label_stats).unwrap();
    assert_eq!(json["dfg_py_weaken_w1"], 5);
    assert_eq!(json["dfg_py_weaken_k2"], 2);
    assert!(json.get("dfg_py_weaken").is_none());
    let back: DfgLabelStats = serde_json::from_value(json).unwrap();
    assert_eq!(back, cpg.dfg_label_stats);
    // The per-file JSON omits a zero ledger and keeps a nonzero one.
    let stats = cpg.dfg.rd_function_stats();
    let loops = serde_json::to_value(&stats["cf_loops.py"]).unwrap();
    assert_eq!(loops["py_weaken"]["w1"], 4);
    let zero = serde_json::to_value(&stats["sc_global.py"]).unwrap();
    assert!(zero.get("py_weaken").is_none());
    let back: RdFileStats = serde_json::from_value(loops).unwrap();
    assert_eq!(back, stats["cf_loops.py"]);

    let js = BTreeMap::from([(
        "a.js".to_string(),
        ParsedFile::parse(
            "a.js",
            "function f(a) {\n  let x = a;\n  return x;\n}\n",
            Language::JavaScript,
        )
        .unwrap(),
    )]);
    let json = serde_json::to_value(&CodePropertyGraph::build(&js).dfg_label_stats).unwrap();
    assert!(json
        .as_object()
        .unwrap()
        .keys()
        .all(|k| !k.starts_with("dfg_py_weaken")));
}

/// The parallel records the spec's twin rule guards (section 2.6) come from two owners: the outer
/// function also labels the nested function's lines. They are distinct CPG nodes, so moving the
/// inner owner's label merges no record: the dump keeps both.
#[test]
fn nested_owner_records_stay_two_after_a_move() {
    let source = "\
def outer(order):
    def inner(user):
        e = None
        if order.a:
            e = order.a
        elif user:
            e = user.email
        return e
    return inner(None)
";
    let file = ParsedFile::parse("n.py", source, Language::Python).unwrap();
    let cpg = CodePropertyGraph::build(&BTreeMap::from([("n.py".to_string(), file)]));
    let records: Vec<_> = crate::navigation::queries::dfg_edge_dump(&cpg)
        .into_iter()
        .filter(|r| r.from.line == 3 && r.to.line == 8)
        .collect();
    let labels: Vec<_> = records.iter().map(|r| (r.confidence, r.doubt)).collect();
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(
        labels
            .iter()
            .all(|(c, d)| *c == "nameonly" && *d == Some("cfg_incomplete")),
        "{labels:?}"
    );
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
        "k1_comp.py",
    ] {
        for (row, label) in fixture(name) {
            eprintln!("{name}\t{row}\t{label}");
        }
    }
}
