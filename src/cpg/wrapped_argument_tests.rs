//! A TS/TSX identifier below `as`, `satisfies`, `!` or `<T>` feeds the parameter (#1223).

use super::object_literal_arg_tests::{build, parse_files};
use super::trace_cuts::CrossingSite;
use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::walk_proofs::syntax::{argument_slot, is_call};
use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, LossReason, Relation};
use super::{ReturnFlowMode, VarAccess};
use crate::ast::ParsedFile;
use crate::data_flow::VarAccessKind;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

const H: &str = "function show(p: string) {\n  sink(p);\n}\n";
const P: (usize, usize) = (14, 15);
const BOTH: [(Language, &str); 2] = [(Language::TypeScript, "ts"), (Language::Tsx, "tsx")];

fn caller(argument: &str) -> String {
    format!("{H}function run(x: string) {{\n  show({argument});\n}}\n")
}

/// One argument-to-parameter edge: the two functions, the read's bytes, the parameter's
/// name and bytes and the label.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Crossing {
    from: (String, usize, usize),
    to: (String, String, usize, usize),
    exact: bool,
}

fn crossing(
    from: &str,
    read: (usize, usize),
    to: &str,
    name: &str,
    formal: (usize, usize),
) -> Crossing {
    Crossing {
        from: (from.into(), read.0, read.1),
        to: (to.into(), name.into(), formal.0, formal.1),
        exact: true,
    }
}

fn crossings(cpg: &CodePropertyGraph) -> Vec<Crossing> {
    let mut edges: Vec<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(confidence) = edge.weight() else {
                return None;
            };
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.function != to.function).then(|| Crossing {
                from: (from.function, from.start_byte, from.end_byte),
                to: (to.function, to.path.to_string(), to.start_byte, to.end_byte),
                exact: *confidence == FlowConfidence::Exact,
            })
        })
        .collect();
    edges.sort();
    edges
}

fn node_at(cpg: &CodePropertyGraph, file: &str, start: usize, access: VarAccess) -> NodeIndex {
    let nodes: Vec<_> = cpg
        .graph
        .node_indices()
        .filter(|&node| {
            matches!(cpg.node(node), CpgNode::Variable {
                file: found, start_byte, access: actual, ..
            } if found == file && *start_byte == start && *actual == access)
        })
        .collect();
    assert_eq!(nodes.len(), 1, "{file}: {access:?} at {start}");
    nodes[0]
}

/// The nodes a walk from `run`'s parameter `name` reaches, with and without the slot proof.
fn reached(
    cpg: &CodePropertyGraph,
    files: &BTreeMap<String, ParsedFile>,
    name: &str,
) -> BTreeSet<(String, String, usize, bool)> {
    let root = cpg
        .graph
        .node_indices()
        .find(|&node| {
            cpg.to_var_location(node).is_some_and(|loc| {
                loc.function == "run"
                    && loc.path.base == name
                    && loc.kind == VarAccessKind::Def
                    && loc.line == cpg.node_owner(node).unwrap().2
            })
        })
        .expect("run's parameter");
    let view = AstOrderView::new(cpg, files);
    let walk = || {
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
            .frontier_by_root[&root]
            .iter()
            .filter_map(|&node| cpg.to_var_location(node))
            .map(|loc| {
                let use_ = loc.kind == VarAccessKind::Use;
                (loc.function, loc.path.to_string(), loc.start_byte, use_)
            })
            .collect::<BTreeSet<_>>()
    };
    let plain = walk();
    let proofs = WalkProofs::from_parts_real(None, None, Some("iv"), false).unwrap();
    assert_eq!(plain, with_walk_proofs(proofs, walk), "slot proof differs");
    plain
}

fn enters(reached: &BTreeSet<(String, String, usize, bool)>, function: &str) -> bool {
    reached.iter().any(|(owner, ..)| owner == function)
}

fn reaches_sink(reached: &BTreeSet<(String, String, usize, bool)>) -> bool {
    reached
        .iter()
        .any(|(owner, name, _, use_)| owner == "show" && name == "p" && *use_)
}

