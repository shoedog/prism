//! A call on a field reached by an embed (#1180) has the same answer without a cache, with a
//! new one, from the CPG cache, from the call-edge sidecar and after a partial rebuild that
//! leaves the caller's file cached.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::{CallGraph, CallSite};
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// No step edits this file. Lines 4 and 9 are the tainted values.
const USE: &str = "package p\n\nfunc f(s Server) {\n\tx := \"tainted\"\n\ts.log.Take(x)\n}\n\n\
    func (s *Server) g() {\n\ty := \"tainted\"\n\ts.store.Put(y)\n}\n";
const SERVER: &str = "package p\n\ntype Server struct{ Base }\n";
const BASE: &str = "package p\n\ntype Base struct {\n\tlog   Logger\n\tstore *Store\n}\n";
/// `Good` is a `Logger`, `Book` an `Audit`; `Half` has a `Take` alone.
const TYPES: &str = "package p\n\ntype Logger interface {\n\tTake(string)\n\tSync()\n}\n\n\
    type Audit interface {\n\tTake(string)\n\tFlush()\n}\n\n\
    type Other struct {\n\tlog   Audit\n\tstore *Shop\n}\n";
const GOOD: &str =
    "package p\n\ntype Good struct{}\n\nfunc (Good) Take(v string) {\n\tprintln(v)\n}\n\nfunc (Good) Sync() {}\n";
const BOOK: &str =
    "package p\n\ntype Book struct{}\n\nfunc (Book) Take(v string) {\n\tprintln(v)\n}\n\nfunc (Book) Flush() {}\n";
const HALF: &str =
    "package p\n\ntype Half struct{}\n\nfunc (Half) Take(v string) {\n\tprintln(v)\n}\n";
const STORE: &str =
    "package p\n\ntype Store struct{}\n\nfunc (*Store) Put(v string) {\n\tprintln(v)\n}\n";
const SHOP: &str =
    "package p\n\ntype Shop struct{}\n\nfunc (*Shop) Put(v string) {\n\tprintln(v)\n}\n";
const EMPTY: &str = "package p\n";

const GOOD_TAKE: &str = "good.go:5 exact";
const BOOK_TAKE: &str = "book.go:5 exact";
const STORE_PUT: &str = "store.go:5 exact";
const SHOP_PUT: &str = "shop.go:5 exact";

fn sources() -> BTreeMap<&'static str, String> {
    [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("use.go", USE),
        ("server.go", SERVER),
        ("base.go", BASE),
        ("types.go", TYPES),
        ("good.go", GOOD),
        ("book.go", BOOK),
        ("half.go", HALF),
        ("store.go", STORE),
        ("shop.go", SHOP),
        ("tagged.go", EMPTY),
    ]
    .into_iter()
    .map(|(path, source)| (path, source.to_string()))
    .collect()
}

/// One change, and the certain targets of `s.log.Take` and of `s.store.Put` after it.
struct Step {
    name: &'static str,
    edits: Vec<(&'static str, &'static str)>,
    take: &'static [&'static str],
    put: &'static [&'static str],
}

fn steps() -> Vec<Step> {
    let step = |name, edits, take, put| Step {
        name,
        edits,
        take,
        put,
    };
    vec![
        step(
            "log has another type",
            vec![(
                "base.go",
                "package p\n\ntype Base struct {\n\tlog   Audit\n\tstore *Store\n}\n",
            )],
            &[BOOK_TAKE][..],
            &[STORE_PUT][..],
        ),
        step(
            "Server embeds another struct with the same names",
            vec![("server.go", "package p\n\ntype Server struct{ Other }\n")],
            &[BOOK_TAKE],
            &[SHOP_PUT],
        ),
        step(
            "Server writes store itself",
            vec![(
                "server.go",
                "package p\n\ntype Server struct {\n\tBase\n\tstore *Shop\n}\n",
            )],
            &[GOOD_TAKE],
            &[SHOP_PUT],
        ),
        step(
            "the fields move one level deeper",
            vec![(
                "base.go",
                "package p\n\ntype Base struct{ Inner }\n\ntype Inner struct {\n\tlog   Logger\n\tstore *Store\n}\n",
            )],
            &[],
            &[],
        ),
        step(
            "Base gets a second declaration under a tag",
            vec![
                (
                    "base.go",
                    "//go:build !x\n\npackage p\n\ntype Base struct {\n\tlog   Logger\n\tstore *Store\n}\n",
                ),
                (
                    "tagged.go",
                    "//go:build x\n\npackage p\n\ntype Base struct {\n\tlog   Audit\n\tstore *Shop\n}\n",
                ),
            ],
            &[],
            &[],
        ),
        step(
            "the embed becomes an alias",
            vec![(
                "server.go",
                "package p\n\ntype Server struct{ B }\n\ntype B = Base\n",
            )],
            &[],
            &[],
        ),
        step(
            "the module path changes",
            vec![("go.mod", "module other\n\ngo 1.22\n")],
            &[GOOD_TAKE],
            &[STORE_PUT],
        ),
    ]
}

