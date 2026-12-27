//! Cached and partial builds after the declarations behind the result of an interface method,
//! where the interface embeds one of another package, change (#1180).

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::cpg::{CodePropertyGraph, CpgNode, ReturnFlowMode, VarAccess};
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{cache::nav_cache_subdir, queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use prism::resolution::ResolutionConfidence;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const API: &str =
    "package api\n\ntype T struct{}\n\nfunc (T) Take(taken string) { println(taken) }\n\n\
                   type U struct{}\n\nfunc (U) Take(taken string) { println(taken) }\n\n\
                   type Getter interface{ Get() T }\n";
const PAGE: &str = "package page\n\nimport \"example/api\"\n\ntype Mid interface{ api.Getter }\n\n\
                    type Page interface {\n\tMid\n\tKind()\n}\n\n\
                    type Store interface{ Open() Page }\n";

/// The file of the caller: no step edits it.
const USE: &str = "package page\n\nimport \"strings\"\n\nvar _ = strings.ToUpper\n\n\
                   func use(x Page, s Store) {\n\tuser := \"tainted\"\n\tx.Get().Take(user)\n\
                   \ty := s.Open()\n\ty.Kind()\n}\n";

fn sources() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("go.mod", "module example\n\ngo 1.22\n".to_string()),
        ("go.work", "go 1.22\n\nuse (\n\t.\n\t./api\n)\n".to_string()),
        ("api/go.mod", "module example/api\n\ngo 1.22\n".to_string()),
        ("api/api.go", API.to_string()),
        ("api/shadow.go", "package api\n".to_string()),
        ("page/page.go", PAGE.to_string()),
        ("page/use.go", USE.to_string()),
        (
            "page/good.go",
            "package page\n\nimport \"example/api\"\n\ntype Good struct{}\n\n\
             func (Good) Kind()      {}\nfunc (Good) Get() api.T { return api.T{} }\n\n\
             type T struct{}\n\nfunc (T) Take(taken string) {}\n"
                .to_string(),
        ),
        (
            "page/decoy.go",
            "package page\n\ntype Decoy struct{}\n\nfunc (Decoy) Kind() {}\n\n\
             func (Decoy) Take() {}\n"
                .to_string(),
        ),
    ])
}

/// What prism says of the two calls: the certain targets of each, then its drop reason.
type Calls = (Vec<String>, Vec<String>);

const BY_GETTER: [&str; 1] = ["T api/api.go"];
/// `Good` has `Get` and `Kind`; `Decoy` lacks `Get`.
const BY_STORE: [&str; 1] = ["Good page/good.go"];
const WITHOUT_GET: [&str; 2] = ["Decoy page/decoy.go", "Good page/good.go"];

fn both(get: &[&str], kind: &[&str]) -> Calls {
    let own = |targets: &[&str]| targets.iter().map(|t| t.to_string()).collect();
    (own(get), own(kind))
}

/// Before every step and after each undo.
fn base() -> Calls {
    both(&BY_GETTER, &BY_STORE)
}

/// One file changed after `sources`, and the calls then; then the file as it was.
fn steps() -> Vec<(&'static str, String, Calls)> {
    let edits = [
        (
            "api/api.go",
            API.replace("Get() T", "Get() U"),
            both(&["U api/api.go"], &["drop ExternalReceiver"]),
        ),
        (
            "api/api.go",
            API.replace(
                "type Getter interface{ Get() T }",
                "type Getter = Real\n\ntype Real interface{ Get() T }",
            ),
            both(&["drop MultiOwnerCollision"], &["drop ExternalReceiver"]),
        ),
        (
            "api/api.go",
            API.replace("interface{ Get() T }", "interface{}"),
            both(&["drop MultiOwnerCollision"], &WITHOUT_GET),
        ),
        (
            "page/page.go",
            PAGE.replace(
                "import \"example/api\"\n",
                "import (\n\t\"example/api\"\n\t\"fmt\"\n)\n",
            )
            .replace("\tMid\n", "\tMid\n\tfmt.Stringer\n"),
            both(&BY_GETTER, &["drop ExternalReceiver"]),
        ),
        (
            "page/page.go",
            PAGE.replace("import \"example/api\"\n\n", "")
                .replace("interface{ api.Getter }", "interface{}"),
            both(&["drop MultiOwnerCollision"], &WITHOUT_GET),
        ),
        (
            "api/shadow.go",
            "package api\n\ntype string = int\n".to_string(),
            both(&["drop MultiOwnerCollision"], &["drop ExternalReceiver"]),
        ),
        (
            "api/go.mod",
            "module example/moved\n\ngo 1.22\n".to_string(),
            both(&["drop MultiOwnerCollision"], &["drop ExternalReceiver"]),
        ),
        // Go cannot build this one. The first call keeps its receiver, as for a plain
        // `api.Getter`; the signature of `Good.Get` no longer matches that of `api`.
        (
            "go.work",
            "go 1.22\n\nuse .\n".to_string(),
            both(&BY_GETTER, &["drop ExternalReceiver"]),
        ),
    ];
    let files = sources();
    let mut steps = Vec::new();
    for (path, source, calls) in edits {
        steps.push((path, source, calls));
        steps.push((path, files[path].clone(), base()));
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

/// The certain targets of the call of `callee` in `page/use.go`, or its drop reason.
fn targets(graph: &CodePropertyGraph, callee: &str) -> Vec<String> {
    let graph = &graph.call_graph;
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.file == "page/use.go" && site.callee_name == callee)
        .unwrap_or_else(|| panic!("{callee} site"));
    let outcome = graph.resolve_call_site_full(site);
    let mut found: BTreeSet<String> = outcome
        .resolved
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.confidence, ResolutionConfidence::Exact, "{callee}");
            let owner = graph.method_owners.get(hit.target);
            format!("{} {}", owner.map_or("?", String::as_str), hit.target.file)
        })
        .collect();
    found.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
    found.into_iter().collect()
}

