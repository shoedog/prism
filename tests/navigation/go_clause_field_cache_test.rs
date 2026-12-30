//! A call on a written field of a type-switch variable (#1257) has the same answer without a
//! cache, with a new one, from the CPG cache, from the call-edge sidecar and after a partial
//! rebuild that leaves the caller's file cached. No step edits the caller.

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

/// Line 8 is the tainted value.
const USE: &str = "package a\n\nimport \"example/q\"\n\nfunc accept(func(string) string) {}\n\n\
    func use(x any) {\n\ta := \"tainted\"\n\tswitch v := x.(type) {\n\tcase *q.Box:\n\
    \t\tr := v.F.Send(a)\n\t\taccept(v.F.Send)\n\t\tprintln(r)\n\t}\n}\n";
const BOX: &str = "package q\n\nimport k \"example/other\"\n\ntype Box struct{ F k.Leaf }\n";
/// Line 5 of each file is the formal of `Send`, line 6 its return.
const LEAF: &str =
    "package other\n\ntype Leaf struct{}\n\nfunc (Leaf) Send(s string) string {\n\treturn s\n}\n";
const RIVAL: &str =
    "package other\n\ntype Rival struct{}\n\nfunc (Rival) Send(s string) string {\n\treturn s\n}\n";
const THIRD: &str =
    "package third\n\ntype Leaf struct{}\n\nfunc (Leaf) Send(s string) string {\n\treturn s\n}\n";

const TARGETS: [&str; 3] = ["other/leaf.go", "other/rival.go", "third/leaf.go"];

fn sources() -> BTreeMap<&'static str, String> {
    [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("a/use.go", USE),
        ("q/box.go", BOX),
        ("q/tagged.go", "package q\n"),
        ("other/leaf.go", LEAF),
        ("other/rival.go", RIVAL),
        ("third/leaf.go", THIRD),
    ]
    .into_iter()
    .map(|(path, source)| (path, source.to_string()))
    .collect()
}

/// One change, and the file of the certain target of the two uses of `v.F.Send` after it.
struct Step {
    name: &'static str,
    edits: Vec<(&'static str, &'static str)>,
    target: Option<&'static str>,
}

fn base() -> Step {
    Step {
        name: "as written",
        edits: Vec::new(),
        target: Some("other/leaf.go"),
    }
}

fn steps() -> Vec<Step> {
    let step = |name, edits, target| Step {
        name,
        edits,
        target,
    };
    vec![
        step(
            "the field has another type",
            vec![(
                "q/box.go",
                "package q\n\nimport k \"example/other\"\n\ntype Box struct{ F k.Rival }\n",
            )],
            Some("other/rival.go"),
        ),
        step(
            "the method is gone",
            vec![("other/leaf.go", "package other\n\ntype Leaf struct{}\n")],
            None,
        ),
        step(
            "the supplier imports another package",
            vec![(
                "q/box.go",
                "package q\n\nimport k \"example/third\"\n\ntype Box struct{ F k.Leaf }\n",
            )],
            Some("third/leaf.go"),
        ),
        step(
            "a competing tagged declaration",
            vec![
                (
                    "q/box.go",
                    "//go:build !special\n\npackage q\n\nimport k \"example/other\"\n\n\
                     type Box struct{ F k.Leaf }\n",
                ),
                (
                    "q/tagged.go",
                    "//go:build special\n\npackage q\n\nimport k \"example/third\"\n\n\
                     type Box struct{ F k.Leaf }\n",
                ),
            ],
            None,
        ),
    ]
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

/// The call `v.F.Send(a)`, read from `calls` and from `callers`.
fn call(graph: &CallGraph) -> Published {
    let wanted = |site: &&CallSite| site.caller.file == "a/use.go" && site.callee_name == "Send";
    let by_caller: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(wanted)
        .map(|site| published(graph, site))
        .collect();
    let by_callee: Vec<_> = graph
        .callers
        .get("Send")
        .into_iter()
        .flatten()
        .filter(wanted)
        .map(|site| published(graph, site))
        .collect();
    assert_eq!(by_caller, by_callee, "the two copies of the site differ");
    let [one] = <[Published; 1]>::try_from(by_caller).expect("one call");
    one
}

/// The methods that `use` hands on.
fn registrations(graph: &CallGraph) -> Vec<String> {
    let rows = graph.go_registrations.iter();
    rows.map(|row| format!("{}:{}", row.target.file, row.target.start_line))
        .collect()
}

fn check(graph: &CallGraph, step: &Step) {
    let name = step.name;
    let (fields, targets) = call(graph);
    let certain: Vec<_> = targets.iter().filter(|t| t.ends_with(" exact")).collect();
    let expected: Vec<_> = step
        .target
        .iter()
        .map(|file| format!("{file}:5 exact"))
        .collect();
    assert_eq!(certain, expected.iter().collect::<Vec<_>>(), "{name}");
    assert_eq!(
        fields.contains("FieldTyped"),
        step.target.is_some(),
        "{name}: {fields}"
    );
    let rows: Vec<_> = step.target.iter().map(|file| format!("{file}:5")).collect();
    assert_eq!(registrations(graph), rows, "{name}");
}

/// The lines outside `a/use.go` that the value of `a` in `use` reaches.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("a/use.go".to_string(), 8)])
        .iter()
        .flat_map(|path| &path.edges)
        .filter(|edge| edge.to.file != "a/use.go")
        .map(|edge| (edge.to.file.clone(), edge.to.line))
        .collect()
}

