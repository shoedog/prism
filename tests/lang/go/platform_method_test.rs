use super::test_support::load_graph;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn platform_method_sets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_platform_methods");
    let mut failures = Vec::new();
    for row in include_str!("../../fixtures/go_platform_methods/expected.tsv").lines() {
        if row.starts_with('#') {
            continue;
        }
        let (package, rows) = row.split_once('\t').unwrap();
        let graph = load_graph(&root.join(package));
        for spec in rows.split("; ") {
            let (call, targets) = spec.split_once(" = ").unwrap();
            let (file, call) = call.split_once(':').unwrap();
            let (line, name) = call.split_once(' ').unwrap();
            let line = line.parse::<usize>().unwrap();
            let sites: Vec<_> = graph
                .calls
                .values()
                .flatten()
                .filter(|site| {
                    site.caller.file == file && site.line == line && site.callee_name == name
                })
                .collect();
            assert_eq!(sites.len(), 1, "{package}/{file}:{line} {name}");
            let outcome = graph.resolve_call_site_full(sites[0]);
            let mut actual = BTreeSet::new();
            for hit in outcome.resolved {
                if hit.confidence != ResolutionConfidence::Exact
                    || hit.kind != ResolutionKind::InterfaceDispatch
                {
                    failures.push(format!("{package}/{file}:{line} unexpected grade: {hit:?}"));
                }
                actual.insert(format!("{}:{}", hit.target.file, hit.target.start_line));
            }
            let expected = targets
                .split_whitespace()
                .filter(|target| *target != "-")
                .map(str::to_owned)
                .collect();
            if actual != expected {
                failures.push(format!(
                    "{package}/{file}:{line} {name}: expected {expected:?}, got {actual:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
