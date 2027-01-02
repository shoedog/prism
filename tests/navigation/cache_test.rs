// One lock for the one environment variable: with a lock of its own this file would remove the
// variable under the cached tests of the other files.
use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::navigation::{
    cache::nav_cache_subdir,
    module_graph::{module_deps, repo_map},
    queries,
    types::{SymbolRef, WarningKind},
    NavigationIndex, NavigationSession,
};
use prism::repo_loader::load_repo;
use std::sync::{Arc, Mutex};

fn write(dir: &std::path::Path, name: &str, src: &str) {
    std::fs::write(dir.join(name), src).unwrap();
}

fn with_dirty_sidecar_load_override<T>(f: impl FnOnce() -> T) -> T {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    f()
}

#[test]
fn grammar_fingerprint_is_present() {
    assert!(
        !env!("GRAMMAR_FINGERPRINT").is_empty(),
        "build.rs must emit GRAMMAR_FINGERPRINT"
    );
}

#[test]
fn fingerprint_has_real_grammar_input() {
    // R2-M4: not a tautology — the fingerprint must derive from actual tree-sitter-* versions.
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.lock")).unwrap();
    let n = lock
        .lines()
        .filter(|l| l.trim().starts_with("name = \"tree-sitter"))
        .count();
    assert!(n >= 1, "expected >=1 tree-sitter-* crate in Cargo.lock");
}

#[test]
fn binary_input_cache_identity_is_present() {
    assert!(
        !env!("PRISM_CACHE_BUILD_IDENTITY").is_empty(),
        "build.rs must emit PRISM_CACHE_BUILD_IDENTITY"
    );
    assert!(
        matches!(env!("PRISM_BINARY_INPUT_DIRTY"), "0" | "1"),
        "build.rs must emit PRISM_BINARY_INPUT_DIRTY as 0 or 1"
    );
}

#[test]
fn nav_cache_subdir_uses_full_sha256_repo_id() {
    let repo_d = tempfile::tempdir().unwrap();
    write(repo_d.path(), "a.py", "def f():\n    return 1\n");
    let repo = load_repo(repo_d.path()).unwrap();
    let base = tempfile::tempdir().unwrap();

    let dir = nav_cache_subdir(base.path(), &repo);
    let repo_id = dir.file_name().unwrap().to_string_lossy();

    assert_eq!(repo_id.len(), 64);
}

#[test]
fn build_cached_writes_then_hits_with_equal_query_output() {
    let repo_d = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(
        repo_d.path(),
        "a.py",
        "def helper():\n    return 1\n\ndef run():\n    return helper()\n",
    );
    let repo = Arc::new(load_repo(repo_d.path()).unwrap());

    let cache_dir = nav_cache_subdir(cache.path(), &repo);

    let idx_miss = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
    assert!(
        cache_dir.join("cpg-cache-v2.bin").exists(),
        "build 1 must write the cache"
    );
    let idx_hit = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));

    let s_miss = NavigationSession {
        repo: repo.clone(),
        index: idx_miss,
    };
    let s_hit = NavigationSession {
        repo: repo.clone(),
        index: idx_hit,
    };
    assert_eq!(
        queries::callees(&s_miss, Some("run"), None, None, 1).unwrap(),
        queries::callees(&s_hit, Some("run"), None, None, 1).unwrap()
    );
    assert_eq!(
        queries::callers(&s_miss, Some("helper"), None, None, 1).unwrap(),
        queries::callers(&s_hit, Some("helper"), None, None, 1).unwrap()
    );
    assert_eq!(
        queries::ego_graph(&s_miss, Some("run"), None, None, 1, &["Call"]).unwrap(),
        queries::ego_graph(&s_hit, Some("run"), None, None, 1, &["Call"]).unwrap()
    );
}

