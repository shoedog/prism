//! The answers of calls on a method's own receiver (#1257) are equal without a cache, with a
//! new one, from the CPG cache and from the call-edge sidecar, also after an edit that leaves
//! the caller's file cached.

use super::go_concrete_cache_test::{write, EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::navigation::types::SymbolRef;
use prism::navigation::{cache::nav_cache_subdir, queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::path::Path;
use std::sync::{Arc, Mutex};

const TYPES: &str =
    "package a\n\ntype base struct{}\n\nfunc (base) Solo() {}\n\ntype P struct{ base }\n";
const USE: &str = "package a\n\nfunc (p *P) Own() {\n\tp.Get()\n\tp.Solo()\n}\n";
const GET: &str = "package a\n\nfunc (p *P) Get() {}\n";
const B: &str =
    "package b\n\ntype P struct{ n int }\n\nfunc (p *P) Get() {}\n\nfunc (p *P) Solo() {}\n";

/// The callees of `Own`, and whether the CPG and the call edges came from a cache.
fn callees(root: &Path, cache: Option<&Path>) -> (Vec<String>, Option<bool>, Option<bool>) {
    let repo = load_repo(root).unwrap();
    let index = match cache {
        Some(dir) => NavigationIndex::build_cached_under(&repo, dir),
        None => NavigationIndex::build(&repo),
    };
    let session = NavigationSession {
        repo: Arc::new(repo),
        index: Arc::new(index),
    };
    let found = queries::callees(&session, Some("Own"), Some("a/use.go"), None, 1).unwrap();
    // A dropped call is an item without a symbol.
    let mut edges: Vec<String> = found
        .items
        .iter()
        .filter_map(|item| match item.symbol.as_ref()? {
            SymbolRef::Function { file, .. } => Some(format!("{file} {:.1}", item.score)),
            other => panic!("{other:?}"),
        })
        .collect();
    edges.sort();
    let index = &session.index;
    (
        edges,
        index.cpg_loaded_from_cache(),
        index.call_edges_loaded_from_cache(),
    )
}

/// The same answer without a cache, from the updated cache and from the sidecar it wrote.
fn assert_after_edit(root: &Path, cache: &Path, expected: &[&str]) {
    assert_eq!(callees(root, None).0, expected);
    let updated = callees(root, Some(cache));
    assert_eq!(updated.0, expected);
    assert_eq!(updated.2, Some(false), "the edit must miss the sidecar");
    let hit = callees(root, Some(cache));
    assert_eq!(hit.0, expected);
    assert_eq!(hit.2, Some(true));
}

#[test]
fn own_receiver_answers_match_no_cache_cold_cpg_hit_sidecar_hit_and_partial_hits() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (root, cache) = (repo_dir.path(), cache_dir.path());
    write(root, "go.mod", "module example\n\ngo 1.22\n");
    write(root, "a/types.go", TYPES);
    write(root, "a/use.go", USE);
    write(root, "a/get.go", GET);
    write(root, "b/b.go", B);

    let beside = ["a/get.go 1.0"];
    assert_eq!(callees(root, None).0, beside);
    let cold = callees(root, Some(cache));
    assert_eq!(
        cold,
        (beside.map(String::from).to_vec(), Some(false), Some(false))
    );

    let sidecar =
        nav_cache_subdir(cache, &load_repo(root).unwrap()).join("resolved-call-edge-index.bin");
    std::fs::remove_file(&sidecar).expect("the cold query wrote the sidecar");
    let cpg_hit = callees(root, Some(cache));
    assert_eq!(
        cpg_hit,
        (beside.map(String::from).to_vec(), Some(true), Some(false))
    );
    let sidecar_hit = callees(root, Some(cache));
    assert_eq!(sidecar_hit.0, beside);
    assert_eq!(sidecar_hit.2, Some(true));

    // Without the namesake the promoted `base.Solo` is certain too; the caller stays cached.
    let alone = ["a/get.go 1.0", "a/types.go 1.0"];
    std::fs::remove_file(root.join("b/b.go")).unwrap();
    assert_after_edit(root, cache, &alone);
    write(root, "b/b.go", B);
    assert_after_edit(root, cache, &beside);

    // `Get` moves to another file of the package.
    std::fs::remove_file(root.join("a/get.go")).unwrap();
    write(root, "a/other.go", GET);
    assert_after_edit(root, cache, &["a/other.go 1.0"]);
}
