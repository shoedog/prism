use super::*;
use crate::resolution::{ResolutionConfidence, ResolutionKind};

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    caller: String,
    sources: BTreeMap<String, String>,
    initializer: Option<String>,
}

#[test]
fn constructor_import_routes_match_python_programs() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("import_programs.json")).unwrap();
    let mut failures = Vec::new();
    for case in cases {
        let sources: Vec<_> = case
            .sources
            .iter()
            .map(|(file, source)| (file.as_str(), source.as_str()))
            .collect();
        let line = case.sources[&case.caller]
            .lines()
            .position(|line| line.contains("# SITE"))
            .unwrap()
            + 1;
        let graph = CallGraph::build(&fixture(&sources));
        let forward: BTreeSet<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == case.caller && site.line == line)
            .flat_map(|site| graph.resolve_call_site(site))
            .filter(|hit| hit.kind == ResolutionKind::PythonConstructorCall)
            .map(|hit| {
                assert_eq!(hit.confidence, ResolutionConfidence::Exact);
                (
                    hit.target.file.as_str(),
                    hit.target.start_line,
                    hit.target.name.as_str(),
                )
            })
            .collect();
        let reverse: BTreeSet<_> = graph
            .python_constructors
            .incoming()
            .filter(|(_, site)| site.caller.file == case.caller && site.line == line)
            .map(|(target, _)| {
                (
                    target.file.as_str(),
                    target.start_line,
                    target.name.as_str(),
                )
            })
            .collect();
        let expected: BTreeSet<_> = case
            .initializer
            .as_deref()
            .map(|path| (path, 2, "__init__"))
            .into_iter()
            .collect();
        if forward != expected || reverse != expected {
            failures.push(format!(
                "{}: expected {expected:?}, got forward {forward:?} and reverse {reverse:?}",
                case.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn constructor_import_argument_flow_follows_reexport_edits_across_cache_paths() {
    use crate::cpg::{CodePropertyGraph, CpgContext, CpgEdge};
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};
    use crate::data_flow::VarAccessKind;
    use petgraph::visit::EdgeRef;

    let init = "class C:\n    def __init__(self, pos, *, key):\n        self.values = pos, key\n";
    let make_sources = |export: &str| {
        BTreeMap::from([
            (
                "app.py".to_owned(),
                "import p\ndef run(a, b):\n    return p.C(a, key=b)\n".to_owned(),
            ),
            ("p/__init__.py".to_owned(), export.to_owned()),
            ("p/model.py".to_owned(), init.to_owned()),
            ("p/other.py".to_owned(), init.to_owned()),
            ("spare1.py".to_owned(), String::new()),
            ("spare2.py".to_owned(), String::new()),
        ])
    };
    let parse = |sources: &BTreeMap<String, String>| {
        fixture(
            &sources
                .iter()
                .map(|(file, text)| (file.as_str(), text.as_str()))
                .collect::<Vec<_>>(),
        )
    };
    let observe = |cpg: &CodePropertyGraph, target: &str| {
        let graph = &cpg.call_graph;
        let forward: Vec<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == "app.py" && site.line == 3)
            .flat_map(|site| graph.resolve_call_site(site))
            .map(|hit| (hit.target.file.as_str(), hit.kind))
            .collect();
        assert_eq!(forward, [(target, ResolutionKind::PythonConstructorCall)]);
        let reverse: Vec<_> = graph
            .python_constructors
            .incoming()
            .map(|(id, site)| (id.file.as_str(), site.caller.file.as_str(), site.line))
            .collect();
        assert_eq!(reverse, [(target, "app.py", 3)]);
        let bindings: BTreeSet<_> = cpg
            .graph
            .edge_references()
            .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .filter_map(|edge| {
                let from = cpg.to_var_location(edge.source())?;
                let to = cpg.to_var_location(edge.target())?;
                (from.file == "app.py"
                    && from.line == 3
                    && to.kind == VarAccessKind::Def
                    && to.function == "__init__")
                    .then_some((from.path.base, to.file, to.path.base))
            })
            .collect();
        assert_eq!(
            bindings,
            BTreeSet::from([
                ("a".to_owned(), target.to_owned(), "pos".to_owned()),
                ("b".to_owned(), target.to_owned(), "key".to_owned()),
            ])
        );
    };

    let original = make_sources("from .model import C\n");
    let hashes = compute_file_hashes(&original);
    let files = parse(&original);
    let cold = CodePropertyGraph::build(&files);
    observe(&cold, "p/model.py");
    let cache = tempfile::tempdir().unwrap();
    assert_eq!(
        save_cache(&cold, &hashes, false, cache.path()).unwrap(),
        SaveOutcome::Saved
    );
    let CacheResult::Hit(restored) = load_cache(&hashes, false, cache.path()) else {
        panic!("expected full cache hit");
    };
    observe(&restored, "p/model.py");

    let updated = make_sources("from .other import C\n");
    let updated_hashes = compute_file_hashes(&updated);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&updated_hashes, false, cache.path())
    else {
        panic!("expected partial hit for the re-export edit");
    };
    assert_eq!(changed_files, BTreeSet::from(["p/__init__.py".to_owned()]));
    let files = parse(&updated);
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    observe(&partial, "p/other.py");
    observe(&CodePropertyGraph::build(&files), "p/other.py");

    let diff = crate::diff::DiffInput::parse_unified_diff(
        "--- a/app.py\n+++ b/app.py\n@@ -3 +3 @@\n+changed\n",
    );
    let scoped = CpgContext::build_scoped(&files, &diff, None);
    assert_eq!(
        scoped.scope.as_ref().unwrap().scoped_files,
        BTreeSet::from(["app.py".to_owned(), "p/other.py".to_owned(),])
    );
    observe(&scoped.cpg, "p/other.py");
}