/// The walk reaches the formal and the return of the certain target, and of no other `Send`.
fn check_values(cpg: &CodePropertyGraph, step: &Step) {
    let found = witnesses(cpg);
    let name = step.name;
    for file in TARGETS {
        for line in [5, 6] {
            assert_eq!(
                found.contains(&(file.to_string(), line)),
                step.target == Some(file),
                "{name}: {file}:{line}: {found:?}"
            );
        }
    }
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
}

/// Write `version` over that of every cache file called `name` below `dir`, which starts with
/// it. The number of files changed.
fn set_version(dir: &Path, name: &str, version: u32) -> usize {
    let mut changed = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            changed += set_version(&path, name, version);
        } else if path.file_name().is_some_and(|file| file == name) {
            let mut bytes = std::fs::read(&path).unwrap();
            bytes[..4].copy_from_slice(&version.to_le_bytes());
            std::fs::write(path, bytes).unwrap();
            changed += 1;
        }
    }
    changed
}

/// The CPG cache version and the sidecar version before the rule.
const EARLIER_CPG: u32 = 322;
const EARLIER_EDGES: u32 = 165;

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
        // The rebuild keeps the caller from the cache: a cold one would pass for it.
        let CacheResult::PartialHit { changed_files, .. } =
            cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path())
        else {
            panic!("{name}: no partial hit");
        };
        assert_eq!(changed_files, touched, "{name}");
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        check(&fresh.ctx.cpg.call_graph, &step);
        check_values(&fresh.ctx.cpg, &step);
        let fresh_witnesses = witnesses(&fresh.ctx.cpg);
        let same_as_fresh = |graph: &CodePropertyGraph, from: &str| {
            assert_eq!(
                call(&graph.call_graph),
                call(&fresh.ctx.cpg.call_graph),
                "{name}: {from}"
            );
            assert_eq!(
                registrations(&graph.call_graph),
                registrations(&fresh.ctx.cpg.call_graph),
                "{name}: {from}"
            );
            assert_eq!(witnesses(graph), fresh_witnesses, "{name}: {from}");
        };
        same_as_fresh(&rebuilt.ctx.cpg, "partial rebuild");
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::Hit(_)
            ),
            "{name}: the rebuild was not stored"
        );
        let stored = build_context(&updated, &cached).unwrap();
        same_as_fresh(&stored.ctx.cpg, "from the CPG cache");
    }

    // A cache that the version before the rule wrote is not read.
    let updated = load_review_inputs(&cached, &diff).unwrap();
    let hashes = cpg_cache::compute_file_hashes(&updated.sources);
    let key = cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
    assert_eq!(
        set_version(cache.path(), "cpg-cache-v2.bin", EARLIER_CPG),
        1
    );
    assert!(matches!(
        cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
        CacheResult::Miss
    ));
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

/// What the edge queries of `use` and of each `Send` say, compared whole.
fn queried(session: &NavigationSession, step: &Step) -> Vec<String> {
    let forward = queries::callees(session, Some("use"), Some("a/use.go"), None, 1).unwrap();
    // The items only: a warning may name a file that the query does not answer with.
    let found = format!("{:?}", forward.items);
    let forward = format!("{forward:?}");
    let name = step.name;
    for file in TARGETS {
        assert_eq!(
            found.contains(file),
            step.target == Some(file),
            "{name}: callees: {forward}"
        );
    }
    let mut out = vec![forward];
    for file in TARGETS {
        let reverse = queries::callers(session, Some("Send"), Some(file), None, 1);
        let found = reverse
            .as_ref()
            .is_ok_and(|evidence| format!("{:?}", evidence.items).contains("a/use.go"));
        let reverse = format!("{:?}", reverse.map_err(|e| format!("{e:?}")));
        assert_eq!(
            found,
            step.target == Some(file),
            "{name}: callers of {file}: {reverse}"
        );
        out.push(reverse);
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
        let expected = queried(&cold, &step);
        // The first build after the change, then the hit on what it stored.
        for hit in [false, true] {
            let index = NavigationIndex::build_cached_under(&repo, cache_dir.path());
            let cached = session(&repo, index);
            let graph = cached.index.call_graph();
            check(graph, &step);
            assert_eq!(call(graph), call(cold.index.call_graph()), "{name}");
            assert_eq!(queried(&cached, &step), expected, "{name}");
            assert_eq!(
                cached.index.call_edges_loaded_from_cache(),
                Some(hit),
                "{name}: the call edges"
            );
        }
    }

    // A sidecar that the version before the rule wrote is not read.
    let sidecar = "resolved-call-edge-index.bin";
    assert_eq!(set_version(cache_dir.path(), sidecar, EARLIER_EDGES), 1);
    let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
    let index = NavigationIndex::build_cached_under(&repo, cache_dir.path());
    index.resolved_call_edges();
    assert_eq!(index.call_edges_loaded_from_cache(), Some(false));
}
