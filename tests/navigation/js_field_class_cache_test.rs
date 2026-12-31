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
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for &(path, source) in INITIAL {
        std::fs::write(root.path().join(path), source).unwrap();
    }
    let load = || Arc::new(load_repo(root.path()).unwrap());
    let cached =
        |repo: &LoadedRepo| Arc::new(NavigationIndex::build_cached_under(repo, cache.path()));

    let repo = load();
    check_exact(
        &query(&repo, cached(&repo)),
        Some(INITIAL_TARGET),
        "initial",
    );

    std::fs::write(root.path().join("provider.json"), "{}").unwrap();
    let repo = load();
    let cold = query(&repo, Arc::new(NavigationIndex::build(&repo)));
    check_exact(&cold, None, "competing relative re-export");
    let rebuilt = cached(&repo);
    assert_eq!(rebuilt.cpg_loaded_from_cache(), Some(false));
    assert_eq!(query(&repo, rebuilt), cold);
}

#[test]
fn js_field_class_declarations_invalidate_stored_edges() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");

    for (ext, declaration) in [("js", "d.ts"), ("mjs", "d.mts"), ("cjs", "d.cts")] {
        for via_barrel in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let cache = tempfile::tempdir().unwrap();
            let write =
                |path: &str, text: &str| std::fs::write(root.path().join(path), text).unwrap();
            let provider = format!("value.{ext}");
            let import = format!("./{provider}");
            let spec = if via_barrel {
                write("barrel.ts", &format!("export {{ Value }} from '{import}';"));
                "./barrel"
            } else {
                &import
            };
            write(CALLER, &format!("import type {{ Value }} from '{spec}';\nexport class Caller {{\n  constructor(private f: Value) {{}}\n  invoke() {{ return this.f.m(); }}\n}}"));
            write(&provider, "export class Value { m() { return 1; } }");
            write("real.ts", "export class Real { m() { return 2; } }");

            let shadow = format!("value.{declaration}");
            let initial = load_repo(root.path()).unwrap();
            for (step, present) in [("initial", false), ("added", true), ("removed", false)] {
                if present {
                    write(&shadow, "export { Real as Value } from './real';");
                } else if step == "removed" {
                    std::fs::remove_file(root.path().join(&shadow)).unwrap();
                }
                let repo = Arc::new(load_repo(root.path()).unwrap());
                if ext != "js" {
                    assert_eq!(repo.file_hashes, initial.file_hashes);
                    assert_eq!(repo.manifest_hashes, initial.manifest_hashes);
                }
                let index = NavigationIndex::build(&repo);
                let from = if via_barrel { "barrel.ts" } else { CALLER };
                assert!(
                    matches!(index.cpg().call_graph.js_module_route(from, &import),
                    Some(prism::resolution::js_ts::routes::JsModuleRoute::File { file, .. }) if file == &provider)
                );
                let cold = query(&repo, Arc::new(index));
                check_exact(&cold, (!present).then_some((provider.as_str(), 1)), step);

                let cached = || NavigationIndex::build_cached_under(&repo, cache.path());
                let rebuilt = cached();
                assert_eq!(
                    rebuilt.cpg_loaded_from_cache(),
                    Some(false),
                    "{step}: {ext}"
                );
                assert_eq!(query(&repo, Arc::new(rebuilt)), cold, "{step}: rebuilt");
                let warm = Arc::new(cached());
                assert_eq!(query(&repo, Arc::clone(&warm)), cold, "{step}: warm");
                assert_eq!(warm.cpg_loaded_from_cache(), Some(true), "{step}: {ext}");
                assert_eq!(
                    warm.call_edges_loaded_from_cache(),
                    Some(true),
                    "{step}: {ext}"
                );
            }
        }
    }
}
