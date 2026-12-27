//! Values through zero-argument `super()` calls (#1087): arguments, results and the walk.

use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::{CodePropertyGraph, CpgEdge, ReturnFlowMode};
use crate::ast::ParsedFile;
use crate::data_flow::{VarAccessKind, VarLocation};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use crate::resolution::ResolutionKind;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

fn files(sources: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|&(path, source)| {
            let file = ParsedFile::parse(path, source, Language::Python).unwrap();
            assert_eq!(file.parse_error_count, 0, "{path}: {source}");
            (path.to_owned(), file)
        })
        .collect()
}

const SINK: &str = "import os\nclass Base:\n    def run(self, cmd):\n        os.system(cmd)\n";

fn job(body: &str) -> String {
    format!("from base import Base\nclass Job(Base):\n    def run(self, cmd):\n{body}")
}

/// `(actual, target file, target function, formal)` of every argument edge out of `app.py`.
fn argument_edges(cpg: &CodePropertyGraph) -> BTreeSet<(String, String, String, String)> {
    cpg.graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            let crosses = (&from.file, from.function_start_line)
                != (&to.file, to.function_start_line)
                || from.line > to.line;
            (from.file == "app.py"
                && from.kind == VarAccessKind::Use
                && to.kind == VarAccessKind::Def
                && crosses)
                .then_some((from.path.base, to.file, to.function, to.path.base))
        })
        .collect()
}

fn edge(actual: &str, formal: &str) -> (String, String, String, String) {
    (actual.into(), "base.py".into(), "run".into(), formal.into())
}

fn reached(
    files: &BTreeMap<String, ParsedFile>,
    cpg: &CodePropertyGraph,
    function: &str,
    base: &str,
    rules: &str,
) -> Vec<VarLocation> {
    let root = cpg
        .all_defs_of("app.py", base)
        .into_iter()
        .find(|loc| loc.function == function)
        .unwrap();
    let root = cpg.var_node_for_location(&root).unwrap();
    let view = AstOrderView::new(cpg, files);
    let proofs = WalkProofs::from_parts_real(None, None, Some(rules), false).unwrap();
    let trace = with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
    });
    trace.frontier_by_root[&root]
        .iter()
        .filter_map(|&node| cpg.to_var_location(node))
        .collect()
}

#[test]
fn super_positional_reaches_the_base_parameter() {
    let parsed = files(&[
        ("base.py", SINK),
        ("app.py", &job("        super().run(cmd)\n")),
    ]);
    let cpg = CodePropertyGraph::build(&parsed);
    assert_eq!(argument_edges(&cpg), BTreeSet::from([edge("cmd", "cmd")]));
}

#[test]
fn super_keyword_reaches_the_base_parameter() {
    let base = "class Base:\n    def run(self, mode, cmd):\n        return cmd\n";
    let parsed = files(&[
        ("base.py", base),
        ("app.py", &job("        super().run(cmd=cmd, mode=1)\n")),
    ]);
    let cpg = CodePropertyGraph::build(&parsed);
    assert_eq!(argument_edges(&cpg), BTreeSet::from([edge("cmd", "cmd")]));
    assert!(reached(&parsed, &cpg, "run", "cmd", "return_flow")
        .iter()
        .any(|loc| loc.file == "base.py" && loc.line == 3 && loc.path.base == "cmd"));
}