fn calls(graph: &CodePropertyGraph) -> Calls {
    (targets(graph, "Take"), targets(graph, "Kind"))
}

/// The `println` uses that `user` reaches, each as `file:line`.
fn value(graph: &CodePropertyGraph) -> BTreeSet<String> {
    let start = USE.find("user :=").unwrap();
    let seed = graph
        .graph
        .node_indices()
        .find(|&id| {
            matches!(graph.node(id), CpgNode::Variable { file, start_byte, access: VarAccess::Def, .. }
                if file == "page/use.go" && *start_byte == start)
        })
        .expect("user");
    graph
        .taint_trace_nodes_with_mode(&[seed], None, ReturnFlowMode::On)
        .frontier()
        .into_iter()
        .filter_map(|id| match graph.node(id) {
            CpgNode::Variable { file, line, .. } if file != "page/use.go" => {
                Some(format!("{file}:{line}"))
            }
            _ => None,
        })
        .collect()
}

/// The value goes into `T.Take` or `U.Take` of `api` when the call has that target.
fn check(graph: &CodePropertyGraph, expected: &Calls, step: &str) {
    assert_eq!(&calls(graph), expected, "{step}");
    let into_api = value(graph).iter().any(|at| at.starts_with("api/api.go:"));
    let has_target = expected.0.iter().any(|t| t.ends_with("api/api.go"));
    assert_eq!(into_api, has_target, "{step}: value");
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
    check(&seed.ctx.cpg, &base(), "seed");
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
        // A change of a Go file leaves the caller's file cached. A change of `go.mod` or
        // `go.work` rebuilds.
        if path.ends_with(".go") {
            assert!(
                matches!(
                    outcome,
                    CacheResult::PartialHit { changed_files, .. }
                        if changed_files == BTreeSet::from([path.to_string()])
                ),
                "{step}: not a partial hit of one file"
            );
            partial += 1;
        } else {
            assert!(matches!(outcome, CacheResult::Miss), "{step}");
        }
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        check(&fresh.ctx.cpg, &expected, &step);
        check(&rebuilt.ctx.cpg, &expected, &step);
        assert_eq!(value(&rebuilt.ctx.cpg), value(&fresh.ctx.cpg), "{step}");
    }
    assert_eq!(partial, 12);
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

fn answers(session: &NavigationSession) -> (Calls, BTreeSet<String>, serde_json::Value, String) {
    let graph = session.index.cpg();
    let callees = queries::callees(session, Some("use"), Some("page/use.go"), None, 1).unwrap();
    (
        calls(graph),
        value(graph),
        queries::interface_dispatch_manifest(&graph.call_graph),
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
    let mut all = vec![("go.mod", files["go.mod"].clone(), base())];
    all.extend(steps());
    for (index, (path, source, expected)) in all.into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(root, &files);
        let (cold, outcome) = session(root, None);
        assert_eq!(outcome, [None, Some(false)], "{step}: no cache");
        check(cold.index.cpg(), &expected, &step);
        let cold = answers(&cold);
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