/// Everything the receiver pass publishes on a site, and what the site resolves to.
type Published = (String, Vec<String>);

fn published(graph: &CallGraph, site: &CallSite) -> Published {
    let fields = format!(
        "{:?} {:?} {:?} {:?} {} {} {}",
        site.receiver_type,
        site.receiver_owner_identity,
        site.receiver_recovery,
        site.receiver_outcome,
        site.receiver_materialized,
        site.receiver_newly_recovered,
        site.receiver_local_type_shadowed,
    );
    let outcome = graph.resolve_call_site_full(site);
    let mut targets: Vec<_> = outcome
        .resolved
        .iter()
        .map(|hit| {
            let grade = format!("{:?}", hit.confidence).to_lowercase();
            format!("{}:{} {grade}", hit.target.file, hit.target.start_line)
        })
        .collect();
    targets.sort();
    targets.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
    (fields, targets)
}

/// The two calls of `use.go` by callee name, each read from `calls` and from `callers`.
fn local_calls(graph: &CallGraph) -> BTreeMap<String, Published> {
    let wanted = |site: &&CallSite| site.caller.file == "use.go" && site.callee_name != "println";
    let by_caller: BTreeMap<String, Published> = graph
        .calls
        .values()
        .flatten()
        .filter(wanted)
        .map(|site| (site.callee_name.clone(), published(graph, site)))
        .collect();
    let by_callee: BTreeMap<String, Published> = ["Take", "Put"]
        .iter()
        .flat_map(|name| graph.callers.get(*name).into_iter().flatten())
        .filter(wanted)
        .map(|site| (site.callee_name.clone(), published(graph, site)))
        .collect();
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    assert_eq!(by_caller.len(), 2);
    by_caller
}

fn certain(published: &Published) -> Vec<&str> {
    let targets = published.1.iter().map(String::as_str);
    targets.filter(|t| t.ends_with(" exact")).collect()
}

fn check(graph: &CallGraph, step: &Step) {
    let calls = local_calls(graph);
    let name = step.name;
    assert_eq!(certain(&calls["Take"]), step.take, "{name}: {calls:?}");
    assert_eq!(certain(&calls["Put"]), step.put, "{name}: {calls:?}");
    for (call, targets) in [("Take", step.take), ("Put", step.put)] {
        let typed = calls[call].0.contains("FieldTyped");
        assert_eq!(typed, !targets.is_empty(), "{name}: {call}: {calls:?}");
    }
}

/// The `println` lines that the values of `x` and of `y` reach.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("use.go".to_string(), 4), ("use.go".to_string(), 9)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file != "use.go")
        .map(|edge| (edge.to.file.clone(), edge.to.line))
        .collect()
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        std::fs::write(root.join(path), source).unwrap();
    }
}

fn base() -> Step {
    Step {
        name: "as written",
        edits: Vec::new(),
        take: &[GOOD_TAKE],
        put: &[STORE_PUT],
    }
}

