//! Two calls of one function on one line (#1325): the walk enters the call whose argument the
//! value is, as it does when the calls stand on two lines.

use std::collections::BTreeSet;

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::trace::Relation;
use super::trace_descent_tests::occurrence;
use super::{CodePropertyGraph, CpgNode, LossReason, ReturnFlowMode, VarAccess};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

/// What one value reaches: `line:name` for each variable, `>line:name` for each refused parameter
/// with the reason, and the first bytes of the calls that the walk enters.
#[derive(Debug, Default, PartialEq)]
struct Reach {
    places: BTreeSet<String>,
    refused: BTreeSet<String>,
    entered: BTreeSet<usize>,
}

fn place(cpg: &CodePropertyGraph, node: NodeIndex) -> Option<String> {
    let CpgNode::Variable { path, line, .. } = cpg.node(node) else {
        return None;
    };
    Some(format!("{line}:{path}"))
}

/// The read of the bare name at byte `at`.
fn read_at(cpg: &CodePropertyGraph, at: usize) -> NodeIndex {
    let bare = |&node: &NodeIndex| {
        matches!(cpg.node(node), CpgNode::Variable { path, start_byte, access: VarAccess::Use, .. }
        if *start_byte == at && path.fields.is_empty())
    };
    let mut found = cpg.node_indices().filter(bare);
    let node = found.next().expect("no read at the mark");
    assert!(found.next().is_none(), "two reads at byte {at}");
    node
}

