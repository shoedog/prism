//! Row `sk1` of 6d.6 (#1088 PR 1b): adding or removing a `.go` file the loader skips (here
//! one over the size limit) leaves every loaded hash the same and changes the cache key,
//! so the CPG cache misses; the freshness twin sees the change before a reload.

use super::*;
use crate::cpg_cache::{
    compute_topology_key, load_cache_with_topology, save_cache_with_topology, CacheResult,
};
use crate::repo_loader::{load_repo, LoadedRepo, SkipReason, SkippedFile};
use std::path::Path;

fn sk1() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_import_identity/m1e/sk1");
    for rel in ["go.mod", "app/app.go", "lib/doc.go", "lib/f_std.go"] {
        let to = temp.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from.join(rel), to).unwrap();
    }
    temp
}

fn add_big(root: &Path) {
    crate::resolution::go::import_identity::tests::write_big_sk1_file(root);
}

fn save(repo: &LoadedRepo, cache: &Path) {
    let ctx = crate::cpg::CpgContext::build_with_scope_graph_inputs(
        &repo.files,
        None,
        repo.scope_graph_inputs.as_ref(),
    );
    let key = compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
    save_cache_with_topology(&ctx.cpg, &repo.file_hashes, &key, false, cache).unwrap();
}

fn lookup(repo: &LoadedRepo, cache: &Path) -> CacheResult {
    let key = compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
    load_cache_with_topology(&repo.file_hashes, &key, false, cache)
}

#[test]
fn sk1_a_skipped_go_file_changes_the_key_and_misses_the_cache() {
    let temp = sk1();
    let root = temp.path();
    let cache = tempfile::tempdir().unwrap();
    let without = load_repo(root).unwrap();
    assert!(
        !without.manifest_hashes.contains_key(KEY),
        "no skipped .go file, no entry"
    );
    save(&without, cache.path());
    assert!(matches!(
        lookup(&without, cache.path()),
        CacheResult::Hit(_)
    ));

    add_big(root);
    let with = load_repo(root).unwrap();
    assert_eq!(
        with.file_hashes, without.file_hashes,
        "loaded hashes identical"
    );
    assert!(with.manifest_hashes.contains_key(KEY));
    assert_ne!(
        compute_topology_key(&with.file_hashes, &with.manifest_hashes),
        compute_topology_key(&without.file_hashes, &without.manifest_hashes)
    );
    assert!(matches!(lookup(&with, cache.path()), CacheResult::Miss));
    save(&with, cache.path());

    std::fs::remove_file(root.join("lib/zz_big.go")).unwrap();
    let again = load_repo(root).unwrap();
    assert_eq!(again.manifest_hashes, without.manifest_hashes);
    assert!(matches!(lookup(&again, cache.path()), CacheResult::Miss));
}