/// Each step's edits, then the files as written again, each with the files that changed.
fn sequence() -> Vec<(Step, Vec<(&'static str, String)>)> {
    let original = sources();
    let mut out = Vec::new();
    for step in steps() {
        let edits = step
            .edits
            .iter()
            .map(|(path, source)| (*path, source.to_string()))
            .collect();
        let undo = step
            .edits
            .iter()
            .map(|(path, _)| (*path, original[path].clone()))
            .collect();
        out.push((step, edits));
        out.push((base(), undo));
    }
    out
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo.path(), &files);
    let changed: Vec<_> = files
        .keys()
        .filter(|path| path.ends_with(".go"))
        .map(|path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    let seed_inputs = load_review_inputs(&cached, &diff).unwrap();
    let seed = build_context(&seed_inputs, &cached).unwrap();
    check(&seed.ctx.cpg.call_graph, &base());
    let reached = witnesses(&seed.ctx.cpg);
    for into in ["good.go", "store.go"] {
        assert!(reached.contains(&(into.to_string(), 6)), "{reached:?}");
    }
    drop(seed);

    for (step, edits) in sequence() {
        let touched: BTreeSet<String> = edits.iter().map(|(p, _)| p.to_string()).collect();
        for (path, source) in edits {
            files.insert(path, source);
        }
        write(repo.path(), &files);
        let name = step.name;
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        let found = cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        match found {
            CacheResult::PartialHit { changed_files, .. } if !touched.contains("go.mod") => {
                // Undone edits of a file that the step did not change are not listed.
                assert!(
                    changed_files.is_subset(&touched),
                    "{name}: {changed_files:?}"
                );
            }
            CacheResult::Miss if touched.contains("go.mod") => {}
            _ => panic!("{name}: unexpected cache outcome"),
        }
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        check(&fresh.ctx.cpg.call_graph, &step);
        assert_eq!(
            local_calls(&rebuilt.ctx.cpg.call_graph),
            local_calls(&fresh.ctx.cpg.call_graph),
            "{name}"
        );
        assert_eq!(
            witnesses(&rebuilt.ctx.cpg),
            witnesses(&fresh.ctx.cpg),
            "{name}"
        );
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::Hit(_)
            ),
            "{name}: the rebuild was not stored"
        );
        let stored = build_context(&updated, &cached).unwrap();
        assert_eq!(
            local_calls(&stored.ctx.cpg.call_graph),
            local_calls(&fresh.ctx.cpg.call_graph),
            "{name}: from the CPG cache"
        );
    }
}

fn session(
    repo: &Arc<prism::repo_loader::LoadedRepo>,
    index: NavigationIndex,
) -> NavigationSession {
    NavigationSession {
        repo: repo.clone(),
        index: Arc::new(index),
    }
}

/// What the edge queries of `f` and of the targets say, compared whole.
fn queried(session: &NavigationSession) -> Vec<String> {
    let mut out = Vec::new();
    for name in ["f", "g"] {
        let answer = queries::callees(session, Some(name), Some("use.go"), None, 1).unwrap();
        out.push(format!("{answer:?}"));
    }
    for (name, file) in [
        ("Take", "good.go"),
        ("Take", "book.go"),
        ("Take", "half.go"),
        ("Put", "store.go"),
        ("Put", "shop.go"),
    ] {
        out.push(format!(
            "{:?}",
            queries::callers(session, Some(name), Some(file), None, 1)
                .map_err(|e| format!("{e:?}"))
        ));
    }
    out
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo_dir.path(), &files);
    let mut all = vec![(base(), Vec::new())];
    all.extend(sequence());
    for (step, edits) in all {
        for (path, source) in edits {
            files.insert(path, source);
        }
        write(repo_dir.path(), &files);
        let name = step.name;
        let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
        let cold = session(&repo, NavigationIndex::build(&repo));
        check(cold.index.call_graph(), &step);
        // The first build after the change, then the hit on what it stored.
        for hit in [false, true] {
            let index = NavigationIndex::build_cached_under(&repo, cache_dir.path());
            let cached = session(&repo, index);
            let graph = cached.index.call_graph();
            check(graph, &step);
            assert_eq!(
                local_calls(graph),
                local_calls(cold.index.call_graph()),
                "{name}"
            );
            assert_eq!(queried(&cached), queried(&cold), "{name}");
            assert_eq!(
                cached.index.call_edges_loaded_from_cache(),
                Some(hit),
                "{name}: the call edges"
            );
        }
    }
}