fn ledger(
    cpg: &CodePropertyGraph,
    files: &BTreeMap<String, ParsedFile>,
    from: NodeIndex,
    to: NodeIndex,
) -> Option<CrossingSite> {
    let view = AstOrderView::new(cpg, files);
    cpg.ledger_site(from, to, Relation::CallDescent, Some(&view))
        .map(|evidence| evidence.location)
}

#[test]
fn wrapped_identifier_binds_the_parameter() {
    // (argument, end of the call, end of the argument, the read)
    let rows = [
        ("x as string", 85, 84, (73, 74)),
        ("x!", 76, 75, (73, 74)),
        ("x satisfies string", 92, 91, (73, 74)),
        ("<string>x", 83, 82, (81, 82)),
        ("(x as unknown) as string", 98, 97, (74, 75)),
        ("(x!) as string", 88, 87, (74, 75)),
    ];
    for (argument, call_end, argument_end, read) in rows {
        for (language, ext) in BOTH {
            if argument.starts_with('<') && language == Language::Tsx {
                continue;
            }
            let case = format!("{ext}: {argument}");
            let source = caller(argument);
            assert_eq!(&source[73..argument_end], argument, "{case}");
            let files = parse_files(language, &[("a", &source)], ext);
            let cpg = CodePropertyGraph::build(&files);
            assert_eq!(
                crossings(&cpg),
                [crossing("run", read, "show", "p", P)],
                "{case}"
            );
            let file = format!("a.{ext}");
            let from = node_at(&cpg, &file, read.0, VarAccess::Use);
            let to = node_at(&cpg, &file, P.0, VarAccess::Def);
            assert_eq!(
                ledger(&cpg, &files, from, to),
                Some(CrossingSite {
                    start_byte: 68,
                    end_byte: call_end,
                    slot: Some(0),
                }),
                "{case}"
            );
            assert!(reaches_sink(&reached(&cpg, &files, "x")), "{case}");
        }
    }
}

#[test]
fn parenthesized_argument_keeps_its_edge_and_gets_a_slot() {
    for (language, ext) in [
        (Language::JavaScript, "js"),
        (Language::TypeScript, "ts"),
        (Language::Tsx, "tsx"),
    ] {
        let annotation = if language == Language::JavaScript {
            ""
        } else {
            ": string"
        };
        let source = format!(
            "function show(p{annotation}) {{\n  sink(p);\n}}\n\
             function run(x{annotation}) {{\n  show((x));\n}}\n"
        );
        let files = parse_files(language, &[("a", &source)], ext);
        let cpg = CodePropertyGraph::build(&files);
        let file = format!("a.{ext}");
        let read = source.rfind("(x))").unwrap() + 1;
        let from = node_at(&cpg, &file, read, VarAccess::Use);
        let to = node_at(&cpg, &file, source.find("(p").unwrap() + 1, VarAccess::Def);
        let slot = ledger(&cpg, &files, from, to).and_then(|site| site.slot);
        assert_eq!(slot, Some(0), "{ext}");
    }
}

/// The positional slot of the read at the last `x` of the file, in its only call.
fn positional_slot(language: Language, ext: &str, source: &str) -> Option<usize> {
    let files = parse_files(language, &[("a", source)], ext);
    let cpg = CodePropertyGraph::build(&files);
    let parsed = &files[&format!("a.{ext}")];
    let read = source.rfind('x').unwrap();
    let node = node_at(&cpg, &format!("a.{ext}"), read, VarAccess::Use);
    let actual = cpg.to_var_location(node).unwrap();
    let site = cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|site| site.callee_name == "show")
        .expect("the call of show");
    let call = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)
        .filter(|node| is_call(*node))
        .unwrap();
    argument_slot(parsed, call, &site.caller, &actual, true)
}

#[test]
fn positional_slot_accepts_a_wrapped_operand_in_the_js_family_only() {
    let ts = |argument: &str| {
        let source = format!("function run(x: any) {{\n  show({argument});\n}}\n");
        positional_slot(Language::TypeScript, "ts", &source)
    };
    for argument in [
        "x",
        "(x)",
        "x as string",
        "x!",
        "<string>x",
        "((x)!) as any",
    ] {
        assert_eq!(ts(argument), Some(0), "{argument}");
    }
    assert_eq!(ts("1, x as string"), Some(1));
    for argument in ["a.b(x) as any", "[x] as any", "...y, x as string"] {
        assert_eq!(ts(argument), None, "{argument}");
    }
    // Outside the JS family a parenthesized operand still has no positional slot.
    assert_eq!(
        positional_slot(Language::Python, "py", "def run(x):\n    show((x))\n"),
        None
    );
    assert_eq!(
        positional_slot(
            Language::Go,
            "go",
            "package a\n\nfunc run(x string) {\n\tshow((x))\n}\n"
        ),
        None
    );
}

