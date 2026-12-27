//! A call on the result of a promoted method (#1257) has the same answer without a cache, with a
//! new one, from the CPG cache, from the call-edge sidecar and after a partial rebuild that leaves
//! the caller's file cached.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::{CallGraph, CallSite};
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::types::{Evidence, SymbolRef};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// No step edits this file. Line 4 is the tainted value.
const USE: &str = "package a\n\nfunc f(c *Client) {\n\tx := \"tainted\"\n\tc.Ping().Take(x)\n\ts := c.Ping()\n\ts.Do(x)\n}\n";
const CLIENT: &str = "package a\n\nimport \"example/q\"\n\ntype Client struct{ *q.Base }\n";
const BASE: &str =
    "package q\n\ntype Base struct{}\n\nfunc (*Base) Ping() *Status { return nil }\n";
const STATUS: &str = "package q\n\ntype Status struct{}\n";
const METHODS: &str = "package q\n\nfunc (*Status) Take(v string) {\n\tprintln(v)\n}\n\nfunc (*Status) Do(v string) {\n\tprintln(v)\n}\n";
const ALT: &str = "package q\n\ntype Alt struct{}\n\nfunc (*Alt) Take(v string) {\n\tprintln(v)\n}\n\nfunc (*Alt) Do(v string) {\n\tprintln(v)\n}\n\ntype Other struct{}\n\nfunc (*Other) Ping() *Alt { return nil }\n";

const STATUS_TAKE: &str = "q/methods.go:3 exact";
const STATUS_DO: &str = "q/methods.go:7 exact";
const ALT_TAKE: &str = "q/alt.go:5 exact";
const ALT_DO: &str = "q/alt.go:9 exact";

fn sources() -> BTreeMap<&'static str, String> {
    [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("a/use.go", USE),
        ("a/client.go", CLIENT),
        ("a/near.go", "package a\n"),
        ("a/z_test.go", "package a\n"),
        ("q/base.go", BASE),
        ("q/status.go", STATUS),
        ("q/methods.go", METHODS),
        ("q/alt.go", ALT),
        ("q/tagged.go", "package q\n"),
    ]
    .into_iter()
    .map(|(path, source)| (path, source.to_string()))
    .collect()
}

/// One change, and the certain targets of `c.Ping().Take` and of `s.Do` after it.
struct Step {
    name: &'static str,
    edits: Vec<(&'static str, &'static str)>,
    take: &'static [&'static str],
    r#do: &'static [&'static str],
}

fn steps() -> Vec<Step> {
    let step = |name, edits, take, r#do| Step {
        name,
        edits,
        take,
        r#do,
    };
    let nearer = "type N struct{}\n\nfunc (*N) Take(string) {}\n\nfunc (*N) Do(string) {}\n\nfunc (*Client) Ping() *N { return nil }\n";
    vec![
        step(
            "a nearer Ping in one build",
            vec![(
                "a/near.go",
                leak(format!("//go:build direct\n\npackage a\n\n{nearer}")),
            )],
            &[][..],
            &[][..],
        ),
        step(
            "Ping returns another type",
            vec![(
                "q/base.go",
                "package q\n\ntype Base struct{}\n\nfunc (*Base) Ping() *Alt { return nil }\n",
            )],
            &[ALT_TAKE],
            &[ALT_DO],
        ),
        step(
            "Client embeds another type",
            vec![(
                "a/client.go",
                "package a\n\nimport \"example/q\"\n\ntype Client struct{ *q.Other }\n",
            )],
            &[ALT_TAKE],
            &[ALT_DO],
        ),
        step(
            "a nearer Ping in a test",
            vec![("a/z_test.go", leak(format!("package a\n\n{nearer}")))],
            &[],
            &[],
        ),
        step(
            "Status is an alias in one build",
            vec![
                (
                    "q/status.go",
                    "//go:build !linux\n\npackage q\n\ntype Status struct{}\n",
                ),
                (
                    "q/tagged.go",
                    "//go:build linux\n\npackage q\n\ntype Plain struct{}\n\ntype Status = Plain\n",
                ),
            ],
            &[],
            &[],
        ),
    ]
}

fn leak(source: String) -> &'static str {
    Box::leak(source.into_boxed_str())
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

