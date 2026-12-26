use super::JsLabels;
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cfg::js_names::Failed;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{FlowEdge, VarAccessKind, VarLocation};
use crate::languages::Language;

const EXACT: Result<FlowConfidence, Failed> = Ok(FlowConfidence::Exact);
const SAME_LINE: Result<FlowConfidence, Failed> = Ok(FlowConfidence::NameOnly(FlowDoubt::SameLine));
const NO_ROUTE: Result<FlowConfidence, Failed> =
    Ok(FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete));

fn killed(kill_line: u32) -> Result<FlowConfidence, Failed> {
    Ok(FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line }))
}

const GRAMMARS: [(&str, Language); 3] = [
    ("m.js", Language::JavaScript),
    ("m.ts", Language::TypeScript),
    ("m.tsx", Language::Tsx),
];

fn parse((path, language): (&str, Language), source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, language).unwrap()
}

fn end(line: usize, path: AccessPath, byte: usize, kind: VarAccessKind) -> VarLocation {
    VarLocation {
        file: "m.js".to_owned(),
        function: "f".to_owned(),
        function_start_line: 1,
        line,
        path,
        start_byte: byte,
        end_byte: byte + 1,
        kind,
    }
}

/// The edge from the store of `x` that `def` names to the line of the first `rx(`.
fn edge(source: &str, def: &str) -> FlowEdge {
    let byte = source.find(def).unwrap() + def.find('x').unwrap();
    let line = |at: usize| source[..at].matches('\n').count() + 1;
    let read = line(source.find("rx(").unwrap());
    let x = AccessPath::simple("x");
    FlowEdge {
        from: end(line(byte), x.clone(), byte, VarAccessKind::Def),
        to: end(read, x, byte + 1, VarAccessKind::Use),
    }
}

fn solve(parsed: &ParsedFile) -> Result<JsLabels, &'static str> {
    let owner = parsed.all_functions().into_iter().next().unwrap();
    JsLabels::solve(parsed, owner)
}

fn label(source: &str, def: &str) -> Result<FlowConfidence, Failed> {
    let mut labels = GRAMMARS.map(|grammar| {
        let parsed = parse(grammar, source);
        solve(&parsed).unwrap().label(&edge(source, def))
    });
    assert_eq!(labels[0], labels[1], "{source}");
    assert_eq!(labels[0], labels[2], "{source}");
    std::mem::replace(&mut labels[0], EXACT)
}

#[test]
fn a_value_that_arrives_is_exact_and_one_that_is_overwritten_is_killed() {
    assert_eq!(
        label("function f() {\n  let x = 1;\n  rx(x);\n}\n", "x = 1"),
        EXACT
    );
    let source = "function f() {\n  let x = 1;\n  x = 2;\n  x = 3;\n  rx(x);\n}\n";
    assert_eq!(label(source, "x = 1"), killed(3));
    assert_eq!(label(source, "x = 2"), killed(4));
    assert_eq!(label(source, "x = 3"), EXACT);
}

#[test]
fn a_kill_needs_every_route() {
    let one_arm = "function f(c) {\n  let x = 1;\n  if (c) {\n    x = 2;\n  }\n  rx(x);\n}\n";
    assert_eq!(label(one_arm, "x = 1"), EXACT);
    let both = "function f(c) {\n  let x = 1;\n  if (c) {\n    x = 2;\n  } else {\n    x = 3;\n  }\n  rx(x);\n}\n";
    assert_eq!(label(both, "x = 1"), killed(4));
    // A store that the value does not reach, or that does not lead to the read, names no line.
    let aside = "function f(c) {\n  let x = 1;\n  if (c) {\n    x = 9;\n    return;\n  }\n  x = 2;\n  rx(x);\n}\n";
    assert_eq!(label(aside, "x = 1"), killed(7));
}

#[test]
fn a_store_that_may_be_skipped_kills_nothing() {
    for store in ["x ||= 2;", "x &&= 2;", "x ??= 2;", "(x ||= 2);"] {
        let source = format!("function f() {{\n  let x = 1;\n  {store}\n  rx(x);\n}}\n");
        assert_eq!(label(&source, "x = 1"), EXACT, "{store}");
    }
}

#[test]
fn no_route_is_cfg_incomplete() {
    let dead = "function f() {\n  return;\n  let x = 1;\n  rx(x);\n}\n";
    assert_eq!(label(dead, "x = 1"), NO_ROUTE);
    let returned =
        "function f(c) {\n  let x = 1;\n  if (c) {\n    x = 2;\n    return;\n  }\n  rx(x);\n}\n";
    assert_eq!(label(returned, "x = 2"), NO_ROUTE);
}

#[test]
fn one_node_for_the_store_and_the_read_is_sameline() {
    let source = "function f() {\n  let x = 1;\n  x = rx(x);\n}\n";
    assert_eq!(label(source, "x = rx"), SAME_LINE);
    assert_eq!(label(source, "x = 1"), EXACT);
}

#[test]
fn the_reads_of_a_line_take_one_label() {
    let same = "function f() {\n  let x = 1;\n  rx(x); rx(x);\n}\n";
    assert_eq!(label(same, "x = 1"), EXACT);
    let differ = "function f() {\n  let x = 1;\n  rx(x); x = 2; rx(x);\n}\n";
    assert_eq!(label(differ, "x = 1"), Err(Failed::ReadsDisagree));
    // Two killed reads are one label, with the lower of their lines.
    let lines = "function f(c) {\n  let x = 1;\n  if (c) {\n    x = 2;\n    rx(x);  } else { x = 3; rx(x); }\n}\n";
    assert_eq!(label(lines, "x = 1"), killed(4));
}

#[test]
fn a_pair_that_is_not_certified_has_no_label() {
    let source = "function f() {\n  let x = 1;\n  rx(x);\n}\n";
    let parsed = parse(GRAMMARS[0], source);
    let mut labels = solve(&parsed).unwrap();
    let mut field = edge(source, "x = 1");
    field.to.path = AccessPath::from_expr("x.y");
    assert_eq!(labels.label(&field), Err(Failed::Path));
    let mut other = edge(source, "x = 1");
    other.to.path = AccessPath::simple("y");
    assert_eq!(labels.label(&other), Err(Failed::OtherName));
    let global = "function f() {\n  x = 1;\n  rx(x);\n}\n";
    assert_eq!(label(global, "x = 1"), Err(Failed::NotLocal));
}

#[test]
fn a_refused_owner_has_no_solve() {
    let reason = |source: &str| solve(&parse(GRAMMARS[0], source)).err();
    assert_eq!(reason("function f(a) { while (a) {} }"), Some("loop"));
    let stores = format!("function f() {{ let x; {} }}", "x = 0;\n".repeat(2048));
    assert_eq!(reason(&stores), Some("too_many_stores"));
    let stores = format!("function f() {{ let x; {} }}", "x = 0;\n".repeat(2047));
    assert_eq!(reason(&stores), None);
    let nodes = format!("function f() {{ {} }}", "g();\n".repeat(4096));
    assert_eq!(reason(&nodes), Some("too_many_nodes"));
    let python = parse(("m.py", Language::Python), "def f():\n    pass\n");
    assert_eq!(solve(&python).err(), Some("not_js"));
}