/// Walks from the read at the `«` in `marked` (the mark is taken out).
fn walk(language: Language, ext: &str, marked: &str) -> Reach {
    let at = marked.find('«').expect("a marked read");
    let source = marked.replace('«', "");
    let files = parse_files(language, &[("a", &source)], ext);
    let cpg = CodePropertyGraph::build(&files);
    let root = read_at(&cpg, at);
    let view = AstOrderView::new(&cpg, &files);
    let trace = cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
    let entered = trace.parents_by_root.iter();
    Reach {
        places: trace.frontier_by_root[&root]
            .iter()
            .filter(|&&node| node != root)
            .filter_map(|&node| place(&cpg, node))
            .collect(),
        refused: (trace.boundary.iter())
            .filter_map(|edge| Some(format!("{} {}", place(&cpg, edge.to)?, edge.reason)))
            .collect(),
        entered: entered
            .filter(|(_, (_, relation))| *relation == Relation::CallDescent)
            .filter_map(|(&(_, to), &(from, _))| Some(cpg.binding_site(from, to).ok()?.start_byte))
            .collect(),
    }
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// The first lines of a program in each language: `total` hands its parameter `p` to `sink` on
/// line 3 and back on line 4. The caller starts on line 6.
const HEADS: [(Language, &str, &str, &str, &str); 8] = [
    (Language::Go, "go", "package a\nfunc total(p int) int {\n\tsink(p)\n\treturn p\n}\nfunc run(a, b int) int {\n", "\n}\n", ""),
    (Language::Python, "py", "\ndef total(p):\n    sink(p)\n    return p\n\ndef run(a, b):\n", "\n", ""),
    (Language::JavaScript, "js", "\nfunction total(p) {\n  sink(p);\n  return p;\n}\nfunction run(a, b) {\n", "\n}\n", ";"),
    (Language::TypeScript, "ts", "\nfunction total(p: number) {\n  sink(p);\n  return p;\n}\nfunction run(a: number, b: number) {\n", "\n}\n", ";"),
    (Language::Tsx, "tsx", "\nfunction total(p: number) {\n  sink(p);\n  return p;\n}\nfunction run(a: number, b: number) {\n", "\n}\n", ";"),
    (Language::C, "c", "\nint total(int p) {\n  sink(p);\n  return p;\n}\nint run(int a, int b) {\n", "\n}\n", ";"),
    (Language::Cpp, "cpp", "\nint total(int p) {\n  sink(p);\n  return p;\n}\nint run(int a, int b) {\n", "\n}\n", ";"),
    (Language::Rust, "rs", "\nfn total(p: i32) -> i32 {\n  sink(p);\n  return p;\n}\nfn run(a: i32, b: i32) -> i32 {\n", "\n}\n", ";"),
];

fn in_every_language(body: &str, check: impl Fn(&str, Reach, usize)) {
    for (language, ext, head, tail, end) in HEADS {
        let source = format!("{head}  {body}{end}{tail}");
        let body_at = head.len() + 2;
        check(ext, walk(language, ext, &source), body_at);
    }
}

#[test]
fn each_of_two_calls_side_by_side_takes_its_own_argument() {
    for (body, call) in [
        ("return total(«a) - total(b)", 7),
        ("return total(a) - total(«b)", 18),
    ] {
        in_every_language(body, |ext, reach, at| {
            assert_eq!(
                reach.places,
                set(&["2:p", "3:p", "4:p"]),
                "{ext}: {body}: {reach:?}"
            );
            assert_eq!(reach.refused, set(&[]), "{ext}: {body}");
            assert_eq!(reach.entered, [at + call].into(), "{ext}: {body}");
        });
    }
}

/// One name read twice on a line, in the languages whose graph keeps the second read.
#[test]
fn two_reads_of_one_name_have_the_call_they_stand_in() {
    for (language, ext, head, tail, end) in HEADS {
        if !matches!(ext, "go" | "py" | "js" | "ts" | "tsx") {
            continue;
        }
        for (body, call) in [("total(«a); total(a)", 2), ("total(a); total(«a)", 12)] {
            let reach = walk(language, ext, &format!("{head}  {body}{end}{tail}"));
            assert_eq!(reach.entered, [head.len() + call].into(), "{ext}: {body}");
            assert_eq!(reach.refused, set(&[]), "{ext}: {body}");
        }
    }
}

/// The equality that states the rule: the same calls on two lines reach the same places in `total`.
#[test]
fn control_two_calls_on_two_lines() {
    for (language, ext, head, tail, end) in HEADS {
        let source = format!("{head}  total(«a){end}\n  total(b){end}{tail}");
        let reach = walk(language, ext, &source);
        assert_eq!(reach.places, set(&["2:p", "3:p", "4:p"]), "{ext}");
        assert_eq!(reach.entered, [head.len() + 2].into(), "{ext}");
    }
}

#[test]
fn a_nested_call_binds_the_argument_and_the_outer_call_does_not() {
    in_every_language("return total(total(«a))", |ext, reach, at| {
        assert_eq!(reach.places, set(&["2:p", "3:p", "4:p"]), "{ext}");
        assert_eq!(reach.entered, [at + 13].into(), "{ext}: {reach:?}");
    });
}

const TWO: &str = "package a\nfunc f(p, q int) int {\n\tuse(p)\n\tuse(q)\n\treturn 1\n}\n";

#[test]
fn an_argument_beside_a_nested_call_belongs_to_the_outer_one() {
    let run = |body: &str| {
        walk(
            Language::Go,
            "go",
            &format!("{TWO}func run(a, b int) {{\n\t{body}\n}}\n"),
        )
    };
    let at = TWO.len() + "func run(a, b int) {\n\t".len();
    let outer = run("f(«a, f(b, 1))");
    assert_eq!(outer.places, set(&["2:p", "3:p"]));
    assert_eq!(outer.entered, [at].into());
    // `b` is the first argument of the inner call: it reaches `p`, not the outer call's `q`.
    let inner = run("f(a, f(«b, 1))");
    assert_eq!(inner.places, set(&["2:p", "3:p"]));
    assert_eq!(inner.entered, [at + 5].into());
    let wrapped = run("f(\n\t\ta,\n\t\tf(\n\t\t\t«b,\n\t\t\t1,\n\t\t),\n\t)");
    assert_eq!(wrapped.places, set(&["2:p", "3:p"]));
    assert_eq!(wrapped.entered, [at + 10].into());
}

#[test]
fn each_call_of_a_chain_takes_its_own_argument() {
    let head = "class T {\n  f(p) {\n    sink(p);\n    return this;\n  }\n}\nfunction run(a, b) {\n  const t = new T();\n";
    for (body, call) in [
        ("t.f(«a).f(b);", "t.f(a)"),
        ("t.f(a).f(«b);", "t.f(a).f(b)"),
    ] {
        let source = format!("{head}  {body}\n}}\n");
        let files = parse_files(
            Language::JavaScript,
            &[("a", &source.replace('«', ""))],
            "js",
        );
        let cpg = CodePropertyGraph::build(&files);
        let from = occurrence(&cpg, source.find('«').unwrap(), VarAccess::Use);
        let to = occurrence(&cpg, source.find("p)").unwrap(), VarAccess::Def);
        let site = cpg.binding_site(from, to).unwrap();
        assert_eq!(
            &source.replace('«', "")[site.start_byte..site.end_byte],
            call,
            "{body}"
        );
    }
}

/// `x.f(x.f(y))`: the second `x` is the receiver of the inner call and begins the argument of the
/// outer one, so it enters through the outer call, as `x` in `g(x.f(y))` does.
#[test]
fn the_receiver_of_a_nested_call_belongs_to_the_outer_call() {
    let head = "package a\ntype T struct{ v int }\nfunc (t T) f(p T) T {\n\tuse(p)\n\treturn p\n}\nfunc run(x, y, z T) {\n\t";
    let run = |body: &str| walk(Language::Go, "go", &format!("{head}{body}\n}}\n"));
    let receiver = run("z.f(«x.f(y))");
    assert_eq!(receiver.places, set(&["3:p", "4:p", "5:p"]));
    assert_eq!(receiver.entered, [head.len()].into());
    let argument = run("z.f(x.f(«y))");
    assert_eq!(argument.places, set(&["3:p", "4:p", "5:p"]));
    assert_eq!(argument.entered, [head.len() + 4].into());
}

/// The same when the receiver does not begin with the value: in parentheses, or as the result of a
/// call. Here the inner `f` returns its receiver, so `x` truly enters `p` through the outer call.
#[test]
fn a_value_inside_a_receiver_belongs_to_the_outer_call() {
    let head = "class T {\n f(p: T): T {\n  sink(p);\n  return this;\n }\n}\nfunction run(z: T, y: T) {\n const x: T = new T();\n return ";
    let run = walk(
        Language::TypeScript,
        "ts",
        &format!("{head}z.f((«x).f(y));\n}}\n"),
    );
    assert_eq!(run.places, set(&["2:p", "3:p"]));
    assert_eq!(run.entered, [head.len()].into());
    for (language, ext) in [(Language::TypeScript, "ts"), (Language::JavaScript, "js")] {
        let marked = "class T {\n f(p) {\n  sink(p);\n  return this;\n }\n}\nfunction same(v) { return v; }\nfunction run(z, y) {\n const x = new T();\n return z.f(same(«x).f(y));\n}\n";
        let source = marked.replace('«', "");
        let files = parse_files(language, &[("a", &source)], ext);
        let cpg = CodePropertyGraph::build(&files);
        let from = read_at(&cpg, marked.find('«').unwrap());
        let to = occurrence(&cpg, source.find("p)").unwrap(), VarAccess::Def);
        let site = cpg.binding_site(from, to).unwrap();
        assert!(source[site.start_byte..].starts_with("z.f("), "{ext}");
    }
}

/// In Rust a receiver `self` was read from anywhere on the line, so the free `f(a)` beside `self.f`
/// was linked to the method. Each value enters the function that its own call runs.
#[test]
fn a_free_rust_call_beside_a_method_call_keeps_its_own_target() {
    let head = "struct S;\nfn f(q: i32) -> i32 {\n    q\n}\nimpl S {\n    fn f(&self, p: i32) -> i32 {\n        p\n    }\n    fn run(&self, a: i32) -> i32 {\n        ";
    let run = |body: &str| walk(Language::Rust, "rs", &format!("{head}{body}\n    }}\n}}\n"));
    for body in ["self.f(0) + f(«a)", "f(«a) + self.f(0)", "self.f(f(«a))"] {
        let reach = run(body);
        assert!(
            reach.places.is_superset(&set(&["2:q", "3:q"])),
            "{body}: {reach:?}"
        );
        assert!(!reach.places.contains("6:p"), "{body}: {reach:?}");
    }
    let method = run("self.f(«a) + f(0)");
    assert_eq!(method.places, set(&["6:p", "7:p"]));
}

/// A method call in a macro starts at its name; the receiver before it still names the owner.
#[test]
fn a_rust_call_in_a_macro_keeps_its_receiver() {
    let source = "struct S;\nfn f() -> bool {\n    true\n}\nimpl S {\n    fn f(&self) -> bool {\n        true\n    }\n    fn run(&self, a: A) {\n        assert!(self.f());\n        assert!(!self.f() || f());\n        assert!(self .f() && self\n            .f());\n        // through self.\n        f();\n        assert!(a.this.f());\n        assert!(x(0..self.f()) && x(&a[..self.f()]) && x(A { b, ..self.f() }));\n        assert!(self. f() && self /* c */ . /* c */ f /* c */ () && a. /* c */ this.f());\n        assert!(a // not self\n            .f());\n    }\n}\nstruct A { this: B }\n";
    let files = parse_files(Language::Rust, &[("a", source)], "rs");
    let graph = CodePropertyGraph::build(&files).call_graph;
    let mut found: Vec<_> = (graph.calls.values().flatten())
        .filter(|site| site.callee_name == "f")
        .map(|site| {
            let targets = graph.resolve_call_site(site);
            let lines = targets.iter().map(|target| target.target.start_line);
            (site.line, site.start_byte, lines.collect::<Vec<_>>())
        })
        .collect();
    found.sort();
    let found: Vec<_> = found.into_iter().map(|(line, _, to)| (line, to)).collect();
    let method = |line| (line, vec![6]);
    assert_eq!(found[..3], [method(10), method(11), (11, vec![2])]);
    assert_eq!(found[3..5], [method(12), method(13)]);
    // A field named `this` is not the receiver of the function around the call.
    assert_eq!(found[5], (15, vec![2]));
    assert_eq!(found[6].0, 16);
    assert_ne!(found[6], method(16));
    assert_eq!(found[7..10], [method(17), method(17), method(17)]);
    assert_eq!(found[10..12], [method(18), method(18)]);
    assert_eq!(found[12].0, 18);
    assert_ne!(found[12], method(18));
    assert_eq!(found[13].0, 20);
    assert_ne!(found[13], method(20));
}

/// One name, two functions: each value enters the function of its own call only.
#[test]
fn two_targets_of_one_name_stay_apart() {
    let head = "package a\ntype T struct{}\ntype U struct{}\nfunc (t T) f(p int) int {\n\treturn p\n}\nfunc (u U) f(q int) int {\n\treturn q\n}\nfunc run(t T, u U, a, b int) int {\n\t";
    let run = |body: &str| walk(Language::Go, "go", &format!("{head}{body}\n}}\n")).places;
    assert_eq!(run("return t.f(«a) + u.f(b)"), set(&["4:p", "5:p"]));
    assert_eq!(run("return t.f(a) + u.f(«b)"), set(&["7:q", "8:q"]));
    assert_eq!(run("return t.f(u.f(«b))"), set(&["7:q", "8:q"]));
}

/// The way back agrees with the way in: the value that entered the first call leaves into the
/// first name, not into the second.
#[test]
fn a_returned_value_leaves_into_the_name_of_its_own_call() {
    let head = "package a\nfunc total(p int) int {\n\treturn p\n}\nfunc run(a, b int) {\n";
    for (body, wanted, other) in [
        ("\tx, y := total(«a), total(b)", "7:x", "8:y"),
        ("\tx, y := total(a), total(«b)", "8:y", "7:x"),
    ] {
        let source = format!("{head}{body}\n\tuse(x)\n\tuse(y)\n}}\n");
        let reach = walk(Language::Go, "go", &source);
        assert!(reach.places.contains("2:p"), "{body}: {reach:?}");
        assert!(reach.places.contains(wanted), "{body}: {reach:?}");
        assert!(!reach.places.contains(other), "{body}: {reach:?}");
    }
}

#[test]
fn a_call_in_a_callback_binds_its_own_argument() {
    let two = "function total(p, k) {\n  sink(p);\n  return k;\n}\nfunction run(a, b) {\n  ";
    let run = |body: &str| walk(Language::JavaScript, "js", &format!("{two}{body}\n}}\n"));
    for body in [
        "total(«a, () => total(b));",
        "total(«a, function () { total(b); });",
    ] {
        let reach = run(body);
        assert!(reach.places.contains("1:p"), "{body}: {reach:?}");
        assert_eq!(reach.entered, [two.len()].into(), "{body}");
    }
    let go = walk(
        Language::Go,
        "go",
        &format!("{TWO}func run(a, b int) {{\n\tf(a, func() int {{ return f(«b, 1) }}())\n}}\n"),
    );
    assert_eq!(go.places, set(&["2:p", "3:p"]), "{go:?}");
}

/// Refused as before: a possible target, and a call of the name that does not hold the value.
#[test]
fn control_the_other_refusals_stay() {
    let two =
        "function id(p) {\n  sink(p);\n}\nfunction run(a, other) {\n  log(«a); id(other);\n}\n";
    let reach = walk(Language::JavaScript, "js", two);
    assert!(!reach.places.contains("1:p"), "{reach:?}");
    assert_eq!(reach.refused, set(&[]));
    // Recursion is still the boundary `self_param`, whatever stands beside it.
    let own = "function f(p) {\n  return f(«p) - f(1);\n}\n";
    let reach = walk(Language::JavaScript, "js", own);
    assert_eq!(reach.refused, set(&["1:p self_param"]), "{reach:?}");
}

/// Known limit: in a macro, a receiver in parentheses is not read, so the call counts as a free one,
/// whatever stands beside it.
#[test]
fn limit_a_grouped_receiver_in_a_rust_macro_is_not_read() {
    for beside in ["true", "self.f()"] {
        let source = format!("fn f() -> bool {{\n    false\n}}\nstruct S;\nimpl S {{\n    fn f(&self) -> bool {{\n        true\n    }}\n    fn run(&self) {{\n        assert_eq!({beside}, (&*self).f());\n    }}\n}}\n");
        let files = parse_files(Language::Rust, &[("a", &source)], "rs");
        let graph = CodePropertyGraph::build(&files).call_graph;
        let at = source.find("(&*self).f").unwrap() + "(&*self).".len();
        let mut sites = graph.calls.values().flatten();
        let site = sites.find(|site| site.start_byte == at).unwrap();
        let targets = graph.resolve_call_site(site);
        assert_eq!(targets.len(), 1, "{beside}");
        assert_eq!(targets[0].target.start_line, 1, "{beside}");
    }
}

/// Known limit: Java parameters have no definition in the graph (#945), so no walk enters them.
#[test]
fn limit_java_has_no_parameter_to_enter() {
    let source = "class A {\n  static int total(int p) {\n    return p;\n  }\n  static int run(int a, int b) {\n    return total(«a) - total(b);\n  }\n}\n";
    let reach = walk(Language::Java, "java", source);
    assert_eq!(reach.places, set(&[]), "{reach:?}");
}

/// The rule itself: only an occurrence without bytes stays without a call.
#[test]
fn an_empty_occurrence_in_two_calls_names_none() {
    let source = "function g(p) { sink(p); }\nfunction f(t) {\n  g(g(t));\n}\n";
    let files = parse_files(Language::JavaScript, &[("a", source)], "js");
    let mut cpg = CodePropertyGraph::build(&files);
    let at = source.find("t))").unwrap();
    let from = occurrence(&cpg, at, VarAccess::Use);
    let to = occurrence(&cpg, source.find("p)").unwrap(), VarAccess::Def);
    assert_eq!(cpg.binding_site(from, to).unwrap().start_byte, at - 2);
    let CpgNode::Variable { end_byte, .. } = &mut cpg.graph[from] else {
        unreachable!()
    };
    *end_byte = at;
    assert_eq!(
        cpg.binding_site(from, to).err(),
        Some(LossReason::AmbiguousSite)
    );
}