#[test]
fn go_level3_navigation_sidecar_matches_fresh_and_cpg_hit_indexes() {
    with_dirty_sidecar_load_override(|| {
        let repo_dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_dir.path(),
            "callbacks.go",
            "package p\nfunc invoke(cb func()) { cb() }\nfunc safe() {}\nfunc caller() { invoke(safe) }\n",
        );
        let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
        let sidecar = nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");

        let fresh = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build(&repo)),
        };
        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        let fresh_callees =
            queries::callees(&fresh, Some("invoke"), Some("callbacks.go"), None, 1).unwrap();
        let fresh_callers =
            queries::callers(&fresh, Some("safe"), Some("callbacks.go"), None, 1).unwrap();
        let cold_callees =
            queries::callees(&cold, Some("invoke"), Some("callbacks.go"), None, 1).unwrap();
        let cold_callers =
            queries::callers(&cold, Some("safe"), Some("callbacks.go"), None, 1).unwrap();
        assert_eq!(fresh_callees, cold_callees);
        assert_eq!(fresh_callers, cold_callers);
        assert!(sidecar.exists(), "cold queries must create the v24 sidecar");

        let warm = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        assert_eq!(
            fresh_callees,
            queries::callees(&warm, Some("invoke"), Some("callbacks.go"), None, 1).unwrap()
        );
        assert_eq!(
            fresh_callers,
            queries::callers(&warm, Some("safe"), Some("callbacks.go"), None, 1).unwrap()
        );
        assert!(fresh_callees.items.iter().any(|item| {
            matches!(
                item.symbol.as_ref(),
                Some(SymbolRef::Function { file, name, .. })
                    if file == "callbacks.go" && name == "safe"
            )
        }));
    });
}

#[test]
fn go_promoted_snapshot_is_byte_equal_without_cache_on_exact_hit_and_sidecar_hit() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_d.path(),
            "base.go",
            "package p\ntype B struct{}\nfunc (B) M() {}\n",
        );
        write(
            repo_d.path(),
            "s_linux.go",
            "package p\ntype S struct{ B }\n",
        );
        write(
            repo_d.path(),
            "s_windows.go",
            "package p\ntype S struct{ B }\n",
        );
        write(
            repo_d.path(),
            "use.go",
            "package p\nfunc use(s S) { s.M() }\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let bytes = |index: &NavigationIndex| {
            bincode::serialize(index.call_graph().go_promoted_selector_snapshot())
                .expect("serialize promoted-selector snapshot")
        };

        let no_cache = NavigationIndex::build(&repo);
        let expected = bytes(&no_cache);
        assert!(!expected.is_empty());

        let cache_miss = NavigationIndex::build_cached_under(&repo, cache.path());
        assert_eq!(expected, bytes(&cache_miss));

        let exact_hit = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        assert_eq!(expected, bytes(&exact_hit));
        let exact_session = NavigationSession {
            repo: repo.clone(),
            index: exact_hit,
        };
        let _ = queries::callers(&exact_session, Some("M"), None, None, 1).unwrap();
        let sidecar = nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");
        assert!(sidecar.exists(), "call query must publish the sidecar");

        let sidecar_hit = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        let sidecar_session = NavigationSession {
            repo,
            index: sidecar_hit,
        };
        let _ = queries::callers(&sidecar_session, Some("M"), None, None, 1).unwrap();
        assert_eq!(expected, bytes(&sidecar_session.index));
    });
}

#[test]
fn call_edge_sidecar_is_lazy_then_hits() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(repo_d.path(), "api.py", "def helper():\n    return 1\n");
        write(
            repo_d.path(),
            "app.py",
            "from api import helper\n\ndef run():\n    return helper()\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let cache_dir = nav_cache_subdir(cache.path(), &repo);
        let sidecar = cache_dir.join("resolved-call-edge-index.bin");

        let idx_miss = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        assert!(cache_dir.join("cpg-cache-v2.bin").exists());
        assert!(
            !sidecar.exists(),
            "CPG build/cache should not eagerly write call-edge sidecar"
        );
        let s_miss = NavigationSession {
            repo: repo.clone(),
            index: idx_miss,
        };
        let cold_edges = queries::callees(&s_miss, Some("run"), Some("app.py"), None, 1).unwrap();
        assert!(
            sidecar.exists(),
            "first call-edge query should write sidecar"
        );

        let idx_hit = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        let s_hit = NavigationSession {
            repo: repo.clone(),
            index: idx_hit,
        };
        let warm_edges = queries::callees(&s_hit, Some("run"), Some("app.py"), None, 1).unwrap();
        assert_eq!(cold_edges, warm_edges);
    });
}