#[test]
fn super_result_returns_to_the_caller() {
    // The value starts in the base method: only its return can bring it into `app.py`.
    let base = "class Base:\n    def run(self):\n        data = 'tracked'\n        return data\n";
    for (job_body, line, name) in [
        // Assigned, then read.
        ("        out = super().run()\n        print(out)\n", 4, "out"),
        // Returned by the method to its own caller.
        (
            "        got = super().run()\n        return got\n    def start(self):\n        v = self.run()\n        print(v)\n",
            7,
            "v",
        ),
        // Handed straight to another call.
        (
            "        self.put(super().run())\n    def put(self, value):\n        print(value)\n",
            6,
            "value",
        ),
    ] {
        let app = format!("from base import Base\nclass Job(Base):\n    def run(self):\n{job_body}");
        let parsed = files(&[("base.py", base), ("app.py", &app)]);
        let cpg = CodePropertyGraph::build(&parsed);
        let data = cpg.all_defs_of("base.py", "data").into_iter().next().unwrap();
        let root = cpg.var_node_for_location(&data).unwrap();
        let view = AstOrderView::new(&cpg, &parsed);
        let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        let reached: Vec<_> = trace.frontier_by_root[&root]
            .iter()
            .filter_map(|&node| cpg.to_var_location(node))
            .collect();
        assert!(
            reached
                .iter()
                .any(|loc| loc.file == "app.py" && loc.line == line && loc.path.base == name),
            "{name}: {reached:?}"
        );
    }
}

#[test]
fn super_no_edge_into_the_calling_method() {
    // Without a replacement as well: the own class goes and nothing is put in.
    for bases in ["Base", "Base, Other"] {
        let source = format!(
            "from base import Base\nclass Other: pass\nclass Job({bases}):\n    def run(self, cmd):\n        super().run(cmd)\n        super().run(cmd=cmd)\n"
        );
        let parsed = files(&[("base.py", SINK), ("app.py", &source)]);
        let cpg = CodePropertyGraph::build(&parsed);
        assert!(
            argument_edges(&cpg)
                .iter()
                .all(|(_, file, _, _)| file != "app.py"),
            "{bases}: {:?}",
            argument_edges(&cpg)
        );
    }
}

#[test]
fn super_walk_reaches_the_sink_of_the_base() {
    // By position and by name: the walk asks the two offsets separately. The default rules, and
    // rule `iv`, which proves the slot of every argument hop.
    for rules in ["return_flow", "iv"] {
        for call in ["super().run(cmd)", "super().run(cmd=cmd)"] {
            let app = job(&format!("        {call}\n"));
            let parsed = files(&[("base.py", SINK), ("app.py", &app)]);
            let cpg = CodePropertyGraph::build(&parsed);
            let reached = reached(&parsed, &cpg, "run", "cmd", rules);
            assert!(
                reached
                    .iter()
                    .any(|loc| loc.file == "base.py" && loc.line == 4 && loc.path.base == "cmd"),
                "{rules} {call}: {reached:?}"
            );
        }
    }
}

/// The skip table: what the found method is, who calls it, and the formal slots it skips.
#[test]
fn super_skip_follows_the_found_method_and_the_calling_method() {
    // (found decorator, found name, calling decorator, calling name, expected skip)
    let table = [
        ("", "m", "", "m", Some(1)),
        ("", "m", "@classmethod", "m", Some(0)),
        ("", "m", "", "__new__", Some(0)),
        ("", "m", "", "__init_subclass__", Some(0)),
        ("", "m", "", "__class_getitem__", Some(0)),
        ("", "m", "@property", "m", Some(1)),
        ("@classmethod", "m", "", "m", Some(1)),
        ("@classmethod", "m", "@classmethod", "m", Some(1)),
        ("", "__init_subclass__", "", "__init_subclass__", Some(1)),
        ("", "__class_getitem__", "", "__class_getitem__", Some(1)),
        ("@staticmethod", "m", "", "m", Some(0)),
        ("@staticmethod", "m", "@classmethod", "m", Some(0)),
        ("", "__new__", "", "__new__", Some(0)),
        // An unknown decorator over a `cls` parameter says nothing about what it receives.
        ("", "m", "@classonlymethod", "m", None),
        ("@classmethod", "m", "@classonlymethod", "m", Some(1)),
    ];
    for (found, name, calling, caller, skip) in table {
        let first = if calling.is_empty() && !caller.starts_with("__") || calling == "@property" {
            "self"
        } else {
            "cls"
        };
        let base_first = match (found, name) {
            ("@staticmethod", _) => "",
            _ => "receiver, ",
        };
        let base = format!(
            "class Base:\n    {found}\n    def {name}({base_first}value):\n        return {base_first}value\n"
        );
        let app = format!(
            "from base import Base\nclass Job(Base):\n    {calling}\n    def {caller}({first}, t):\n        super().{name}(t)\n"
        );
        let parsed = files(&[("base.py", &base), ("app.py", &app)]);
        let cpg = CodePropertyGraph::build(&parsed);
        let graph = &cpg.call_graph;
        let row = format!("{found} {name} from {calling} {caller}");
        let site = graph
            .calls
            .values()
            .flatten()
            .find(|site| site.caller.file == "app.py" && site.callee_name == name)
            .unwrap();
        let proved: Vec<_> = graph
            .resolve_call_site_binding(site)
            .resolved
            .into_iter()
            .filter(|r| r.kind == ResolutionKind::PythonSuperCall)
            .filter_map(|r| graph.python_super_offset(site, r.target))
            .collect();
        assert_eq!(proved, Vec::from_iter(skip), "{row}");
        let Some(skip) = skip else { continue };
        let formals: Vec<&str> = base_first.split_terminator(", ").chain(["value"]).collect();
        let formal = formals.get(skip).copied();
        let edges = argument_edges(&cpg)
            .into_iter()
            .filter(|(actual, _, _, _)| actual == "t")
            .map(|(_, _, _, formal)| formal)
            .collect::<Vec<_>>();
        assert_eq!(edges, Vec::from_iter(formal.map(str::to_owned)), "{row}");
    }
}

