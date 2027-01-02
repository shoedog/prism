use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use prism::navigation::types::{EvidenceItem, Reason, SymbolRef};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::{load_repo, LoadedRepo};
use prism::resolution::ResolutionConfidence;
use std::sync::{Arc, Mutex};

#[path = "../fixtures/js_field_class_cache.rs"]
mod fixture;
use fixture::{CALLER, CALLER_NAME, EDITS, INITIAL, INITIAL_TARGET};

fn query(repo: &Arc<LoadedRepo>, index: Arc<NavigationIndex>) -> Vec<EvidenceItem> {
    let session = NavigationSession {
        repo: Arc::clone(repo),
        index,
    };
    queries::callees(&session, Some(CALLER_NAME), Some(CALLER), None, 1)
        .unwrap()
        .items
}

fn check_exact(items: &[EvidenceItem], target: Option<(&str, usize)>, step: &str) {
    let exact = items
        .iter()
        .filter(|item| item.resolution_confidence == Some(ResolutionConfidence::Exact))
        .map(|item| {
            let Some(SymbolRef::Function {
                file, start_line, ..
            }) = &item.symbol
            else {
                panic!("{step}: expected a function: {item:?}");
            };
            assert!(
                item.why.iter().any(|reason| matches!(
                    reason, Reason::Resolution { kind, .. } if kind == "field_typed"
                )),
                "{step}: {item:?}"
            );
            (file.as_str(), *start_line)
        })
        .collect::<Vec<_>>();
    assert_eq!(exact, target.as_slice(), "{step}");
    if target.is_some() {
        assert_eq!(items.len(), 1, "{step}");
    }
}

#[test]
fn js_field_class_call_edge_cache_matches_cold_after_edits() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |files: &[(&str, &str)]| {
        for &(path, source) in files {
            std::fs::write(root.path().join(path), source).unwrap();
        }
    };
    let load = || Arc::new(load_repo(root.path()).unwrap());
    let cached =
        |repo: &LoadedRepo| Arc::new(NavigationIndex::build_cached_under(repo, cache.path()));

    write(INITIAL);
    let repo = load();
    let mut previous = cached(&repo);
    check_exact(
        &query(&repo, Arc::clone(&previous)),
        Some(INITIAL_TARGET),
        "initial",
    );
    assert_eq!(previous.call_edges_loaded_from_cache(), Some(false));

    for edit in EDITS {
        let name = edit.name;
        write(edit.files);
        let repo = load();
        let cold = query(&repo, Arc::new(NavigationIndex::build(&repo)));
        check_exact(&cold, edit.target, name);

        let changed = edit.files.iter().map(|(path, _)| (*path).into()).collect();
        let partial = NavigationIndex::build_incremental_from_previous(&previous, &repo, &changed);
        assert_eq!(query(&repo, Arc::new(partial)), cold, "{name}: partial");

        let refreshed = cached(&repo);
        assert_eq!(
            query(&repo, Arc::clone(&refreshed)),
            cold,
            "{name}: refreshed"
        );
        assert_eq!(
            refreshed.call_edges_loaded_from_cache(),
            Some(false),
            "{name}"
        );

        let warm = cached(&repo);
        assert_eq!(query(&repo, Arc::clone(&warm)), cold, "{name}: warm");
        assert_eq!(warm.cpg_loaded_from_cache(), Some(true), "{name}");
        assert_eq!(warm.call_edges_loaded_from_cache(), Some(true), "{name}");
        previous = warm;
    }
}

#[test]
fn js_field_class_cached_reexport_refuses_new_competitor() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for &(path, source) in INITIAL {
        std::fs::write(root.path().join(path), source).unwrap();
    }
    let load = || Arc::new(load_repo(root.path()).unwrap());
    let cached =
        |repo: &LoadedRepo| Arc::new(NavigationIndex::build_cached_under(repo, cache.path()));

    let initial = load();
    check_exact(
        &query(&initial, cached(&initial)),
        Some(INITIAL_TARGET),
        "initial",
    );
    let warm = cached(&initial);
    check_exact(
        &query(&initial, Arc::clone(&warm)),
        Some(INITIAL_TARGET),
        "warm",
    );
    assert_eq!(warm.cpg_loaded_from_cache(), Some(true));
    assert_eq!(warm.call_edges_loaded_from_cache(), Some(true));

    std::fs::write(root.path().join("provider.json"), "{}").unwrap();
    let repo = load();
    assert_eq!(repo.file_hashes, initial.file_hashes);
    assert_eq!(repo.manifest_hashes, initial.manifest_hashes);
    assert!(!warm
        .cpg()
        .call_graph
        .js_module_routes_current(&repo.files, repo.scope_graph_inputs.as_ref()));
    let cold = query(&repo, Arc::new(NavigationIndex::build(&repo)));
    check_exact(&cold, None, "competing relative re-export");
    let rebuilt = cached(&repo);
    assert_eq!(rebuilt.cpg_loaded_from_cache(), Some(false));
    assert_eq!(query(&repo, Arc::clone(&rebuilt)), cold);
    assert_eq!(rebuilt.call_edges_loaded_from_cache(), Some(false));
}
