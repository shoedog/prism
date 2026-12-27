//! A written Go call on a local (#1088) has the same answer without a cache, with a new one, from
//! the CPG cache, from the call-edge sidecar and after a partial rebuild. Only the file that
//! declares the hidden function is ever edited.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// `f` calls its parameter, line 5; `g` calls the function, line 10.
const USE: &str =
    "package p\n\nfunc f(helper func(string)) {\n\tx := \"tainted\"\n\thelper(x)\n}\n\n\
    func g() {\n\ty := \"tainted\"\n\thelper(y)\n}\n";
const HELPER: &str = "package p\n\nfunc helper(v string) {\n\tprintln(v)\n}\n";

/// The texts of `h.go` in turn, each with the line of `helper` in it.
const STEPS: &[(&str, Option<usize>)] = &[
    (HELPER, Some(3)),
    (
        "package p\n\nfunc other() {}\n\nfunc helper(v string) {\n\tprintln(v)\n}\n",
        Some(5),
    ),
    (
        "package p\n\nfunc other(v string) {\n\tprintln(v)\n}\n",
        None,
    ),
    (HELPER, Some(3)),
];

fn write(root: &Path, helper: &str) {
    for (path, source) in [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("use.go", USE),
        ("h.go", helper),
    ] {
        std::fs::write(root.join(path), source).unwrap();
    }
}

/// The two calls of `helper` in `use.go`, from `calls` and the same from `callers`.
fn answers(graph: &CallGraph) -> Vec<String> {
    let said = |sites: Vec<&prism::call_graph::CallSite>| {
        let mut out: Vec<_> = sites
            .into_iter()
            .filter(|site| site.caller.file == "use.go" && site.callee_name == "helper")
            .map(|site| {
                let outcome = graph.resolve_call_site_full(site);
                let targets: Vec<_> = outcome
                    .resolved
                    .iter()
                    .map(|hit| {
                        let (id, grade) = (hit.target, hit.confidence);
                        format!("{}:{} {grade:?}", id.file, id.start_line)
                    })
                    .collect();
                format!("{} {targets:?} {:?}", site.caller.name, outcome.drop)
            })
            .collect();
        out.sort();
        out
    };
    let by_caller = said(graph.calls.values().flatten().collect());
    let by_callee = said(graph.callers.get("helper").into_iter().flatten().collect());
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    by_caller
}

fn expected(line: Option<usize>) -> Vec<String> {
    let none = "[] Some(UnknownName)".to_string();
    let g = line.map_or(none.clone(), |l| format!("[\"h.go:{l} Exact\"] None"));
    vec![format!("f {none}"), format!("g {g}")]
}

/// The lines of `h.go` that the value of line `line` of `use.go` reaches.
fn reached(cpg: &CodePropertyGraph, line: usize) -> BTreeSet<usize> {
    cpg.taint_forward(&[("use.go".to_string(), line)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file == "h.go")
        .map(|edge| edge.to.line)
        .collect()
}

fn check(cpg: &CodePropertyGraph, line: Option<usize>, name: &str) {
    assert_eq!(answers(&cpg.call_graph), expected(line), "{name}");
    assert_eq!(reached(cpg, 4), BTreeSet::new(), "{name}: from the local");
    let body = line.map(|l| l + 1);
    let whole = body.is_none_or(|l| reached(cpg, 9).contains(&l));
    assert!(whole, "{name}: from the function");
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(repo.path(), HELPER);
    let changed = ["use.go", "h.go"].map(
        |path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}),
    );
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;
    let seed = load_review_inputs(&cached, &diff).unwrap();
    check(
        &build_context(&seed, &cached).unwrap().ctx.cpg,
        Some(3),
        "first",
    );

    for (step, (helper, line)) in STEPS.iter().enumerate().skip(1) {
        write(repo.path(), helper);
        let inputs = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        match load() {
            CacheResult::PartialHit { changed_files, .. } => {
                assert_eq!(
                    changed_files,
                    BTreeSet::from(["h.go".to_string()]),
                    "{step}"
                );
            }
            _ => panic!("{step}: no partial hit"),
        }
        let fresh = build_context(&inputs, &cold).unwrap();
        check(&fresh.ctx.cpg, *line, &format!("{step} cold"));
        let partial = build_context(&inputs, &cached).unwrap();
        check(&partial.ctx.cpg, *line, &format!("{step} partial"));
        assert!(matches!(load(), CacheResult::Hit(_)), "{step}: not stored");
        let stored = build_context(&inputs, &cached).unwrap();
        check(&stored.ctx.cpg, *line, &format!("{step} stored"));
    }
}

/// What the edge queries of `f`, `g` and `helper` say, compared whole.
fn queried(session: &NavigationSession) -> Vec<String> {
    let callees = |name| {
        let found = queries::callees(session, Some(name), Some("use.go"), None, 1);
        format!("{:?}", found.unwrap())
    };
    let callers = queries::callers(session, Some("helper"), Some("h.go"), None, 1);
    let callers = format!("{:?}", callers.map_err(|e| format!("{e:?}")));
    vec![callees("f"), callees("g"), callers]
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for (step, (helper, line)) in STEPS.iter().enumerate() {
        write(root.path(), helper);
        let repo = Arc::new(load_repo(root.path()).unwrap());
        let session = |index| NavigationSession {
            repo: repo.clone(),
            index: Arc::new(index),
        };
        let cold = session(NavigationIndex::build(&repo));
        assert_eq!(answers(cold.index.call_graph()), expected(*line), "{step}");
        let said = queried(&cold);
        assert!(
            !said[0].contains("h.go"),
            "{step}: callees of f: {}",
            said[0]
        );
        assert_eq!(
            said[1].contains("h.go"),
            line.is_some(),
            "{step}: {}",
            said[1]
        );
        if line.is_some() {
            assert!(
                said[2].contains("\"g\"") && !said[2].contains("\"f\""),
                "{}",
                said[2]
            );
        }
        // The first build after the edit, then the hit on what it stored.
        for hit in [false, true] {
            let cached = session(NavigationIndex::build_cached_under(&repo, cache.path()));
            assert_eq!(
                answers(cached.index.call_graph()),
                expected(*line),
                "{step}"
            );
            assert_eq!(queried(&cached), said, "{step}");
            let loaded = cached.index.call_edges_loaded_from_cache();
            assert_eq!(loaded, Some(hit), "{step}: the call edges");
        }
    }
}