const PYTHON_CLASS: &str = "class Box:\n    def __init__(self): pass";
const PYTHON_FUNCTION: &str = "def Box():\n    return None";
const PYTHON_NAME_READ_STEPS: &[(&str, bool, &str, &str, &[(&str, &str)])] = &[
    (
        "initial",
        false,
        "tools.fmt",
        PYTHON_CLASS,
        &[("app.py", "__init__")],
    ),
    (
        "added module",
        true,
        "tools.fmt",
        PYTHON_CLASS,
        &[("app.py", "__init__"), ("spare.py", "show")],
    ),
    (
        "removed module",
        false,
        "tools.fmt",
        PYTHON_CLASS,
        &[("app.py", "__init__")],
    ),
    (
        "changed import",
        false,
        "spare",
        PYTHON_CLASS,
        &[("app.py", "__init__"), ("spare.py", "show")],
    ),
    (
        "class became function",
        false,
        "spare",
        PYTHON_FUNCTION,
        &[("app.py", "Box"), ("spare.py", "show")],
    ),
];

fn python_name_read_edits(
    root: &std::path::Path,
    mut check: impl FnMut(&str, bool, &[(&str, &str)]),
) {
    std::fs::create_dir(root.join("tools")).unwrap();
    write(root, "tools/__init__.py", "");
    write(root, "spare.py", "def show(): pass\ndef Box(): pass\n");
    let mut had_module = false;
    for &(step, has_module, import, definition, expected) in PYTHON_NAME_READ_STEPS {
        if has_module {
            write(root, "tools/fmt.py", "from spare import show\n");
        } else if had_module {
            std::fs::remove_file(root.join("tools/fmt.py")).unwrap();
        } else {
            write(
                root,
                "app.py",
                &format!("{definition}\n\ndef run():\n    from {import} import show\n    Box()\n    show()\n"),
            );
        }
        check(step, had_module != has_module, expected);
        had_module = has_module;
    }
}

