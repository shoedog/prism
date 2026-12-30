use super::*;
use crate::languages::Language;

/// The shortcut before the identity checks drops no callback flow, whatever the spelling. A
/// traced run does not take the shortcut, so it is the reference.
#[test]
fn the_method_name_shortcut_drops_no_callback() {
    let calls = [
        ("xs.map(f);", true, 1),
        ("xs['map'](f);", true, 1),
        ("xs.m\\u0061p(f);", true, 0),
        ("(xs.map)(f);", true, 1),
        ("(xs.map as any)(f);", true, 1),
        ("xs.map<T>(f);", true, 1),
        ("xs?.map(f);", true, 1),
        ("xs.reduce(f);", true, 1),
        ("xs.other(f);", false, 0),
        ("map(f);", false, 0),
        ("xs[map](f);", false, 0),
    ];
    for (call, listed, flows) in calls {
        let source = format!(
            "function f(p) {{\n  use(p);\n}}\nfunction main(xs) {{\n{call}\n}}\nexport {{}};\n"
        );
        let parsed = ParsedFile::parse("m.tsx", &source, Language::Tsx).unwrap();
        let files = BTreeMap::from([("m.tsx".to_owned(), parsed)]);
        let cpg = CodePropertyGraph::build(&files);
        let step = || {
            CodePropertyGraph::collect_step5b_edges(
                &cpg.call_graph,
                &cpg.var_index,
                &cpg.graph,
                &files,
            )
        };
        let short = step();
        let (full, _) = diagnostic::capture::run(step);
        assert_eq!(short, full, "{call}");
        let label = CpgEdge::DataFlow(LABEL);
        let callbacks = short.iter().filter(|(_, _, edge)| *edge == label);
        assert_eq!(callbacks.count(), flows, "{call}");
        let sites = cpg.call_graph.calls.values().flatten();
        let site = sites
            .filter(|site| site.caller.name == "main")
            .max_by_key(|site| site.end_byte)
            .unwrap();
        assert_eq!(
            syntax::names_listed_method(site, &files["m.tsx"]),
            listed,
            "{call}"
        );
    }
}