const LOG: &str = "class Log:\n    def log(self, msg):\n        return msg\n";

fn two_bases(body: &str) -> String {
    format!("from base import Base\nfrom log import Log\nclass Job(Log, Base):\n    def run(self, cmd):\n{body}")
}

#[test]
fn super_through_two_bases_binds_positional_and_keyword_arguments() {
    let base = "class Base:\n    def run(self, mode, cmd):\n        return cmd\n";
    for call in ["super().run(1, cmd)", "super().run(cmd=cmd, mode=1)"] {
        let app = two_bases(&format!("        {call}\n"));
        let parsed = files(&[("base.py", base), ("log.py", LOG), ("app.py", &app)]);
        let cpg = CodePropertyGraph::build(&parsed);
        assert_eq!(
            argument_edges(&cpg),
            BTreeSet::from([edge("cmd", "cmd")]),
            "{call}"
        );
    }
}

#[test]
fn super_through_two_bases_returns_the_result() {
    // The value starts in the base method: only its return can bring it into `app.py`.
    let base =
        "class Base:\n    def run(self, cmd):\n        data = 'tracked'\n        return data\n";
    let app = two_bases("        out = super().run(cmd)\n        print(out)\n");
    let parsed = files(&[("base.py", base), ("log.py", LOG), ("app.py", &app)]);
    let cpg = CodePropertyGraph::build(&parsed);
    let data = cpg
        .all_defs_of("base.py", "data")
        .into_iter()
        .next()
        .unwrap();
    let root = cpg.var_node_for_location(&data).unwrap();
    let view = AstOrderView::new(&cpg, &parsed);
    let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
    assert!(trace.frontier_by_root[&root]
        .iter()
        .filter_map(|&node| cpg.to_var_location(node))
        .any(|loc| loc.file == "app.py" && loc.line == 6 && loc.path.base == "out"));
}

#[test]
fn super_walk_reaches_the_sink_of_the_base_behind_a_mixin() {
    for call in ["super().run(cmd)", "super().run(cmd=cmd)"] {
        let app = two_bases(&format!("        {call}\n"));
        let parsed = files(&[("base.py", SINK), ("log.py", LOG), ("app.py", &app)]);
        let cpg = CodePropertyGraph::build(&parsed);
        let reached = reached(&parsed, &cpg, "run", "cmd", "return_flow");
        assert!(
            reached
                .iter()
                .any(|loc| loc.file == "base.py" && loc.line == 4 && loc.path.base == "cmd"),
            "{call}: {reached:?}"
        );
    }
}