#[test]
fn python_name_reads_match_in_cold_incremental_and_stored_cpgs() {
    use prism::api::{build_context, load_review_inputs, ReviewOptions};
    use prism::call_graph::{CallGraph, CallSite};
    use prism::cpg::CodePropertyGraph;
    use prism::cpg_cache::{self, CacheResult};
    use prism::resolution::{ResolutionConfidence, ResolutionOutcome};
    use std::collections::BTreeSet;

    fn records(graph: &CallGraph) -> Vec<(&CallSite, ResolutionOutcome<'_>)> {
        graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == "app.py" && site.caller.name == "run")
            .map(|site| (site, graph.resolve_call_site_full(site)))
            .collect()
    }

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut cached = ReviewOptions::new(root.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(root.path());
    cold.no_cache = true;
    let diff = r#"{"files":[
        {"file_path":"app.py","modify_type":"Modified","diff_lines":[]},
        {"file_path":"spare.py","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    let mut previous: Option<CodePropertyGraph> = None;
    python_name_read_edits(root.path(), |step, listing_changed, expected| {
        let inputs = load_review_inputs(&cached, diff).unwrap();
        assert_eq!(
            inputs.files.len(),
            2,
            "{step}: only the review files are parsed"
        );
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        if previous.is_none() || listing_changed {
            assert!(matches!(load(), CacheResult::Miss), "{step}");
        } else {
            let CacheResult::PartialHit { changed_files, .. } = load() else {
                panic!("{step}: expected partial hit");
            };
            assert_eq!(
                changed_files,
                BTreeSet::from(["app.py".to_owned()]),
                "{step}"
            );
        }

        let fresh = build_context(&inputs, &cold).unwrap();
        let fresh = records(&fresh.ctx.cpg.call_graph);
        assert_eq!(
            fresh
                .iter()
                .map(|(site, _)| site.callee_name.as_str())
                .collect::<Vec<_>>(),
            ["Box", "show"],
            "{step}: call sites"
        );
        let targets: Vec<_> = fresh
            .iter()
            .flat_map(|(_, outcome)| &outcome.resolved)
            .map(|hit| {
                assert_eq!(hit.confidence, ResolutionConfidence::Exact, "{step}");
                (hit.target.file.as_str(), hit.target.name.as_str())
            })
            .collect();
        assert_eq!(targets, expected, "{step}: cold targets");

        if let Some(prior) = previous.take().filter(|_| listing_changed) {
            // The cache rejects a changed listing. Exercise the incremental builder directly too.
            let partial = CodePropertyGraph::build_incremental_with_scope_graph_inputs(
                prior.call_graph,
                prior.dfg,
                &BTreeSet::new(),
                &inputs.files,
                None,
                Some(&inputs.scope_graph_inputs),
            );
            assert_eq!(
                records(&partial.call_graph),
                fresh,
                "{step}: listing-only incremental build"
            );
        }
        let rebuilt = build_context(&inputs, &cached).unwrap();
        assert_eq!(
            records(&rebuilt.ctx.cpg.call_graph),
            fresh,
            "{step}: rebuild"
        );
        let CacheResult::Hit(stored) = load() else {
            panic!("{step}: expected stored CPG");
        };
        assert_eq!(records(&stored.call_graph), fresh, "{step}: stored");
        previous = Some(stored);
    });
}

#[test]
fn python_overload_edits_match_in_cold_partial_and_stored_cpgs() {
    use prism::api::{build_context, load_review_inputs, ReviewOptions};
    use prism::call_graph::CallGraph;
    use prism::cpg_cache::{self, CacheResult};
    use prism::resolution::{ResolutionConfidence, ResolutionKind};
    use std::collections::BTreeSet;

    fn targets(graph: &CallGraph) -> Vec<(usize, ResolutionConfidence, ResolutionKind)> {
        let sites: Vec<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == "app.py" && site.callee_name == "pick")
            .collect();
        assert_eq!(sites.len(), 1);
        let mut result: Vec<_> = graph
            .resolve_call_site_full(sites[0])
            .resolved
            .iter()
            .map(|hit| {
                assert_eq!(hit.target.file, "lib.py");
                (hit.target.start_line, hit.confidence, hit.kind)
            })
            .collect();
        result.sort_by_key(|hit| hit.0);
        result
    }

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut cached = ReviewOptions::new(root.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(root.path());
    cold.no_cache = true;
    let diff = r#"{"files":[
        {"file_path":"app.py","modify_type":"Modified","diff_lines":[]},
        {"file_path":"lib.py","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    write(
        root.path(),
        "app.py",
        "from lib import pick\n\ndef run(): return pick(1)\n",
    );
    for (step, decorator) in ["", "@overload", ""].into_iter().enumerate() {
        write(root.path(), "lib.py", &format!("from typing import overload\n{decorator}\ndef pick(x: int): ...\ndef pick(x): return x\n"));
        let inputs = load_review_inputs(&cached, diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        match load() {
            CacheResult::Miss if step == 0 => {}
            CacheResult::PartialHit { changed_files, .. } if step != 0 => {
                assert_eq!(changed_files, BTreeSet::from(["lib.py".to_owned()]));
            }
            _ => panic!("unexpected cache status at step {step}"),
        }
        let fresh = targets(&build_context(&inputs, &cold).unwrap().ctx.cpg.call_graph);
        assert_eq!(
            targets(&build_context(&inputs, &cached).unwrap().ctx.cpg.call_graph),
            fresh,
            "rebuild at step {step}"
        );
        let CacheResult::Hit(stored) = load() else {
            panic!("expected stored CPG at step {step}");
        };
        assert_eq!(targets(&stored.call_graph), fresh, "stored at step {step}");
        let expected = if decorator.is_empty() {
            vec![
                (3, ResolutionConfidence::NameOnly),
                (4, ResolutionConfidence::NameOnly),
            ]
        } else {
            vec![(4, ResolutionConfidence::Exact)]
        };
        assert_eq!(
            fresh.iter().map(|hit| (hit.0, hit.1)).collect::<Vec<_>>(),
            expected,
            "cold targets at step {step}"
        );
    }
}

#[test]
fn python_name_reads_match_in_cold_and_warm_navigation_queries() {
    use prism::resolution::ResolutionConfidence;

    with_dirty_sidecar_load_override(|| {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        python_name_read_edits(root.path(), |step, _, expected| {
            let repo = Arc::new(load_repo(root.path()).unwrap());
            let session = |index| NavigationSession {
                repo: repo.clone(),
                index: Arc::new(index),
            };
            let query = |session: &NavigationSession| {
                queries::callees(session, Some("run"), Some("app.py"), None, 1).unwrap()
            };
            let cold = session(NavigationIndex::build(&repo));
            let cold_query = query(&cold);
            assert_eq!(cold_query.items.len(), 2, "{step}: call sites");
            let mut targets: Vec<_> = cold_query
                .items
                .iter()
                .filter_map(|item| {
                    let SymbolRef::Function { file, name, .. } = item.symbol.as_ref()? else {
                        panic!("{step}: expected function, got {item:?}");
                    };
                    assert_eq!(
                        item.resolution_confidence,
                        Some(ResolutionConfidence::Exact),
                        "{step}"
                    );
                    Some((file.as_str(), name.as_str()))
                })
                .collect();
            targets.sort_unstable();
            assert_eq!(targets, expected, "{step}: cold targets");
            let cold_edges = bincode::serialize(cold.index.resolved_call_edges()).unwrap();
            for hit in [false, true] {
                let cached = session(NavigationIndex::build_cached_under(&repo, cache.path()));
                assert_eq!(
                    query(&cached),
                    cold_query,
                    "{step}: query on cache hit={hit}"
                );
                assert_eq!(
                    cached.index.call_edges_loaded_from_cache(),
                    Some(hit),
                    "{step}"
                );
                assert_eq!(
                    bincode::serialize(cached.index.resolved_call_edges()).unwrap(),
                    cold_edges,
                    "{step}: call records on cache hit={hit}"
                );
            }
        });
    });
}

#[test]
fn xread_consumer_nav_call_edge_bytes() {
    with_dirty_sidecar_load_override(|| {
        for (file, prefix, suffix) in [
            ("a.h", "", ""),
            ("a.cpp", "", ""),
            ("A.java", "class A {\n", "}\n"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let cache = tempfile::tempdir().unwrap();
            write(dir.path(),file,&format!("{prefix}int g(int x) {{ return x; }}\nint f(int x) {{ int y=g(x); return y; }}\n{suffix}"));
            let repo = load_repo(dir.path()).unwrap();
            let cold = NavigationIndex::build_cached_under(&repo, cache.path());
            let first = bincode::serialize(cold.resolved_call_edges()).unwrap();
            assert_eq!(cold.call_edges_loaded_from_cache(), Some(false));
            let sidecar =
                nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");
            let bytes = std::fs::read(&sidecar).unwrap();
            let warm = NavigationIndex::build_cached_under(&repo, cache.path());
            assert_eq!(
                bincode::serialize(warm.resolved_call_edges()).unwrap(),
                first
            );
            assert_eq!(warm.call_edges_loaded_from_cache(), Some(true));
            assert_eq!(std::fs::read(sidecar).unwrap(), bytes);
            let fresh = NavigationIndex::build(&repo);
            assert_eq!(
                bincode::serialize(fresh.resolved_call_edges()).unwrap(),
                first
            );
            let session = NavigationSession {
                repo: Arc::new(repo),
                index: Arc::new(fresh),
            };
            assert!(!queries::callees(&session, Some("f"), Some(file), None, 1)
                .unwrap()
                .items
                .is_empty());
            assert!(queries::callees(&session, Some("g"), Some(file), None, 1)
                .unwrap()
                .items
                .is_empty());
        }
    });
}

#[test]
fn cpg_hit_non_call_edge_query_does_not_touch_sidecar() {
    let repo_d = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(
        repo_d.path(),
        "a.py",
        "def helper():\n    return 1\n\ndef run():\n    return helper()\n",
    );
    let repo = Arc::new(load_repo(repo_d.path()).unwrap());
    let cache_dir = nav_cache_subdir(cache.path(), &repo);
    let sidecar = cache_dir.join("resolved-call-edge-index.bin");

    let _ = NavigationIndex::build_cached_under(&repo, cache.path());
    assert!(!sidecar.exists());

    let cpg_hit = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
    let session = NavigationSession {
        repo,
        index: cpg_hit,
    };
    let ev = queries::nodes_at(&session, "a.py", 4);
    assert!(!ev.items.is_empty());
    assert!(
        !sidecar.exists(),
        "non-call-edge query on a CPG cache hit must not load/build/write sidecar"
    );
}

#[test]
fn module_deps_and_repo_map_match_after_sidecar_warmup() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(repo_d.path(), "util.py", "def helper():\n    return 1\n");
        write(
            repo_d.path(),
            "main.py",
            "from util import helper\n\ndef run():\n    return helper()\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let cache_dir = nav_cache_subdir(cache.path(), &repo);
        let sidecar = cache_dir.join("resolved-call-edge-index.bin");

        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        let cold_module = module_deps(&cold, "main.py");
        let cold_map = repo_map(&cold);
        assert!(
            sidecar.exists(),
            "module-deps/repo-map should create the lazy sidecar through outgoing call edges"
        );

        let warm = NavigationSession {
            repo,
            index: Arc::new(NavigationIndex::build_cached_under(
                &cold.repo,
                cache.path(),
            )),
        };
        assert_eq!(cold_module, module_deps(&warm, "main.py"));
        assert_eq!(cold_map, repo_map(&warm));
    });
}

#[test]
fn collision_warning_matches_after_sidecar_warmup() {
    // P3: `poll` must stay OVER the R6 fanout cap (4 owners: A/B/C/D) so this
    // still exercises the drop + warning cache round-trip — a 2-owner pool
    // now resolves to a labeled candidate edge instead.
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_d.path(),
            "a.py",
            "class A:\n    def poll(self):\n        return 1\n",
        );
        write(
            repo_d.path(),
            "b.py",
            "class B:\n    def poll(self):\n        return 2\n",
        );
        write(
            repo_d.path(),
            "c.py",
            "class C:\n    def poll(self):\n        return 3\n",
        );
        write(
            repo_d.path(),
            "d.py",
            "class D:\n    def poll(self):\n        return 4\n",
        );
        write(
            repo_d.path(),
            "main.py",
            "def drive(x):\n    return x.poll()\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let sidecar = nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");

        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        let cold_ev = queries::callers(&cold, Some("poll"), Some("a.py"), None, 1).unwrap();
        assert!(
            cold_ev
                .warnings
                .iter()
                .any(|w| matches!(w.kind, WarningKind::Collision) && w.message.contains('1')),
            "fixture should emit one collision warning before sidecar load"
        );
        assert!(sidecar.exists());

        let warm = NavigationSession {
            repo,
            index: Arc::new(NavigationIndex::build_cached_under(
                &cold.repo,
                cache.path(),
            )),
        };
        assert_eq!(
            cold_ev,
            queries::callers(&warm, Some("poll"), Some("a.py"), None, 1).unwrap()
        );
    });
}

