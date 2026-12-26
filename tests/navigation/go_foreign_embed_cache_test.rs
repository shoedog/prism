//! Cached and partial builds after the declarations behind a call on an interface with an embed
//! of another package change (#1180).

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{cache::nav_cache_subdir, queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use prism::resolution::ResolutionConfidence;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const NAMER: &str = "package api\n\ntype Namer interface{ Name() string }\n";
const PAGE: &str = "package page\n\nimport \"example/api\"\n\ntype Page interface {\n\tapi.Namer\n\tKind() string\n}\n";

/// The file of the caller: no step edits it.
const USE: &str = "package page\n\nimport \"strings\"\n\nvar _ = strings.ToUpper\n\n\
                   func use(x Page) { x.Kind() }\n";

fn implementer(name: &str, methods: &[&str]) -> String {
    let methods: String = methods
        .iter()
        .map(|method| format!("func ({name}) {method}() string {{ return \"\" }}\n"))
        .collect();
    format!("package page\n\ntype {name} struct{{}}\n\n{methods}")
}

fn sources() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        ("api/api.go", NAMER.to_string()),
        ("api/shadow.go", "package api\n".to_string()),
        (
            "other/other.go",
            "package other\n\ntype Tagger interface{ Tag() string }\n".to_string(),
        ),
        ("page/page.go", PAGE.to_string()),
        ("page/use.go", USE.to_string()),
        ("page/good.go", implementer("Good", &["Name", "Kind"])),
        (
            "page/full.go",
            implementer("Full", &["Name", "Kind", "More"]),
        ),
        ("page/tagged.go", implementer("Tagged", &["Tag", "Kind"])),
        ("page/decoy.go", implementer("Decoy", &["Kind"])),
    ])
}

const BOTH: [&str; 2] = ["page/full.go", "page/good.go"];

/// One file changed after `sources`, and the certain targets of `x.Kind()`; then the file as it
/// was, with the targets of `sources` again.
fn steps() -> Vec<(&'static str, String, Vec<&'static str>)> {
    let edits = [
        (
            "api/api.go",
            "package api\n\ntype Namer interface {\n\tName() string\n\tMore() string\n}\n"
                .to_string(),
            vec!["page/full.go"],
        ),
        (
            "api/api.go",
            "package api\n\ntype Namer = Real\n\ntype Real interface{ Name() string }\n"
                .to_string(),
            vec![],
        ),
        (
            "page/page.go",
            PAGE.replace("\"example/api\"", "\"example/other\"")
                .replace("api.Namer", "other.Tagger"),
            vec!["page/tagged.go"],
        ),
        (
            "api/shadow.go",
            "package api\n\ntype string = int\n".to_string(),
            vec![],
        ),
        ("go.mod", "module moved\n\ngo 1.22\n".to_string(), vec![]),
    ];
    let base = sources();
    let mut steps = Vec::new();
    for (path, source, targets) in edits {
        steps.push((path, source, targets));
        steps.push((path, base[path].clone(), BOTH.to_vec()));
    }
    steps
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
}

/// The files of the certain targets of `x.Kind()`.
fn targets(graph: &CallGraph) -> Vec<String> {
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.file == "page/use.go" && site.callee_name == "Kind")
        .expect("x.Kind() site");
    let found: BTreeSet<String> = graph
        .resolve_call_site_full(site)
        .resolved
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.confidence, ResolutionConfidence::Exact);
            hit.target.file.clone()
        })
        .collect();
    found.into_iter().collect()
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
    assert_eq!(targets(&seed.ctx.cpg.call_graph), BOTH, "seed");
    drop(seed);

    let mut partial = 0;
    for (index, (path, source, expected)) in steps().into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(repo.path(), &files);
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        let outcome = cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        // A change of a Go file leaves the caller's file cached. A change of `go.mod` rebuilds.
        if path == "go.mod" {
            assert!(matches!(outcome, CacheResult::Miss), "{step}");
        } else {
            assert!(
                matches!(
                    outcome,
                    CacheResult::PartialHit { changed_files, .. }
                        if changed_files == BTreeSet::from([path.to_string()])
                ),
                "{step}: not a partial hit of one file"
            );
            partial += 1;
        }
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        assert_eq!(targets(&fresh.ctx.cpg.call_graph), expected, "{step}");
        assert_eq!(targets(&rebuilt.ctx.cpg.call_graph), expected, "{step}");
    }
    assert_eq!(partial, 8);
}

/// The session, and whether its CPG and its call edges came from a cache.
fn session(root: &Path, cache: Option<&Path>) -> (NavigationSession, Vec<Option<bool>>) {
    let repo = Arc::new(load_repo(root).unwrap());
    let index = match cache {
        Some(dir) => NavigationIndex::build_cached_under(&repo, dir),
        None => NavigationIndex::build(&repo),
    };
    let session = NavigationSession {
        repo,
        index: Arc::new(index),
    };
    // The callees of `use` force the call edges.
    queries::callees(&session, Some("use"), Some("page/use.go"), None, 1).unwrap();
    let outcome = vec![
        session.index.cpg_loaded_from_cache(),
        session.index.call_edges_loaded_from_cache(),
    ];
    (session, outcome)
}

fn answers(session: &NavigationSession) -> (Vec<String>, serde_json::Value, String) {
    let graph = session.index.call_graph();
    let callees = queries::callees(session, Some("use"), Some("page/use.go"), None, 1).unwrap();
    (
        targets(graph),
        queries::interface_dispatch_manifest(graph),
        format!("{callees:?}"),
    )
}

fn sidecar(root: &Path, cache: &Path) -> PathBuf {
    nav_cache_subdir(cache, &load_repo(root).unwrap()).join("resolved-call-edge-index.bin")
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (root, cache) = (repo_dir.path(), cache_dir.path());
    let mut files = sources();
    write(root, &files);
    let mut all = vec![("go.mod", files["go.mod"].clone(), BOTH.to_vec())];
    all.extend(steps());
    for (index, (path, source, expected)) in all.into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(root, &files);
        let (cold, outcome) = session(root, None);
        assert_eq!(outcome, [None, Some(false)], "{step}: no cache");
        let cold = answers(&cold);
        assert_eq!(cold.0, expected, "{step}");
        // The first build after the change, then an exact CPG hit that computes the edges
        // again, then one that reads them from the sidecar.
        let (first, outcome) = session(root, Some(cache));
        assert_eq!(outcome, [Some(false), Some(false)], "{step}: new cache");
        assert_eq!(answers(&first), cold, "{step}: new cache");
        std::fs::remove_file(sidecar(root, cache)).unwrap();
        let (hit, outcome) = session(root, Some(cache));
        assert_eq!(outcome, [Some(true), Some(false)], "{step}: CPG hit");
        assert_eq!(answers(&hit), cold, "{step}: CPG hit");
        let (edges, outcome) = session(root, Some(cache));
        assert_eq!(outcome, [Some(true), Some(true)], "{step}: edge hit");
        assert_eq!(answers(&edges), cold, "{step}: edge hit");
    }
}
