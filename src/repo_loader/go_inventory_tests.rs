//! The loader's losses for the Go import index (#1088 PR 1b, review round 2): which records
//! are losses, that only the full load carries them, and that they take no part in the
//! cache topology (navigation and MCP freshness are main's).

use super::*;
use crate::repo_loader::{load_repo, scope_graph_build_inputs, SkipReason, SkippedFile};

fn skip(path: &str, reason: SkipReason) -> SkippedFile {
    SkippedFile {
        path: path.into(),
        reason,
    }
}

#[test]
fn a_loss_is_a_refusal_that_could_hide_go_input() {
    let skipped = [
        skip("alias.go", SkipReason::Symlink),
        skip("go.work", SkipReason::Symlink),
        skip("Cargo.toml", SkipReason::Unreadable),
        skip("lib/x.go", SkipReason::TooLarge { bytes: 9 }),
        skip("lib/Y.GO", SkipReason::NotUtf8),
        skip("sub/go.work", SkipReason::TooLarge { bytes: 9 }),
        skip("sub/GO.MOD", SkipReason::ParseFailed),
        skip("lib/odd", SkipReason::Unreadable),
        skip("locked/", SkipReason::Unreadable),
        skip(".", SkipReason::Unreadable),
        skip("lib/broken.go", SkipReason::ParseFailed),
        skip("x/\u{fffd}.go", SkipReason::UnrepresentablePath),
        skip("node_modules/", SkipReason::Ignored),
        // The index drops these by its module boundaries, not the loader by the name alone.
        skip(".git/", SkipReason::Ignored),
        skip("vendor/", SkipReason::Ignored),
        skip("_tools/link", SkipReason::Symlink),
        // Not losses: a regular file of known type whose name is no Go input, a fully read
        // file of no supported language (or a manifest read into the snapshot), and the
        // places only an import path without a class names.
        skip("assets/logo.png", SkipReason::NotUtf8),
        skip("big.bin", SkipReason::TooLarge { bytes: 9 }),
        skip("x/broken.py", SkipReason::ParseFailed),
        skip("go.sum.bak", SkipReason::TooLarge { bytes: 9 }),
        skip("README.md", SkipReason::Unsupported),
        skip("go.mod", SkipReason::Unsupported),
        skip(".github/", SkipReason::Hidden),
        skip("lib/testdata/t.go", SkipReason::GoTestdata),
    ];
    let got = losses(&skipped);
    let expected: BTreeMap<String, String> = [
        ("alias.go", "symlink"),
        ("go.work", "symlink"),
        ("Cargo.toml", "unreadable"),
        ("lib/x.go", "too_large"),
        ("lib/Y.GO", "not_utf8"),
        ("sub/go.work", "too_large"),
        ("sub/GO.MOD", "parse_failed"),
        ("lib/odd", "unreadable"),
        ("locked/", "unreadable"),
        (".", "unreadable"),
        ("lib/broken.go", "parse_failed"),
        ("x/\u{fffd}.go", "unrepresentable_path"),
        ("node_modules/", "ignored"),
        (".git/", "ignored"),
        ("vendor/", "ignored"),
        ("_tools/link", "symlink"),
    ]
    .into_iter()
    .map(|(p, r)| (p.to_string(), r.to_string()))
    .collect();
    assert_eq!(got, expected);
}

#[cfg(unix)]
#[test]
fn only_the_full_load_carries_its_losses_and_the_topology_ignores_them() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let write = |rel: &str, text: &[u8]| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("go.mod", b"module example.test/l\n");
    write("lib/lib.go", b"package lib\n\nfunc F() {}\n");
    let clean = load_repo(root).unwrap();
    let inputs = clean.scope_graph_inputs.as_ref().unwrap();
    let record = inputs.go_inventory.as_ref().unwrap();
    assert!(record.losses().is_empty() && record.lossy_paths().is_empty());
    assert!(record.is_of(&clean.files));

    write("assets/logo.png", b"\x89PNG\xff\x00");
    std::os::unix::fs::symlink("lib", root.join("link")).unwrap();
    let lossy = load_repo(root).unwrap();
    let lossy_inputs = lossy.scope_graph_inputs.as_ref().unwrap();
    let lossy_record = lossy_inputs.go_inventory.as_ref().unwrap();
    assert_eq!(
        lossy_record
            .losses()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        // The image is a regular file of known type with no Go name: no loss.
        vec![("link".to_string(), "symlink".to_string())]
    );
    // No cache-topology entry: the facts feed nothing yet (slice 1c owns their freshness).
    assert_eq!(lossy.manifest_hashes, clean.manifest_hashes);
    assert!(!lossy.manifest_hashes.keys().any(|k| k.starts_with("go-")));
    // Each load's record knows its own files only.
    assert!(lossy_record.is_of(&lossy.files));
    assert!(!lossy_record.is_of(&clean.files) && !record.is_of(&lossy.files));
    // Inputs built for any other caller (review), or read back from disk, carry none.
    assert!(scope_graph_build_inputs(root, &lossy.files)
        .go_inventory
        .is_none());
    let stored = serde_json::to_string(lossy_inputs).unwrap();
    let back: crate::call_graph::ScopeGraphBuildInputs = serde_json::from_str(&stored).unwrap();
    assert!(back.go_inventory.is_none());
}