/// The two calls on a result in `a/use.go`, each read from `calls` and from `callers`.
fn result_calls(graph: &CallGraph) -> BTreeMap<String, Published> {
    let wanted = |site: &&CallSite| {
        site.caller.file == "a/use.go" && ["Take", "Do"].contains(&site.callee_name.as_str())
    };
    let by_caller: BTreeMap<String, Published> = graph
        .calls
        .values()
        .flatten()
        .filter(wanted)
        .map(|site| (site.callee_name.clone(), published(graph, site)))
        .collect();
    let by_callee: BTreeMap<String, Published> = ["Take", "Do"]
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
    let calls = result_calls(graph);
    let name = step.name;
    for (call, expected) in [("Take", step.take), ("Do", step.r#do)] {
        assert_eq!(certain(&calls[call]), expected, "{name}: {calls:?}");
        let typed = calls[call].0.contains("ReturnTyped");
        assert_eq!(typed, !expected.is_empty(), "{name}: {call}: {calls:?}");
    }
}

/// The lines outside `a/use.go` that the value of `x` in `f` reaches.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("a/use.go".to_string(), 4)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file != "a/use.go")
        .map(|edge| (edge.to.file.clone(), edge.to.line))
        .collect()
}

/// Where the value of `x` is printed when a call on a result goes to `target`.
fn printed(target: &str) -> (String, usize) {
    let (file, line) = target.split_once(':').unwrap();
    let line: usize = line.strip_suffix(" exact").unwrap().parse().unwrap();
    (file.to_string(), line + 1)
}

fn check_values(cpg: &CodePropertyGraph, step: &Step) {
    let found = witnesses(cpg);
    for target in [STATUS_TAKE, STATUS_DO, ALT_TAKE, ALT_DO] {
        let expected = step.take.contains(&target) || step.r#do.contains(&target);
        let name = step.name;
        assert_eq!(
            found.contains(&printed(target)),
            expected,
            "{name}: {target}: {found:?}"
        );
    }
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
}

fn base() -> Step {
    Step {
        name: "as written",
        edits: Vec::new(),
        take: &[STATUS_TAKE],
        r#do: &[STATUS_DO],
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
    check_values(&seed.ctx.cpg, &base());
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
        let fresh_witnesses = witnesses(&fresh.ctx.cpg);
        check_values(&fresh.ctx.cpg, &step);
        assert_eq!(
            result_calls(&rebuilt.ctx.cpg.call_graph),
            result_calls(&fresh.ctx.cpg.call_graph),
            "{name}"
        );
        assert_eq!(witnesses(&rebuilt.ctx.cpg), fresh_witnesses, "{name}");
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::Hit(_)
            ),
            "{name}: the rebuild was not stored"
        );
        let stored = build_context(&updated, &cached).unwrap();
        assert_eq!(witnesses(&stored.ctx.cpg), fresh_witnesses, "{name}");
        assert_eq!(
            result_calls(&stored.ctx.cpg.call_graph),
            result_calls(&fresh.ctx.cpg.call_graph),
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
    let mut out = vec![format!(
        "{:?}",
        queries::callees(session, Some("f"), Some("a/use.go"), None, 1).unwrap()
    )];
    for (name, file) in [
        ("Take", "q/methods.go"),
        ("Do", "q/methods.go"),
        ("Take", "q/alt.go"),
        ("Do", "q/alt.go"),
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
                result_calls(graph),
                result_calls(cold.index.call_graph()),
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

/// The files and names that the items of an edge query point at.
fn named(evidence: &Evidence) -> BTreeSet<(String, String)> {
    let symbols = evidence
        .items
        .iter()
        .filter_map(|item| item.symbol.as_ref());
    symbols
        .filter_map(|symbol| match symbol {
            SymbolRef::Function { file, name, .. } => Some((file.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn callers_and_callees_name_the_same_edges() {
    let repo = tempfile::tempdir().unwrap();
    write(repo.path(), &sources());
    let repo = Arc::new(load_repo(repo.path()).unwrap());
    let cold = session(&repo, NavigationIndex::build(&repo));
    let f = ("a/use.go".to_string(), "f".to_string());
    let callees = queries::callees(&cold, Some("f"), Some("a/use.go"), None, 1).unwrap();
    for name in ["Take", "Do"] {
        let target = ("q/methods.go".to_string(), name.to_string());
        assert!(named(&callees).contains(&target), "{callees:?}");
        let callers = queries::callers(&cold, Some(name), Some("q/methods.go"), None, 1).unwrap();
        assert_eq!(named(&callers), BTreeSet::from([f.clone()]), "{callers:?}");
    }
}