const PAIR: &str = "function pair(a: string, b: string) {\n  sink(a);\n  sink(b);\n}\n";

/// The read at `needle` (its first byte is the name) and the parameter `name` of `pair`.
fn pair_crossing(source: &str, needle: &str, name: &str) -> Crossing {
    let read = source.find(needle).unwrap();
    let formal = source.find(&format!("{name}: string")).unwrap();
    crossing("run", (read, read + 1), "pair", name, (formal, formal + 1))
}

fn assert_pair(argument: &str, reads: [(&str, &str); 2]) {
    for (language, ext) in BOTH {
        let source =
            format!("{PAIR}function run(x: string, y: string) {{\n  pair({argument});\n}}\n");
        let files = parse_files(language, &[("a", &source)], ext);
        let cpg = CodePropertyGraph::build(&files);
        let mut expected: Vec<_> = reads
            .iter()
            .map(|(needle, name)| pair_crossing(&source, needle, name))
            .collect();
        expected.sort();
        assert_eq!(crossings(&cpg), expected, "{ext}: {argument}");
        for (slot, (needle, name)) in reads.iter().enumerate() {
            let file = format!("a.{ext}");
            let read = source.find(needle).unwrap();
            let formal = source.find(&format!("{name}: string")).unwrap();
            let from = node_at(&cpg, &file, read, VarAccess::Use);
            let to = node_at(&cpg, &file, formal, VarAccess::Def);
            assert_eq!(
                ledger(&cpg, &files, from, to).and_then(|site| site.slot),
                Some(slot),
                "{ext}: {argument}: {name}"
            );
        }
    }
}

#[test]
fn each_wrapped_argument_has_its_own_slot() {
    assert_pair("y as string, x as string", [("y as", "a"), ("x as", "b")]);
}

#[test]
fn mixed_bare_and_wrapped() {
    assert_pair("x, x as string", [("x, x", "a"), ("x as", "b")]);
}

#[test]
fn inert_default_binds() {
    let source = "function dflt(p: string = \"k\") {\n  sink(p);\n}\n\
                  function run(x: string) {\n  dflt(x as string);\n}\n";
    for (language, ext) in BOTH {
        let cpg = build(language, &[("a", source)], ext);
        let read = source.find("x as").unwrap();
        assert_eq!(
            crossings(&cpg),
            [crossing("run", (read, read + 1), "dflt", "p", P)],
            "{ext}"
        );
    }
}

#[test]
fn import_target_binds() {
    let a = "import { show } from \"./b\";\nfunction run(x: string) {\n  show(x as string);\n}\n";
    let b = format!("export {H}");
    for (language, ext) in BOTH {
        let files = parse_files(language, &[("a", a), ("b", &b)], ext);
        let cpg = CodePropertyGraph::build(&files);
        let read = a.find("x as").unwrap();
        let formal = b.find("p: string").unwrap();
        assert_eq!(
            crossings(&cpg),
            [crossing(
                "run",
                (read, read + 1),
                "show",
                "p",
                (formal, formal + 1)
            )],
            "{ext}"
        );
        assert!(reaches_sink(&reached(&cpg, &files, "x")), "{ext}");
    }
}

