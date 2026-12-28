//! The calls inside a function literal of a package-level Go `var` have the same caller and the
//! same targets without a cache, with a new one, from the CPG cache, from the call-edge sidecar
//! and after a partial rebuild.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::cpg::{CodePropertyGraph, CpgNode};
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{module_graph, queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

const USE: &str = "package p\n\nimport \"example/q\"\n\n\
    var c = &C{Run: func(t *T) {\n\tserve()\n\tt.Go()\n\tq.Do()\n}}\n";
const LIB: &str = "package p\n\ntype C struct{ Run func(*T) }\n\nfunc serve() {}\n";
const T: &str = "package p\n\ntype T struct{}\n\nfunc (*T) Go() {}\n";
const Q: &str = "package q\n\ntype T struct{}\n\nfunc (*T) Go() {}\n\nfunc Do() {}\n";

/// One change to the files as written, and the certain targets of the calls of `use.go` after it.
struct Step {
    name: &'static str,
    edit: (&'static str, String),
    said: Vec<String>,
}

/// `caller callee target` of each call with a target.
fn said(caller: &str, targets: &[&str]) -> Vec<String> {
    targets.iter().map(|t| format!("{caller} {t}")).collect()
}

const GO: &str = "Go t.go:5";
const DO: &str = "Do q/q.go:7";
const SERVE: &str = "serve lib.go:5";

fn steps() -> Vec<Step> {
    let caller = "<anon@5:17>";
    let step = |name, path, text: String, said| Step {
        name,
        edit: (path, text),
        said,
    };
    let use_go = |from: &str, to: &str| {
        assert!(USE.contains(from), "{from}");
        USE.replace(from, to)
    };
    vec![
        step(
            "the callee has another name",
            "lib.go",
            LIB.replace("serve", "other"),
            said(caller, &[DO, GO]),
        ),
        step(
            "the callee moves",
            "lib.go",
            LIB.replace("func serve", "\n\nfunc serve"),
            said(caller, &[DO, GO, "serve lib.go:7"]),
        ),
        step(
            "the method has another name",
            "t.go",
            T.replace("Go", "Went"),
            said(caller, &[DO, SERVE]),
        ),
        step(
            "the parameter has another type",
            "use.go",
            use_go("t *T", "t *q.T"),
            said(caller, &[DO, "Go q/q.go:5", SERVE]),
        ),
        step(
            "the parameter hides the function",
            "use.go",
            use_go("func(t *T)", "func(serve func(), t *T)"),
            said(caller, &[DO, GO]),
        ),
        step(
            "the literal moves",
            "use.go",
            use_go("var c", "var other int\n\nvar c"),
            said("<anon@7:17>", &[DO, GO, SERVE]),
        ),
        step(
            "the literal gets a name",
            "use.go",
            use_go("var c = &C{Run: func(t *T)", "func run(t *T)").replace("}}", "}"),
            said("run", &[DO, GO, SERVE]),
        ),
        step(
            "the variable is gone",
            "use.go",
            "package p\n".into(),
            vec![],
        ),
    ]
}

fn sources() -> BTreeMap<&'static str, String> {
    [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("use.go", USE),
        ("lib.go", LIB),
        ("t.go", T),
        ("q/q.go", Q),
    ]
    .into_iter()
    .map(|(path, text)| (path, text.to_string()))
    .collect()
}

/// The files as written, then each step followed by its undo.
fn sequence() -> Vec<Step> {
    let written = |name, path| Step {
        name,
        edit: (path, sources()[path].clone()),
        said: said("<anon@5:17>", &[DO, GO, SERVE]),
    };
    let mut out = vec![written("as written", "use.go")];
    for step in steps() {
        let undo = written("undone", step.edit.0);
        out.extend([step, undo]);
    }
    out
}

fn write(root: &Path, (path, text): &(&str, String)) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The targets of the calls of `use.go`, from `calls` and the same from `callers`.
fn answers(graph: &CallGraph) -> Vec<String> {
    let said = |sites: Vec<&prism::call_graph::CallSite>| {
        let mut out: Vec<_> = sites
            .into_iter()
            .filter(|site| site.caller.file == "use.go")
            .flat_map(|site| {
                let outcome = graph.resolve_call_site_full(site);
                let targets = outcome.resolved.iter().map(|hit| {
                    assert_eq!(format!("{:?}", hit.confidence), "Exact");
                    let (from, to) = (&site.caller.name, hit.target);
                    format!("{from} {} {}:{}", to.name, to.file, to.start_line)
                });
                targets.collect::<Vec<_>>()
            })
            .collect();
        out.sort();
        out
    };
    let by_caller = said(graph.calls.values().flatten().collect());
    let by_callee = said(graph.callers.values().flatten().collect());
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    by_caller
}

/// The calls, the function nodes of `use.go`, and no value of a literal: it is a caller only.
fn check(cpg: &CodePropertyGraph, step: &Step, build: &str) {
    let name = format!("{}: {build}", step.name);
    assert_eq!(answers(&cpg.call_graph), step.said, "{name}");
    let mut functions = BTreeSet::new();
    for node in cpg.graph.node_weights() {
        match node {
            CpgNode::Function { name, file, .. } if file == "use.go" => {
                assert!(functions.insert(name.clone()), "{name}: two nodes");
            }
            CpgNode::Variable { function, .. } => assert!(!function.starts_with('<'), "{name}"),
            _ => {}
        }
    }
    let callers = step.said.iter().filter_map(|row| row.split(' ').next());
    let callers: BTreeSet<_> = callers.map(str::to_string).collect();
    assert_eq!(functions, callers, "{name}");
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for file in sources() {
        write(repo.path(), &file);
    }
    let changed = ["use.go", "lib.go", "t.go", "q/q.go"].map(
        |path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}),
    );
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;
    for (at, step) in sequence().iter().enumerate() {
        write(repo.path(), &step.edit);
        let inputs = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        if at > 0 {
            let CacheResult::PartialHit { changed_files, .. } = load() else {
                panic!("{}: no partial hit", step.name)
            };
            assert_eq!(changed_files, BTreeSet::from([step.edit.0.to_string()]));
        }
        for (build, options) in [("cold", &cold), ("partial", &cached), ("stored", &cached)] {
            let built = build_context(&inputs, options).unwrap();
            check(&built.ctx.cpg, step, build);
            let stored = matches!(load(), CacheResult::Hit(_));
            assert_eq!(stored, build != "cold", "{}: {build}", step.name);
        }
    }
}

