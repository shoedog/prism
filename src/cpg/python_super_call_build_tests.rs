//! Cold, cached, partial, refreshed and diff-scoped builds agree on `super()` calls (#1087).

use super::{CodePropertyGraph, CpgContext, CpgEdge};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::data_flow::VarAccessKind;
use crate::diff::DiffInput;
use crate::languages::Language;
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type Sources = BTreeMap<String, String>;

fn sources(changes: &[(&str, &str)]) -> Sources {
    let mut sources: Sources = [
        ("root.py", "class Root:\n    def go(self, x):\n        return x\n"),
        ("middle.py", "from root import Root\nclass Middle(Root):\n    pass\n"),
        (
            "a.py",
            "from middle import Middle\nclass A(Middle):\n    def go(self, x):\n        super().go(x)\n",
        ),
        (
            "b.py",
            "from root import Root\nclass B(Root):\n    def go(self, x):\n        return x\n",
        ),
        ("x.py", "class X:\n    pass\n"),
        (
            "ab.py",
            "from a import A\nfrom x import X\nclass AB(A, X):\n    pass\n",
        ),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_owned(), text.to_owned()))
    .collect();
    for i in 0..10 {
        sources.insert(format!("extra{i}.py"), "# out of scope\n".into());
    }
    for (path, text) in changes {
        sources.insert((*path).to_owned(), (*text).to_owned());
    }
    sources
}

const DISAGREEING: &str = "from a import A\nfrom b import B\nclass AB(A, B):\n    pass\n";
const MIDDLE_GETS_IT: &str =
    "from root import Root\nclass Middle(Root):\n    def go(self, y):\n        return y\n";
const RENAMED_BASE: &str = "class Root:\n    def go(self, renamed):\n        return renamed\n";

fn parse(sources: &Sources) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, text)| {
            (
                path.clone(),
                ParsedFile::parse(path, text, Language::Python).unwrap(),
            )
        })
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Snapshot {
    /// `(file, line, kind)` of every target of the `super()` call in `a.py`.
    targets: BTreeSet<(String, usize, &'static str)>,
    /// `(file, formal)` the argument of that call flows into.
    formals: BTreeSet<(String, String)>,
}

fn snapshot(cpg: &CodePropertyGraph) -> Snapshot {
    let graph = &cpg.call_graph;
    let targets = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.file == "a.py" && site.callee_name == "go")
        .flat_map(|site| graph.resolve_call_site_binding(site).resolved)
        .map(|r| (r.target.file.clone(), r.target.start_line, r.kind.as_str()))
        .collect();
    let formals = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.file == "a.py" && to.file != "a.py" && to.kind == VarAccessKind::Def)
                .then_some((to.file, to.path.base))
        })
        .collect();
    Snapshot { targets, formals }
}

fn certain(file: &str, line: usize, formal: &str) -> Snapshot {
    Snapshot {
        targets: BTreeSet::from([(file.to_owned(), line, "python_super_call")]),
        formals: BTreeSet::from([(file.to_owned(), formal.to_owned())]),
    }
}

#[test]
fn python_super_call_cached_partial_and_scoped_edits_match_cold() {
    let root = || certain("root.py", 2, "x");
    let edits = [
        // (a) the base changes
        (
            vec![],
            ("root.py", RENAMED_BASE),
            root(),
            certain("root.py", 2, "renamed"),
        ),
        // (b) the middle class gets the method
        (
            vec![],
            ("middle.py", MIDDLE_GETS_IT),
            root(),
            certain("middle.py", 3, "y"),
        ),
        // (c) an unchanged caller loses its target
        (vec![], ("ab.py", DISAGREEING), root(), Snapshot::default()),
        // (d) and gets it back
        (
            vec![("ab.py", DISAGREEING)],
            (
                "ab.py",
                "from a import A\nfrom x import X\nclass AB(A, X):\n    pass\n",
            ),
            Snapshot::default(),
            root(),
        ),
    ];
    for (initial, (path, text), before, after) in edits {
        let original = sources(&initial);
        let mut edited = original.clone();
        edited.insert(path.to_owned(), text.to_owned());
        let cache = tempfile::tempdir().unwrap();
        let first = CodePropertyGraph::build(&parse(&original));
        assert_eq!(snapshot(&first), before, "{path}: before");
        save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();

        let hashes = compute_file_hashes(&edited);
        let parsed = parse(&edited);
        let cold = CodePropertyGraph::build(&parsed);
        assert_eq!(snapshot(&cold), after, "{path}: cold");
        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("{path}: expected a partial hit");
        };
        assert_eq!(changed_files, BTreeSet::from([path.to_owned()]));
        let partial = CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &parsed,
            None,
        );
        assert_eq!(snapshot(&partial), after, "{path}: partial");
        let updated = tempfile::tempdir().unwrap();
        save_cache(&partial, &hashes, false, updated.path()).unwrap();
        let CacheResult::Hit(stored) = load_cache(&hashes, false, updated.path()) else {
            panic!("{path}: expected a stored hit");
        };
        assert_eq!(snapshot(&stored), after, "{path}: stored");
        let diff = DiffInput::parse_unified_diff(&format!(
            "--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-old\n+new\n"
        ));
        let scoped = CpgContext::build_scoped(&parsed, &diff, None);
        let scope = scoped.scope.as_ref().expect("expected a scoped build");
        assert!(
            scope.scoped_files.contains("a.py") && scope.scoped_files.contains(path),
            "{path}: {:?}",
            scope.scoped_files
        );
        assert_eq!(snapshot(&scoped.cpg), after, "{path}: scoped");
    }
}

fn write(root: &std::path::Path, sources: &Sources) {
    for (path, text) in sources {
        std::fs::write(root.join(path), text).unwrap();
    }
}

#[test]
fn python_super_call_refresh_follows_an_added_and_a_removed_subclass() {
    let dir = tempfile::tempdir().unwrap();
    let without = {
        let mut sources = sources(&[]);
        sources.remove("ab.py");
        sources
    };
    write(dir.path(), &without);
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let mut index = NavigationIndex::build(&repo);
    assert_eq!(snapshot(&index.cpg), certain("root.py", 2, "x"));
    let changed = BTreeSet::from(["ab.py".to_owned()]);
    for (subclass, expected) in [
        // (e) the file with `AB` is added
        (Some(DISAGREEING), Snapshot::default()),
        // (f) and removed
        (None, certain("root.py", 2, "x")),
    ] {
        match subclass {
            Some(text) => std::fs::write(dir.path().join("ab.py"), text).unwrap(),
            None => std::fs::remove_file(dir.path().join("ab.py")).unwrap(),
        }
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        index = NavigationIndex::build_incremental_from_previous(&index, &repo, &changed);
        assert_eq!(snapshot(&index.cpg), expected, "{subclass:?}: refreshed");
        let cold = NavigationIndex::build(&repo);
        assert_eq!(snapshot(&cold.cpg), expected, "{subclass:?}: cold");
    }
}
