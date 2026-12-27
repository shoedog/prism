//! A call on a local taken from a field (#1257) has the same answer without a cache, with a new
//! one, from the CPG cache, from the call-edge sidecar and after a partial rebuild that leaves
//! the caller's file cached.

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

/// No step edits this file. Line 4 is the tainted value.
const USE: &str = "package p\n\nfunc f(s S) {\n\tx := \"tainted\"\n\tt := s.t\n\tt.Run(x)\n\tr := s.r\n\tr.Do(x)\n}\n";
const S: &str = "package p\n\ntype S struct {\n\tt T\n\tr R\n}\n";
const T: &str = "package p\n\ntype T struct{}\n\nfunc (*T) Run(v string) {\n\tprintln(v)\n}\n";
const U: &str = "package p\n\ntype U struct{}\n\nfunc (U) Run(v string) {\n\tprintln(v)\n}\n\ntype R interface{ Hidden; Do(string) }\n";
const A: &str = "package p\n\ntype A struct{}\n\nfunc (A) Do(v string) {\n\tprintln(v)\n}\n\nfunc (A) Extra() {}\n";
const B: &str = "package p\n\ntype B struct{}\n\nfunc (B) Do(v string) {\n\tprintln(v)\n}\n";
const EMPTY: &str = "package p\n";

const T_RUN: &str = "t.go:5 exact";
const U_RUN: &str = "u.go:5 exact";
const A_DO: &str = "a.go:5 exact";
const B_DO: &str = "b.go:5 exact";

fn sources() -> BTreeMap<&'static str, String> {
    [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("use.go", USE),
        ("s.go", S),
        ("t.go", T),
        ("u.go", U),
        ("a.go", A),
        ("b.go", B),
        ("hidden.go", "package p\n\ntype Hidden interface{}\n"),
        ("tagged.go", EMPTY),
    ]
    .into_iter()
    .map(|(path, source)| (path, source.to_string()))
    .collect()
}

/// One change, and the certain targets of `t.Run` and of `r.Do` after it.
struct Step {
    name: &'static str,
    edits: Vec<(&'static str, &'static str)>,
    run: &'static [&'static str],
    r#do: &'static [&'static str],
}

fn steps() -> Vec<Step> {
    let step = |name, edits, run, r#do| Step {
        name,
        edits,
        run,
        r#do,
    };
    vec![
        step(
            "the field has another type",
            vec![("s.go", "package p\n\ntype S struct {\n\tt U\n\tr R\n}\n")],
            &[U_RUN][..],
            &[A_DO, B_DO][..],
        ),
        step(
            "the field moves into an embed",
            vec![(
                "s.go",
                "package p\n\ntype E struct{ t T }\n\ntype S struct {\n\tE\n\tr R\n}\n",
            )],
            &[],
            &[A_DO, B_DO],
        ),
        step(
            "(*T).Run is removed",
            vec![("t.go", "package p\n\ntype T struct{}\n")],
            &[],
            &[A_DO, B_DO],
        ),
        step(
            "a file with a tag declares the method",
            vec![
                ("t.go", "package p\n\ntype T struct{}\n"),
                (
                    "tagged.go",
                    "//go:build linux\n\npackage p\n\nfunc (*T) Run(v string) {\n\tprintln(v)\n}\n",
                ),
            ],
            &[],
            &[A_DO, B_DO],
        ),
        step(
            "a file with a tag declares the type",
            vec![
                (
                    "t.go",
                    "package p\n\nfunc (*T) Run(v string) {\n\tprintln(v)\n}\n",
                ),
                (
                    "tagged.go",
                    "//go:build linux\n\npackage p\n\ntype T struct{}\n",
                ),
            ],
            &[],
            &[A_DO, B_DO],
        ),
        step(
            "A loses Do",
            vec![("a.go", "package p\n\ntype A struct{}\n")],
            &[T_RUN],
            &[B_DO],
        ),
        step(
            "T becomes an alias",
            vec![("t.go", "package p\n\ntype T = U\n")],
            &[U_RUN],
            &[A_DO, B_DO],
        ),
        step(
            "the embedded interface has two declarations",
            vec![
                (
                    "hidden.go",
                    "//go:build special\n\npackage p\n\ntype Hidden interface{}\n",
                ),
                (
                    "tagged.go",
                    "//go:build !special\n\npackage p\n\ntype More interface{ Extra() }\n\ntype Hidden = More\n",
                ),
            ],
            &[T_RUN],
            &[],
        ),
        step(
            "the module path changes",
            vec![("go.mod", "module other\n\ngo 1.22\n")],
            &[T_RUN],
            &[A_DO, B_DO],
        ),
    ]
}

/// Everything the receiver pass publishes on a site, and what the site resolves to.
pub(super) type Published = (String, Vec<String>);

pub(super) fn published(graph: &CallGraph, site: &CallSite) -> Published {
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
    let by_callee: BTreeMap<String, Published> = ["Run", "Do"]
        .iter()
        .flat_map(|name| graph.callers.get(*name).into_iter().flatten())
        .filter(wanted)
        .map(|site| (site.callee_name.clone(), published(graph, site)))
        .collect();
    assert_eq!(by_caller, by_callee, "the two copies of a site differ");
    assert_eq!(by_caller.len(), 2);
    by_caller
}

pub(super) fn certain(published: &Published) -> Vec<&str> {
    let targets = published.1.iter().map(String::as_str);
    targets.filter(|t| t.ends_with(" exact")).collect()
}

fn check(graph: &CallGraph, step: &Step) {
    let calls = local_calls(graph);
    let name = step.name;
    assert_eq!(certain(&calls["Run"]), step.run, "{name}: {calls:?}");
    assert_eq!(certain(&calls["Do"]), step.r#do, "{name}: {calls:?}");
    for call in ["Run", "Do"] {
        let typed = calls[call].0.contains("FieldTyped");
        let expected = if call == "Run" {
            !step.run.is_empty()
        } else {
            !step.r#do.is_empty()
        };
        assert_eq!(typed, expected, "{name}: {call}: {calls:?}");
    }
}

/// The `println` lines that the value of `x` in `f` reaches.
fn witnesses(cpg: &CodePropertyGraph) -> BTreeSet<(String, usize)> {
    cpg.taint_forward(&[("use.go".to_string(), 4)])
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
        run: &[T_RUN],
        r#do: &[A_DO, B_DO],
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
    let into_t = ("t.go".to_string(), 6);
    assert!(witnesses(&seed.ctx.cpg).contains(&into_t));
    for file in ["a.go", "b.go"] {
        assert!(witnesses(&seed.ctx.cpg).contains(&(file.to_string(), 6)));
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
        let fresh_witnesses = witnesses(&fresh.ctx.cpg);
        for (target, file) in [(A_DO, "a.go"), (B_DO, "b.go")] {
            assert_eq!(
                fresh_witnesses.contains(&(file.to_string(), 6)),
                step.r#do.contains(&target),
                "{name}: {file}"
            );
        }
        assert_eq!(
            local_calls(&rebuilt.ctx.cpg.call_graph),
            local_calls(&fresh.ctx.cpg.call_graph),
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
            local_calls(&stored.ctx.cpg.call_graph),
            local_calls(&fresh.ctx.cpg.call_graph),
            "{name}: from the CPG cache"
        );
    }
}

pub(super) fn session(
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
        queries::callees(session, Some("f"), Some("use.go"), None, 1).unwrap()
    )];
    for (name, file) in [
        ("Run", "t.go"),
        ("Run", "u.go"),
        ("Do", "a.go"),
        ("Do", "b.go"),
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