#[test]
fn corrupt_call_edge_sidecar_rebuilds_successfully() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_d.path(),
            "a.py",
            "def helper():\n    return 1\n\ndef run():\n    return helper()\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let cache_dir = nav_cache_subdir(cache.path(), &repo);
        let sidecar = cache_dir.join("resolved-call-edge-index.bin");

        let idx = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        let session = NavigationSession {
            repo: repo.clone(),
            index: idx,
        };
        let expected = queries::callees(&session, Some("run"), Some("a.py"), None, 1).unwrap();
        assert!(sidecar.exists());

        std::fs::write(&sidecar, b"not a bincode sidecar").unwrap();
        let idx_rebuilt = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        let rebuilt = NavigationSession {
            repo,
            index: idx_rebuilt,
        };
        assert_eq!(
            expected,
            queries::callees(&rebuilt, Some("run"), Some("a.py"), None, 1).unwrap()
        );
    });
}

#[test]
fn mutation_helper_drops_sidecar_store() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_d.path(),
            "a.py",
            "def helper():\n    return 1\n\ndef run():\n    return helper()\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let sidecar = nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");

        let priming = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
        let priming_session = NavigationSession {
            repo: repo.clone(),
            index: priming,
        };
        assert!(
            !queries::callees(&priming_session, Some("run"), Some("a.py"), None, 1)
                .unwrap()
                .items
                .is_empty()
        );
        assert!(sidecar.exists());

        let cached = NavigationIndex::build_cached_under(&repo, cache.path())
            .with_modified_cpg_for_testing(|cpg| {
                cpg.call_graph.calls.clear();
                cpg.call_graph.callers.clear();
            });
        let mutated = NavigationSession {
            repo,
            index: Arc::new(cached),
        };
        assert!(
            queries::callees(&mutated, Some("run"), Some("a.py"), None, 1)
                .unwrap()
                .items
                .is_empty(),
            "mutated cached index must rebuild from mutated CPG instead of reloading stale sidecar"
        );
    });
}