#[test]
fn repeated_call_on_a_line_stays_ambiguous() {
    for (first, second) in [("x", "y"), ("x as string", "y as string")] {
        let source = format!(
            "{H}function run(x: string, y: string) {{\n  show({first}); show({second});\n}}\n"
        );
        for (language, ext) in BOTH {
            let case = format!("{ext}: {first}; {second}");
            let cpg = build(language, &[("a", &source)], ext);
            let x = source.find(&format!("show({first})")).unwrap() + 5;
            let y = source.find(&format!("show({second})")).unwrap() + 5;
            assert_eq!(
                crossings(&cpg),
                [
                    crossing("run", (x, x + 1), "show", "p", P),
                    crossing("run", (y, y + 1), "show", "p", P),
                ],
                "{case}"
            );
            let file = format!("a.{ext}");
            let from = node_at(&cpg, &file, x, VarAccess::Use);
            let to = node_at(&cpg, &file, P.0, VarAccess::Def);
            assert_eq!(
                cpg.binding_site(from, to).err(),
                Some(LossReason::AmbiguousSite),
                "{case}"
            );
            let trace = cpg.taint_trace_nodes(&[from], None);
            assert!(!trace.frontier_by_root[&from].contains(&to), "{case}");
            assert!(
                trace
                    .boundary
                    .iter()
                    .any(|edge| (edge.from, edge.to, edge.reason)
                        == (from, to, LossReason::AmbiguousSite)),
                "{case}"
            );
        }
    }
}