#[test]
fn sk1_the_scope_inputs_carry_the_skipped_record_to_the_index() {
    let temp = sk1();
    add_big(temp.path());
    let repo = load_repo(temp.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().unwrap();
    assert_eq!(
        inputs
            .skipped_go_files
            .get("lib/zz_big.go")
            .map(String::as_str),
        Some("too_large")
    );
    // The scope inputs' own manifest hashes stay without the entry (the freshness probe
    // rebuilds them without it).
    assert!(!inputs.manifest_hashes.contains_key(KEY));
    let cg = crate::call_graph::CallGraph::build_with_scope_graph_inputs(&repo.files, Some(inputs));
    assert_eq!(
        cg.go_import_facts.index.dirs["lib"].skipped,
        vec!["zz_big.go".to_string()]
    );
}

#[test]
fn sk1_the_freshness_twin_recomputes_the_entry_from_disk() {
    let temp = sk1();
    let root = temp.path();
    let without = load_repo(root).unwrap();
    assert_eq!(
        current_go_inventory_identity(root, &without.skipped),
        BTreeMap::new()
    );
    add_big(root);
    let stale = current_go_inventory_identity(root, &without.skipped);
    assert!(
        stale.contains_key(KEY),
        "the new oversize file is seen from disk"
    );
    let with = load_repo(root).unwrap();
    let loaded: BTreeMap<String, String> = with
        .manifest_hashes
        .iter()
        .filter(|(k, _)| k.starts_with("go-inventory:"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    assert_eq!(stale, loaded, "the twin sees the new file before a reload");
    assert_eq!(current_go_inventory_identity(root, &with.skipped), loaded);
}

#[test]
fn only_the_six_reasons_of_go_files_count() {
    let skip = |path: &str, reason| SkippedFile {
        path: path.into(),
        reason,
    };
    let skipped = vec![
        skip("a/b.go", SkipReason::TooLarge { bytes: 9 }),
        skip("a/c.go", SkipReason::GoTestdata),
        skip("a/d.py", SkipReason::TooLarge { bytes: 9 }),
        skip("a/e.go", SkipReason::NotUtf8),
    ];
    let records = records(&skipped);
    assert_eq!(
        records.into_iter().collect::<Vec<_>>(),
        vec![
            ("a/b.go".to_string(), "too_large".to_string()),
            ("a/e.go".to_string(), "not_utf8".to_string()),
        ]
    );
    // The byte count is not part of the identity.
    let other = vec![
        skip("a/b.go", SkipReason::TooLarge { bytes: 10 }),
        skip("a/e.go", SkipReason::NotUtf8),
    ];
    assert_eq!(
        identity(Path::new("/nonexistent"), &skipped),
        identity(Path::new("/nonexistent"), &other)
    );
}

#[test]
fn every_skip_reason_of_a_go_file_has_its_own_name_and_the_ignored_ones_have_none() {
    let skip = |path: &str, reason| SkippedFile {
        path: path.into(),
        reason,
    };
    let skipped = vec![
        skip("a/unreadable.go", SkipReason::Unreadable),
        skip("a/link.go", SkipReason::Symlink),
        skip("a/broken.go", SkipReason::ParseFailed),
        skip("a/path.go", SkipReason::UnrepresentablePath),
        skip("a/unsupported.go", SkipReason::Unsupported),
        skip("a/ignored.go", SkipReason::Ignored),
        skip("a/hidden.go", SkipReason::Hidden),
    ];
    let named: Vec<(String, String)> = records(&skipped).into_iter().collect();
    assert_eq!(
        named,
        vec![
            ("a/broken.go".to_string(), "parse_failed".to_string()),
            ("a/link.go".to_string(), "symlink".to_string()),
            ("a/path.go".to_string(), "unrepresentable_path".to_string()),
            ("a/unreadable.go".to_string(), "unreadable".to_string()),
        ]
    );
    // Each reason is part of the identity: changing one changes the digest.
    let changed = vec![
        skip("a/unreadable.go", SkipReason::Unreadable),
        skip("a/link.go", SkipReason::Symlink),
        skip("a/broken.go", SkipReason::NotUtf8),
        skip("a/path.go", SkipReason::UnrepresentablePath),
    ];
    assert_ne!(
        identity(Path::new("/nonexistent"), &skipped),
        identity(Path::new("/nonexistent"), &changed)
    );
}

#[test]
fn the_freshness_twin_of_a_missing_root_names_nothing() {
    let gone = tempfile::tempdir().unwrap().path().join("not-there");
    assert_eq!(current_go_inventory_identity(&gone, &[]), BTreeMap::new());
}

#[cfg(unix)]
#[test]
fn the_freshness_walk_records_symlinked_go_files_and_enters_only_the_loaders_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let write = |rel: &str, text: &str| {
        let full = root.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    };
    write("a.go", "package a\n");
    write("README.md", "not go\n");
    write("sub/b.go", "package sub\n");
    write("sub/notes.txt", "x\n");
    write("vendor/dep/d.go", "package dep\n");
    std::os::unix::fs::symlink(root.join("a.go"), root.join("link.go")).unwrap();
    std::os::unix::fs::symlink(root.join("sub/b.go"), root.join("sub/link_b.go")).unwrap();
    // A symlink that is not a Go file may be a directory link and is recorded too; one inside
    // a skipped directory is not seen.
    std::os::unix::fs::symlink(root.join("README.md"), root.join("link.md")).unwrap();
    std::os::unix::fs::symlink(root.join("a.go"), root.join("vendor/link_v.go")).unwrap();

    let current = current_go_inventory_identity(root, &[]);
    let expected = digest(
        root,
        &BTreeMap::from([
            ("link.go".to_string(), "symlink".to_string()),
            ("link.md".to_string(), "symlink".to_string()),
            ("sub/link_b.go".to_string(), "symlink".to_string()),
        ]),
    );
    assert_eq!(current, expected);
    assert!(current.contains_key(KEY));
}

#[test]
fn unread_go_mods_directories_and_entries_are_records_and_other_files_are_not() {
    let skip = |path: &str, reason| SkippedFile {
        path: path.into(),
        reason,
    };
    let skipped = vec![
        skip("go.mod", SkipReason::Unreadable),
        skip("n/go.mod", SkipReason::Symlink),
        skip("m/go.mod", SkipReason::Unsupported),
        skip("locked/", SkipReason::Unreadable),
        skip("hidden/", SkipReason::Hidden),
        skip("notes.txt", SkipReason::Unreadable),
        skip("Cargo.toml", SkipReason::Symlink),
        skip("w/go.work", SkipReason::Unreadable),
        skip("a/big.go", SkipReason::TooLarge { bytes: 9 }),
        skip("a/link.go", SkipReason::Symlink),
        skip("a/bad.go", SkipReason::NotUtf8),
    ];
    assert_eq!(
        records(&skipped).into_iter().collect::<Vec<_>>(),
        vec![
            ("a/bad.go".to_string(), "not_utf8".to_string()),
            ("a/big.go".to_string(), "too_large".to_string()),
            ("a/link.go".to_string(), "symlink".to_string()),
            ("go.mod".to_string(), "unreadable".to_string()),
            ("locked/".to_string(), "unreadable".to_string()),
            ("n/go.mod".to_string(), "symlink".to_string()),
            // An entry whose type the loader could not read may be a directory.
            ("notes.txt".to_string(), "unreadable".to_string()),
        ]
    );
    // The probe stamps the `.go` records whose file can change in place, never a link.
    assert_eq!(
        go_inventory_stamped_paths(&skipped),
        vec!["a/bad.go".to_string(), "a/big.go".to_string()]
    );
}

#[test]
fn a_byte_dependent_skip_carries_its_current_content_into_the_identity() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::write(root.join("a/bad.go"), b"package a\n// \xff\n").unwrap();
    let skipped = vec![SkippedFile {
        path: "a/bad.go".into(),
        reason: SkipReason::NotUtf8,
    }];
    let loaded = identity(root, &skipped);
    assert!(loaded.contains_key(KEY));
    assert_eq!(current_go_inventory_identity(root, &skipped), loaded);
    // Still not UTF-8 but other bytes, then valid Go, then gone: each changes the entry.
    std::fs::write(root.join("a/bad.go"), b"package a\n// \xfe\n").unwrap();
    let other = current_go_inventory_identity(root, &skipped);
    assert_ne!(other, loaded);
    std::fs::write(root.join("a/bad.go"), "package a\n").unwrap();
    let valid = current_go_inventory_identity(root, &skipped);
    assert_ne!(valid, loaded);
    assert_ne!(valid, other);
    std::fs::remove_file(root.join("a/bad.go")).unwrap();
    let gone = current_go_inventory_identity(root, &skipped);
    assert_ne!(gone, valid);
    assert_ne!(gone, loaded);
}