#[test]
fn file_add_invalidates() {
    let repo_d = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(repo_d.path(), "a.py", "def f():\n    return 1\n");
    let _ = NavigationIndex::build_cached_under(&load_repo(repo_d.path()).unwrap(), cache.path());
    write(repo_d.path(), "b.py", "def g():\n    return 2\n");
    let idx = NavigationIndex::build_cached_under(&load_repo(repo_d.path()).unwrap(), cache.path());
    assert!(idx.name_index.contains_key(&("b.py".into(), "g".into())));
}

#[test]
fn corrupt_cache_bin_rebuilds_successfully() {
    let repo_d = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(repo_d.path(), "a.py", "def stable():\n    return 1\n");
    let repo = load_repo(repo_d.path()).unwrap();

    let _ = NavigationIndex::build_cached_under(&repo, cache.path());
    let cache_bin = nav_cache_subdir(cache.path(), &repo).join("cpg-cache-v2.bin");
    assert!(cache_bin.exists(), "first build must write the cache");

    std::fs::write(&cache_bin, b"garbage cache bytes").unwrap();

    let idx = NavigationIndex::build_cached_under(&repo, cache.path());
    assert!(
        idx.name_index
            .contains_key(&("a.py".into(), "stable".into())),
        "corrupt cache must fall back to a usable rebuild"
    );
}

