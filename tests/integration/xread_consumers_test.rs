use crate::common::*;
use petgraph::visit::EdgeRef;
use prism::cpg::{CpgEdge, CpgNode};

#[test]
fn xread_cross_owner() {
    for (language, path, prefix, suffix) in [
        (Language::C, "a.c", "", ""),
        (Language::Cpp, "a.cpp", "", ""),
        (Language::Java, "A.java", "class A {\n", "}\n"),
    ] {
        let source=format!("{prefix}int g(int x) {{ return x; }}\nvoid empty() {{}}\nint f(int u) {{ int y=g(u); return y; }}\n{suffix}");
        let p = ParsedFile::parse(path, &source, language).unwrap();
        let empty = p
            .all_functions()
            .into_iter()
            .find(|n| p.dfg_owner_name(n).as_deref() == Some("empty"))
            .unwrap();
        assert!(p
            .assignment_lvalue_spans_on_lines(&empty, &(1..=10).collect())
            .is_empty());
        let g = CodePropertyGraph::build(&BTreeMap::from([(path.to_string(), p)]));
        let mut arguments = 0;
        let mut returns = 0;
        for e in g.graph.edge_references() {
            if matches!(e.weight(), CpgEdge::DataFlow(_))
                && matches!((&g.graph[e.source()],&g.graph[e.target()]),(CpgNode::Variable{function:a,..},CpgNode::Variable{function:b,..}) if a=="f" && b=="g")
            {
                arguments += 1;
            }
            if matches!(e.weight(), CpgEdge::ReturnFlow { .. }) {
                returns += 1;
            }
            assert!(
                !matches!(&g.graph[e.target()],CpgNode::Variable{function,..} if function=="empty")
            );
        }
        // Java resolves g(u) via implicit-this, but formal_parameter extraction
        // supplies no binding targets today. No #818 slice adds parameter support.
        assert_eq!(
            arguments > 0,
            language != Language::Java,
            "{language:?}: args={arguments}"
        );
        assert!(returns > 0, "{language:?}: returns={returns}");
        assert!(g.function_node(path, "f").is_some());
        assert!(g.function_node(path, "g").is_some());
        assert!(g.function_node(path, "empty").is_some());
    }
}