/// What the edge queries say, compared whole.
fn queried(session: &NavigationSession) -> Vec<String> {
    let mut out: Vec<_> = [("serve", "lib.go"), ("Go", "t.go"), ("Do", "q/q.go")]
        .into_iter()
        .map(|(name, file)| {
            let found = queries::callers(session, Some(name), Some(file), None, 1);
            format!("{:?}", found.map_err(|e| format!("{e:?}")))
        })
        .collect();
    out.push(format!("{:?}", module_graph::repo_map(session)));
    out
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for file in sources() {
        write(root.path(), &file);
    }
    for step in sequence() {
        write(root.path(), &step.edit);
        let repo = Arc::new(load_repo(root.path()).unwrap());
        let session = |index| NavigationSession {
            repo: repo.clone(),
            index: Arc::new(index),
        };
        let cold = session(NavigationIndex::build(&repo));
        check(cold.index.cpg(), &step, "cold");
        let answers = queried(&cold);
        for (row, query) in ["serve", "Go", "Do"].into_iter().zip(&answers) {
            let caller = step
                .said
                .iter()
                .find(|said| said.contains(&format!(" {row} ")));
            let own = step.name != "the parameter has another type" || row != "Go";
            if let Some(said) = caller.filter(|_| own) {
                let name = said.split(' ').next().unwrap();
                assert!(query.contains(name), "{}: {query}", step.name);
            }
        }
        // The first build after the edit, then the hit on what it stored.
        for hit in [false, true] {
            let cached = session(NavigationIndex::build_cached_under(&repo, cache.path()));
            check(cached.index.cpg(), &step, "navigation");
            assert_eq!(queried(&cached), answers, "{}", step.name);
            let loaded = cached.index.call_edges_loaded_from_cache();
            assert_eq!(loaded, Some(hit), "{}: the call edges", step.name);
        }
    }
}