#[test]
fn two_repos_same_base_are_isolated() {
    let repo_a_d = tempfile::tempdir().unwrap();
    let repo_b_d = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(
        repo_a_d.path(),
        "a.py",
        "def alpha():\n    return 1\n\ndef run():\n    return alpha()\n",
    );
    write(
        repo_b_d.path(),
        "b.py",
        "def beta():\n    return 2\n\ndef run():\n    return beta()\n",
    );
    let repo_a = Arc::new(load_repo(repo_a_d.path()).unwrap());
    let repo_b = Arc::new(load_repo(repo_b_d.path()).unwrap());

    let cache_a = nav_cache_subdir(cache.path(), &repo_a).join("cpg-cache-v2.bin");
    let cache_b = nav_cache_subdir(cache.path(), &repo_b).join("cpg-cache-v2.bin");
    let idx_a = Arc::new(NavigationIndex::build_cached_under(&repo_a, cache.path()));
    let idx_b = Arc::new(NavigationIndex::build_cached_under(&repo_b, cache.path()));

    assert_ne!(cache_a, cache_b);
    assert!(cache_a.exists(), "repo A must write its own cache");
    assert!(cache_b.exists(), "repo B must write its own cache");

    let session_a = NavigationSession {
        repo: repo_a,
        index: idx_a,
    };
    let session_b = NavigationSession {
        repo: repo_b,
        index: idx_b,
    };
    let callees_a = queries::callees(&session_a, Some("run"), None, None, 1).unwrap();
    let callees_b = queries::callees(&session_b, Some("run"), None, None, 1).unwrap();

    assert!(callees_a.items.iter().any(|item| {
        matches!(&item.symbol, Some(SymbolRef::Function { name, .. }) if name == "alpha")
    }));
    assert!(callees_b.items.iter().any(|item| {
        matches!(&item.symbol, Some(SymbolRef::Function { name, .. }) if name == "beta")
    }));
}

#[test]
fn call_edge_sidecar_round_trip_preserves_disabled_level3_absence() {
    with_dirty_sidecar_load_override(|| {
        let repo_d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write(
            repo_d.path(),
            "a.js",
            "export function invoke(cb) { cb(); }\n",
        );
        write(
            repo_d.path(),
            "b.js",
            "import { invoke } from './a';\nfunction safe() {}\nfunction startB() { invoke(safe); }\n",
        );
        write(
            repo_d.path(),
            "c.js",
            "import { invoke } from './a';\nfunction safe() {}\nfunction startC() { invoke(safe); }\n",
        );
        let repo = Arc::new(load_repo(repo_d.path()).unwrap());
        let sidecar = nav_cache_subdir(cache.path(), &repo).join("resolved-call-edge-index.bin");

        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        let cold_edges = queries::callees(&cold, Some("invoke"), Some("a.js"), None, 1).unwrap();
        assert!(sidecar.exists());

        let warm = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
        };
        let warm_edges = queries::callees(&warm, Some("invoke"), Some("a.js"), None, 1).unwrap();
        assert_eq!(cold_edges, warm_edges);

        let mut safe_files: Vec<_> = warm_edges
            .items
            .iter()
            .filter_map(|item| match &item.symbol {
                Some(SymbolRef::Function { file, name, .. }) if name == "safe" => {
                    Some(file.as_str())
                }
                _ => None,
            })
            .collect();
        safe_files.sort_unstable();
        // Level-3 stays disabled: the only callbacks are NameOnly `argument_follow` (lane 9 E2).
        assert_eq!(safe_files, ["b.js", "c.js"]);
        assert!(!format!("{:?}", warm_edges.items).contains("parameter_callback"));
    });
}