struct Refusal {
    case: &'static str,
    /// `(file stem, source)`.
    files: Vec<(&'static str, String)>,
    /// The argument-to-parameter edges the program has without wrapped arguments:
    /// `(caller, needle of the read in a.ts, callee, parameter, needle of the parameter)`.
    kept: Vec<(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )>,
}

fn refusals() -> Vec<Refusal> {
    let run = |declarations: &str, call: &str| {
        format!("{declarations}function run(x: any, y: any, f: any) {{\n  {call};\n}}\n")
    };
    let row = |case, declarations: &str, call: &str, kept| Refusal {
        case,
        files: vec![("a", run(declarations, call))],
        kept,
    };
    let wrap = format!("{H}function wrap(v: any) {{\n  return v;\n}}\n");
    let dflt = "function dflt(p: string = \"k\") {\n  sink(p);\n}\n";
    let mk = "function mk() {\n  return \"k\";\n}\n\
              function dflt(p: string = mk()) {\n  sink(p);\n}\n";
    let many = "function many(...r: string[]) {\n  sink(r);\n}\n";
    let obj = "function obj({ a }: any) {\n  sink(a);\n}\n";
    let boxed = "class Box {\n  constructor(p: string) {\n    sink(p);\n  }\n}\n";
    let mut rows = vec![
        // The `kept` edges are drawn by older rules: the literal leaf reaches the member
        // read, the member path falls back to its base and rest membership binds `...r`.
        row(
            "container",
            H,
            "show({ k: x } as any)",
            vec![("run", "x } as", "show", "p", "p);")],
        ),
        row("comparison", H, "show((x === \"a\") as any)", vec![]),
        row(
            "call operand",
            &wrap,
            "show(wrap(x) as any)",
            vec![("run", "x) as any", "wrap", "v", "v: any")],
        ),
        row("conditional", H, "show((f ? x : y) as any)", vec![]),
        row("undefined", dflt, "dflt(undefined as any)", vec![]),
        row(
            "field",
            H,
            "show(x.y as string)",
            vec![("run", "x.y", "show", "p", "p: string")],
        ),
        row("spread before", PAIR, "pair(...y, x as string)", vec![]),
        row(
            "rest",
            many,
            "many(x as string)",
            vec![("run", "x as", "many", "r", "r: string")],
        ),
        row("pattern", obj, "obj(x as any)", vec![]),
        row("default that is a call", mk, "dflt(x as string)", vec![]),
        row("constructor", boxed, "new Box(x as string)", vec![]),
        row(
            "same name in another file, no import",
            "",
            "show(x as string)",
            vec![],
        ),
        row("two targets", "", "show(x as string)", vec![]),
    ];
    for row in &mut rows {
        match row.case {
            "same name in another file, no import" => row.files.push(("b", H.into())),
            "two targets" => row.files.extend([("b", H.into()), ("c", H.into())]),
            _ => {}
        }
    }
    rows
}

#[test]
fn no_new_edge() {
    let mut failures = Vec::new();
    for refusal in refusals() {
        for (language, ext) in BOTH {
            let files: Vec<_> = refusal
                .files
                .iter()
                .map(|(stem, source)| (*stem, source.as_str()))
                .collect();
            let cpg = build(language, &files, ext);
            let a = &refusal.files[0].1;
            let expected: Vec<_> = refusal
                .kept
                .iter()
                .map(|(from, read, to, name, formal)| {
                    let read = a.find(read).unwrap();
                    let formal = a.find(formal).unwrap();
                    crossing(from, (read, read + 1), to, name, (formal, formal + 1))
                })
                .collect();
            let actual = crossings(&cpg);
            if actual != expected {
                failures.push(format!("{ext}: {}: {actual:?}", refusal.case));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each refusal row tests what its name says: the call it is about is in the program with the
/// resolution the row assumes.
#[test]
fn refusal_controls() {
    // The bare spelling of the cross-file call has an edge; only the wrapped one is refused.
    let bare = "function run(x: any) {\n  show(x);\n}\n";
    for (language, ext) in BOTH {
        let cpg = build(language, &[("a", bare), ("b", H)], ext);
        assert_eq!(crossings(&cpg).len(), 1, "{ext}: bare cross-file control");
    }
    let twice = refusals()
        .into_iter()
        .find(|row| row.case == "two targets")
        .unwrap();
    for (language, ext) in BOTH {
        let files: Vec<_> = twice
            .files
            .iter()
            .map(|(stem, source)| (*stem, source.as_str()))
            .collect();
        let cpg = build(language, &files, ext);
        let site = cpg
            .call_graph
            .calls
            .values()
            .flatten()
            .find(|site| site.callee_name == "show")
            .unwrap();
        let targets = cpg.call_graph.resolve_call_site_binding_targets(site);
        assert_eq!(targets.len(), 2, "{ext}");
    }
}

#[test]
fn read_in_an_inner_function_is_not_a_read_of_the_outer_one() {
    for (language, ext) in BOTH {
        let edges = |argument: &str| {
            let source = format!(
                "{H}function run(x: string) {{\n  const g = () => show({argument});\n  g();\n}}\n"
            );
            crossings(&build(language, &[("a", &source)], ext))
        };
        let wrapped = edges("x as string");
        assert!(
            wrapped.iter().all(|edge| edge.from.0 != "run"),
            "{ext}: {wrapped:?}"
        );
        // The inner function's own read is bound like the bare one.
        assert_eq!(wrapped, edges("x"), "{ext}");
    }
}

const RELAYS: &str = "function konst(p: string) {\n  const k = p;\n  return \"fixed\";\n}\n\
                      function same(q: string) {\n  const w = q;\n  return w;\n}\n";

fn relay_program(callee: &str) -> String {
    format!(
        "{H}{RELAYS}function run(x: string) {{\n  const path = {callee}(x as string);\n  \
         show(path);\n}}\n"
    )
}

#[test]
fn later_call_is_kept() {
    for (language, ext) in BOTH {
        let files = parse_files(language, &[("a", &relay_program("same"))], ext);
        let cpg = CodePropertyGraph::build(&files);
        let reached = reached(&cpg, &files, "x");
        assert!(enters(&reached, "same"), "{ext}: {reached:?}");
        assert!(reaches_sink(&reached), "{ext}: {reached:?}");
    }
}

#[test]
fn constant_return_is_unchanged() {
    for (language, ext) in BOTH {
        let files = parse_files(language, &[("a", &relay_program("konst"))], ext);
        let cpg = CodePropertyGraph::build(&files);
        let reached = reached(&cpg, &files, "x");
        assert!(enters(&reached, "konst"), "{ext}: {reached:?}");
        // Known limit: `konst` returns a constant, but the older direct step from `x` to `path`
        // stays, so `show` is still reached. This slice neither adds nor removes that answer.
        assert!(reaches_sink(&reached), "{ext}: {reached:?}");
    }
}

/// `(source variable, target variable, suppress_shortcut)` of every `ReturnFlow` edge.
fn return_flows(cpg: &CodePropertyGraph) -> Vec<(String, String, bool)> {
    let name = |node| {
        cpg.to_var_location(node).map_or_else(
            || format!("return@{}", cpg.node(node).line()),
            |loc| format!("{}.{}@{}", loc.function, loc.path, loc.line),
        )
    };
    let mut edges: Vec<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| match edge.weight() {
            CpgEdge::ReturnFlow { suppress_shortcut } => {
                Some((name(edge.source()), name(edge.target()), *suppress_shortcut))
            }
            _ => None,
        })
        .collect();
    edges.sort();
    edges
}

#[test]
fn return_flow_flags_are_unchanged() {
    // The expected lists are the ones of the build without wrapped arguments. A binding added
    // before Step 5c would set the flag and remove the direct step from `x` to `path`.
    for (callee, expected) in [
        ("same", vec![("same.w@10", "run.path@13", false)]),
        ("konst", vec![("return@6", "run.path@13", false)]),
    ] {
        for (language, ext) in BOTH {
            let cpg = build(language, &[("a", &relay_program(callee))], ext);
            let actual = return_flows(&cpg);
            let actual: Vec<_> = actual
                .iter()
                .map(|(from, to, flag)| (from.as_str(), to.as_str(), *flag))
                .collect();
            assert_eq!(actual, expected, "{ext}: {callee}");
        }
    }
}

#[test]
fn cold_warm_and_incremental_agree() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::{load_repo, LoadedRepo};
    use std::fs;

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |path: &str, source: &str| fs::write(root.path().join(path), source).unwrap();
    let model =
        |parameters: &str| format!("export function show({parameters}) {{\n  sink(p);\n}}\n");
    let app = |argument: &str| {
        format!(
            "import {{ show }} from \"./model\";\nfunction run(x: string) {{\n  \
             show({argument});\n}}\n"
        )
    };
    // The edges by node index, the crossings with their ledger slot and what `x` reaches.
    let state = |index: &NavigationIndex, repo: &LoadedRepo| {
        let cpg = index.cpg();
        let mut edges = cpg.edge_dump();
        edges.sort_unstable();
        let slots: Vec<_> = cpg
            .graph
            .edge_references()
            .filter(|edge| {
                cpg.node(edge.source()).file() == "app.ts"
                    && cpg.node(edge.target()).file() == "model.ts"
                    && matches!(edge.weight(), CpgEdge::DataFlow(_))
            })
            .map(|edge| {
                let formal = cpg.to_var_location(edge.target()).unwrap().path.base;
                let site = ledger(cpg, &repo.files, edge.source(), edge.target());
                (formal, site.and_then(|site| site.slot))
            })
            .collect();
        (edges, slots, reached(cpg, &repo.files, "x"))
    };

    write("model.ts", &model("p: string"));
    write("app.ts", &app("x as string"));
    let before = load_repo(root.path()).unwrap();
    let mut previous = NavigationIndex::build(&before);
    let cold = state(&previous, &before);
    assert_eq!(cold.1, [("p".to_owned(), Some(0))]);
    assert!(reaches_sink(&cold.2));
    let stored = NavigationIndex::build_cached_under(&before, cache.path());
    let warm = NavigationIndex::build_cached_under(&before, cache.path());
    assert_eq!(warm.cpg_loaded_from_cache(), Some(true));
    assert_eq!(state(&stored, &before), cold);
    assert_eq!(state(&warm, &before), cold);

    for (file, source, slots, reaches) in [
        ("app.ts", app("x.length as any"), vec![], false),
        (
            "app.ts",
            app("x as string"),
            vec![("p".to_owned(), Some(0))],
            true,
        ),
        // `x` now lands in `q`; the sink still reads `p`.
        (
            "model.ts",
            model("q: string, p: string"),
            vec![("q".to_owned(), Some(0))],
            false,
        ),
    ] {
        write(file, &source);
        let repo = load_repo(root.path()).unwrap();
        let fresh = NavigationIndex::build(&repo);
        let incremental =
            super::fallback_lifetime_tests::assert_incremental_without_fallback(|| {
                NavigationIndex::build_incremental_from_previous(
                    &previous,
                    &repo,
                    &BTreeSet::from([file.to_owned()]),
                )
            });
        let expected = state(&fresh, &repo);
        assert_eq!(expected.1, slots, "{source}");
        assert_eq!(reaches_sink(&expected.2), reaches, "{source}");
        assert_eq!(state(&incremental, &repo), expected, "{source}");
        let cached = NavigationIndex::build_cached_under(&repo, cache.path());
        assert_eq!(state(&cached, &repo), expected, "{source}");
        previous = incremental;
    }
}