/// The class from outside comes first in the method order: it may have the method.
#[test]
fn super_no_edge_behind_an_outside_base() {
    let base = "class Base:\n    def handle_data(self, data):\n        return data\n";
    let app = "import html.parser\nfrom base import Base\nclass Job(html.parser.HTMLParser, Base):\n    def handle_data(self, data):\n        super().handle_data(data)\n        super().handle_data(data=data)\n";
    let parsed = files(&[("base.py", base), ("app.py", app)]);
    let cpg = CodePropertyGraph::build(&parsed);
    assert_eq!(argument_edges(&cpg), BTreeSet::new());
}

/// `from pkg import Base` where the package file takes `Base` with a star import.
fn reexported(body: &str) -> String {
    format!("from pkg import Base\nclass Job(Base):\n    def run(self, cmd):\n{body}")
}

const STAR: &str = "from .base import *\n";

#[test]
fn super_through_a_star_reexport_binds_positional_and_keyword_arguments() {
    let base = "class Base:\n    def run(self, mode, cmd):\n        return cmd\n";
    for call in ["super().run(1, cmd)", "super().run(cmd=cmd, mode=1)"] {
        let app = reexported(&format!("        {call}\n"));
        let parsed = files(&[
            ("pkg/__init__.py", STAR),
            ("pkg/base.py", base),
            ("app.py", &app),
        ]);
        let cpg = CodePropertyGraph::build(&parsed);
        let expected = (
            "cmd".into(),
            "pkg/base.py".into(),
            "run".into(),
            "cmd".into(),
        );
        assert_eq!(argument_edges(&cpg), BTreeSet::from([expected]), "{call}");
    }
}

#[test]
fn super_through_a_star_reexport_returns_the_result() {
    // The value starts in the base method: only its return can bring it into `app.py`.
    let base =
        "class Base:\n    def run(self, cmd):\n        data = 'tracked'\n        return data\n";
    let app = reexported("        out = super().run(cmd)\n        print(out)\n");
    let parsed = files(&[
        ("pkg/__init__.py", STAR),
        ("pkg/base.py", base),
        ("app.py", &app),
    ]);
    let cpg = CodePropertyGraph::build(&parsed);
    let data = cpg
        .all_defs_of("pkg/base.py", "data")
        .into_iter()
        .next()
        .unwrap();
    let root = cpg.var_node_for_location(&data).unwrap();
    let view = AstOrderView::new(&cpg, &parsed);
    let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
    assert!(trace.frontier_by_root[&root]
        .iter()
        .filter_map(|&node| cpg.to_var_location(node))
        .any(|loc| loc.file == "app.py" && loc.line == 5 && loc.path.base == "out"));
}

#[test]
fn super_walk_reaches_the_sink_of_a_base_behind_a_star_reexport() {
    for call in ["super().run(cmd)", "super().run(cmd=cmd)"] {
        let app = reexported(&format!("        {call}\n"));
        let parsed = files(&[
            ("pkg/__init__.py", STAR),
            ("pkg/base.py", SINK),
            ("app.py", &app),
        ]);
        let cpg = CodePropertyGraph::build(&parsed);
        let reached = reached(&parsed, &cpg, "run", "cmd", "return_flow");
        assert!(
            reached
                .iter()
                .any(|loc| loc.file == "pkg/base.py" && loc.line == 4 && loc.path.base == "cmd"),
            "{call}: {reached:?}"
        );
    }
}

/// Two stars bring two classes of the name: no value goes into either.
#[test]
fn super_no_edge_when_two_stars_bring_two_classes() {
    let app = reexported("        super().run(cmd)\n        super().run(cmd=cmd)\n");
    let parsed = files(&[
        (
            "pkg/__init__.py",
            "from .base import *\nfrom .other import *\n",
        ),
        ("pkg/base.py", SINK),
        ("pkg/other.py", SINK),
        ("app.py", &app),
    ]);
    let cpg = CodePropertyGraph::build(&parsed);
    assert_eq!(argument_edges(&cpg), BTreeSet::new());
}
