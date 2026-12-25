use super::CodePropertyGraph;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::navigation::queries::dfg_edge_dump;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Row {
    id: String,
    files: BTreeMap<String, String>,
    expected: Vec<(String, String, String)>,
}

#[test]
fn python_receiver_positional_bindings() {
    let rows: Vec<Row> = serde_json::from_str(include_str!(
        "../../tests/fixtures/python_positional_receiver/rows.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    for row in rows {
        let files = row
            .files
            .iter()
            .map(|(path, source)| {
                let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
                assert_eq!(parsed.parse_error_count, 0, "{} in {path}", row.id);
                (path.clone(), parsed)
            })
            .collect();
        let source_line = marker_line(&row.files["app.py"], "# site").unwrap();
        let (target_file, target_line) = row
            .files
            .iter()
            .find_map(|(path, source)| {
                let lines = source.lines().collect::<Vec<_>>();
                let mut line = marker_line(source, "# target")?;
                while line > 1 && lines[line - 2].trim_start().starts_with('@') {
                    line -= 1;
                }
                Some((path, line))
            })
            .unwrap();
        for (route, graph) in [
            ("parallel", CodePropertyGraph::build(&files)),
            (
                "serial",
                super::step5b_reference::with_serial(|| CodePropertyGraph::build(&files)),
            ),
            (
                "legacy",
                super::callee_legacy::with_legacy(|| CodePropertyGraph::build(&files)),
            ),
        ] {
            let actual = bindings(&graph, source_line, target_file, target_line);
            if actual != row.expected {
                failures.push(format!(
                    "{} ({route}) expected {:?}, got {actual:?}",
                    row.id, row.expected
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn bindings(
    graph: &CodePropertyGraph,
    source_line: usize,
    target_file: &str,
    target_line: usize,
) -> Vec<(String, String, String)> {
    let mut actual = dfg_edge_dump(graph)
        .into_iter()
        .filter(|edge| {
            edge.from.file == "app.py"
                && edge.from.line == source_line
                && edge.from.access == "use"
                && edge.to.file == target_file
                && edge.to.line == target_line
                && edge.to.access == "def"
        })
        .map(|edge| {
            (
                edge.from.path.base,
                edge.to.path.base,
                edge.confidence.to_owned(),
            )
        })
        .collect::<Vec<_>>();
    actual.sort();
    actual
}

fn marker_line(source: &str, marker: &str) -> Option<usize> {
    source
        .lines()
        .position(|line| line.ends_with(marker))
        .map(|line| line + 1)
}

#[test]
fn python_receiver_is_recomputed_on_partial_cache_hits() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::load_repo;
    use std::fs;

    let repo_dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let app = repo_dir.path().join("app.py");
    let helper = repo_dir.path().join("helper.py");
    let call = "class B:\n    def g(self, a, b=None):\n        print(self, a, b)\n    def run(self, x):\n        B.g(self, x)\n";
    fs::write(&app, call).unwrap();
    fs::write(&helper, "def helper(a):\n    return a\n").unwrap();
    let repo = load_repo(repo_dir.path()).unwrap();
    let initial = NavigationIndex::build_cached_under(&repo, cache.path());
    let expected = bindings(initial.cpg(), 5, "app.py", 2);
    assert_eq!(
        expected,
        [
            ("self".into(), "self".into(), "exact".into()),
            ("x".into(), "a".into(), "exact".into()),
        ]
    );
    let (full, outcome) = NavigationIndex::build_cached_under_observed(&repo, cache.path());
    assert_eq!(outcome, "hit");
    assert_eq!(bindings(full.cpg(), 5, "app.py", 2), expected);

    fs::write(&app, call.replace("B.g(self, x)", "self.g(x)")).unwrap();
    let repo = load_repo(repo_dir.path()).unwrap();
    let (partial, outcome) = NavigationIndex::build_cached_under_observed(&repo, cache.path());
    assert_eq!(outcome, "partial_hit");
    let cold = NavigationIndex::build(&repo);
    let expected = bindings(cold.cpg(), 5, "app.py", 2);
    assert_eq!(expected, [("x".into(), "a".into(), "exact".into())]);
    assert_eq!(bindings(partial.cpg(), 5, "app.py", 2), expected);
}
