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
        // Not losses: a regular file of known type whose name is no Go input, a fully read
        // file of no supported language (or a manifest read into the snapshot), and trees Go
        // never builds or the model leaves out.
        skip("assets/logo.png", SkipReason::NotUtf8),
        skip("big.bin", SkipReason::TooLarge { bytes: 9 }),
        skip("x/broken.py", SkipReason::ParseFailed),
        skip("go.sum.bak", SkipReason::TooLarge { bytes: 9 }),
        skip("README.md", SkipReason::Unsupported),
        skip("go.mod", SkipReason::Unsupported),
        skip(".git/", SkipReason::Ignored),
        skip("vendor/", SkipReason::Ignored),
        skip(".github/", SkipReason::Hidden),
        skip("lib/testdata/t.go", SkipReason::GoTestdata),
        skip("_tools/link", SkipReason::Symlink),
        skip("lib/.cache/x.go", SkipReason::Unreadable),
        skip("a/vendor/b/c.go", SkipReason::TooLarge { bytes: 9 }),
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
    assert_eq!(inputs.go_inventory_losses, Some(BTreeMap::new()));

    write("assets/logo.png", b"\x89PNG\xff\x00");
    std::os::unix::fs::symlink("lib", root.join("link")).unwrap();
    let lossy = load_repo(root).unwrap();
    let losses = lossy
        .scope_graph_inputs
        .as_ref()
        .unwrap()
        .go_inventory_losses
        .clone()
        .unwrap();
    assert_eq!(
        losses.into_iter().collect::<Vec<_>>(),
        // The image is a regular file of known type with no Go name: no loss.
        vec![("link".to_string(), "symlink".to_string())]
    );
    // No cache-topology entry: the facts feed nothing yet (slice 1c owns their freshness).
    assert_eq!(lossy.manifest_hashes, clean.manifest_hashes);
    assert!(!lossy.manifest_hashes.keys().any(|k| k.starts_with("go-")));
    // Inputs built for any other caller (review) carry none.
    assert_eq!(
        scope_graph_build_inputs(root, &lossy.files).go_inventory_losses,
        None
    );
}
