//! A descent into a body behind an embedded interface returns to its own call only (#1378).
use prism::ast::ParsedFile;
use prism::cpg::CodePropertyGraph;
use prism::languages::Language;
use std::collections::BTreeMap;

#[test]
fn go_forwarded_descent_keeps_its_physical_call() {
    let caller = "package p
type I interface { M(string) string; Put() }
type J interface { M(string) string }
func Call(x I, input string) string {
    source := input
    result := x.M(source)
    return result
}
";
    let wrapper = "package p
type Wrap struct{ J }
func (Wrap) Put() {}
";
    let method = "package p
type Leaf struct{}
func (Leaf) M(s string) string {
    return s
}
func Concrete(x Leaf, input string) string {
    other := x.M(input)
    return other
}
";
    let mut mismatches = Vec::new();
    for (shape, forwarded, extra, ordinary, asserted, discarded) in [
        ("sole forwarded", true, false, 0, false, false),
        ("several forwarded", true, true, 0, false, false),
        ("mixed with one ordinary", true, false, 1, false, false),
        ("mixed with several ordinary", true, false, 2, false, false),
        ("direct assertion", true, false, 0, true, false),
        ("discarded result", true, false, 0, false, true),
        ("sole ordinary control", false, false, 1, false, false),
        ("several ordinary control", false, false, 2, false, false),
    ] {
        let parse =
            |file: &str, source: &str| ParsedFile::parse(file, source, Language::Go).unwrap();
        let caller = if asserted {
            caller.replace("x I", "x any").replace("x.M(", "x.(I).M(")
        } else if discarded {
            caller.replace(
                "result := x.M(source)\n    return result",
                "x.M(source)\n    return \"discarded\"",
            )
        } else {
            caller.to_owned()
        };
        let mut files = BTreeMap::from([("caller.go".into(), parse("caller.go", &caller))]);
        if forwarded {
            files.insert("wrap.go".into(), parse("wrap.go", wrapper));
            files.insert("leaf.go".into(), parse("leaf.go", method));
            if extra {
                let extra = method
                    .replace("Leaf", "Extra")
                    .replace("Concrete", "ExtraConcrete");
                files.insert("extra.go".into(), parse("extra.go", &extra));
            }
        }
        if ordinary != 0 {
            let own = format!(
                "{}func (Own) Put() {{}}\n",
                method
                    .replace("Leaf", "Own")
                    .replace("Concrete", "OwnConcrete")
            );
            files.insert("own.go".into(), parse("own.go", &own));
            if ordinary == 2 {
                let second = own.replace("Own", "Second");
                files.insert("second.go".into(), parse("second.go", &second));
            }
        }
        let graph = CodePropertyGraph::build(&files);
        let view = prism::reasoning::order::AstOrderView::new(&graph, &files);
        let variable = |file, line, name| {
            graph.nodes_at(file, line).into_iter().find(|&node| {
                matches!(graph.node(node), prism::cpg::CpgNode::Variable { path, .. } if path.base == name)
            }).unwrap()
        };
        let walk = |seed| {
            graph.taint_trace_nodes_with_mode(&[seed], Some(&view), prism::cpg::ReturnFlowMode::On)
        };
        let source = variable("caller.go", 5, "source");
        let trace = walk(source);
        let without_view =
            graph.taint_trace_nodes_with_mode(&[source], None, prism::cpg::ReturnFlowMode::On);
        let mut check = |row, got, want| {
            if got != want {
                mismatches.push(format!("{shape}, {row}: reached={got}, expected {want}"));
            }
        };
        let reached = |file, line, name| {
            trace.frontier_by_root[&source].contains(&variable(file, line, name))
        };
        for file in ["leaf.go", "extra.go"] {
            if files.contains_key(file) {
                check("forwarded body entered", reached(file, 4, "s"), true);
                check(file, reached(file, 8, "other"), false);
                check(
                    "forwarded body entered without a view",
                    without_view.frontier_by_root[&source].contains(&variable(file, 4, "s")),
                    true,
                );
                check(
                    "unrelated concrete return without a view",
                    without_view.frontier_by_root[&source].contains(&variable(file, 8, "other")),
                    false,
                );
                let within = variable(file, 4, "s");
                let body_trace = walk(within);
                let body_reached = |file, line, name| {
                    body_trace.frontier_by_root[&within].contains(&variable(file, line, name))
                };
                check(
                    "body source reaches concrete caller",
                    body_reached(file, 8, "other"),
                    true,
                );
                if !discarded {
                    check(
                        "body source reaches interface caller",
                        body_reached("caller.go", 7, "result"),
                        true,
                    );
                }
            }
        }
        if !discarded {
            check(
                "pre-call source reaches its own result",
                reached("caller.go", 7, "result"),
                true,
            );
        }
        if ordinary != 0 {
            check("ordinary body entered", reached("own.go", 4, "s"), true);
            check(
                "ordinary body, unrelated concrete return",
                reached("own.go", 8, "other"),
                false,
            );
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
