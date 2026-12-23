//! The loader's losses for the Go import index (#1088): which records are losses and what
//! each can hide, that only the full load carries them, and that their identity is part of
//! the cache topology.

use super::*;
use crate::repo_loader::{load_repo, scope_graph_build_inputs, SkipReason, SkippedFile};

/// The topology entry a probe of `repo` recomputes from the disk.
fn now(repo: &LoadedRepo) -> BTreeMap<String, String> {
    let probe = GoInventoryProbe::of(repo);
    let current = probe.and_then(|probe| probe.identity());
    let entry = |hash| ("go-inventory:aggregate".to_string(), hash);
    current.map(entry).into_iter().collect()
}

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
        skip("lib/x_test.go", SkipReason::TooLarge { bytes: 9 }),
        skip("sub/go.work", SkipReason::TooLarge { bytes: 9 }),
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
        // Neither the loader nor Go reads another spelling of its names.
        skip("lib/Y.GO", SkipReason::NotUtf8),
        skip("sub/GO.MOD", SkipReason::TooLarge { bytes: 9 }),
        skip("assets/logo.png", SkipReason::NotUtf8),
        skip("big.bin", SkipReason::TooLarge { bytes: 9 }),
        skip("x/broken.py", SkipReason::ParseFailed),
        skip("go.sum.bak", SkipReason::TooLarge { bytes: 9 }),
        skip("README.md", SkipReason::Unsupported),
        skip("go.mod", SkipReason::Unsupported),
        skip(".github/", SkipReason::Hidden),
        skip("lib/testdata/t.go", SkipReason::GoTestdata),
    ];
    // A root that does not exist: every entry's type is unknown unless the reason tells it.
    let root = std::path::Path::new("/no/such/root");
    let got: Vec<(String, &str, bool, Option<bool>, bool)> = classify(root, &skipped)
        .into_iter()
        .map(|(p, l)| (p, l.reason, l.hides.tree, l.hides.file, l.hides.manifest))
        .collect();
    let expected: Vec<(String, &str, bool, Option<bool>, bool)> = [
        (".", "unreadable", true, None, false),
        (".git/", "ignored", true, None, false),
        ("Cargo.toml", "unreadable", true, None, false),
        ("_tools/link", "symlink", true, None, false),
        ("alias.go", "symlink", true, Some(false), false),
        ("go.work", "symlink", true, None, true),
        ("lib/broken.go", "parse_failed", false, Some(false), false),
        ("lib/odd", "unreadable", true, None, false),
        ("lib/x.go", "too_large", false, Some(false), false),
        ("lib/x_test.go", "too_large", false, Some(true), false),
        ("locked/", "unreadable", true, None, false),
        ("node_modules/", "ignored", true, None, false),
        ("sub/go.work", "too_large", false, None, true),
        ("vendor/", "ignored", true, None, false),
        ("x/\u{fffd}.go", "unrepresentable_path", false, None, true),
    ]
    .into_iter()
    .map(|(p, r, t, f, m)| (p.to_string(), r, t, f, m))
    .collect();
    assert_eq!(got, expected);
}

#[cfg(unix)]
#[test]
fn only_the_full_load_carries_its_losses_and_the_topology_names_them() {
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
        lossy_record.losses().keys().collect::<Vec<_>>(),
        // The image is a regular file of known type with no Go name: no loss.
        ["link"]
    );
    let added: Vec<&String> = lossy
        .manifest_hashes
        .keys()
        .filter(|k| !clean.manifest_hashes.contains_key(*k))
        .collect();
    assert_eq!(added, ["go-inventory:aggregate"]);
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

// ---- PR 1c: the facts feed output, so their inputs are part of the cache identity. ----

/// The edges of `lib.F` in `app/app.go` of a navigation index: its call graph's resolution
/// and its resolved call-edge index (the sidecar).
fn index_edges(index: &crate::navigation::NavigationIndex) -> Vec<String> {
    let cg = index.call_graph();
    let mut edges = Vec::new();
    for site in cg.calls.values().flatten() {
        if site.caller.file == "app/app.go" && site.callee_name == "F" {
            for r in cg.resolve_call_site_full(site).resolved {
                let indexed = index.direct_callers(r.target).len();
                edges.push(format!("{} {:?} {indexed}", r.target.file, r.confidence));
            }
        }
    }
    edges
}

/// Cold and warm edges after each step of `steps` over one cache directory; warm must equal
/// cold, and the second warm run (a cache hit) too.
fn assert_cached_steps(root: &std::path::Path, steps: &[(&dyn Fn(), &[&str])]) {
    use crate::navigation::NavigationIndex;
    let cache = tempfile::tempdir().unwrap();
    for (n, (step, expected)) in steps.iter().enumerate() {
        step();
        let repo = load_repo(root).unwrap();
        let cold = index_edges(&NavigationIndex::build(&repo));
        assert_eq!(&cold, expected, "step {n}, cold");
        for run in ["warm", "hit"] {
            let warm = index_edges(&NavigationIndex::build_cached_at(&repo, cache.path()));
            assert_eq!(warm, cold, "step {n}, {run}");
        }
    }
}

fn go_repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let base = [
        ("go.mod", "module example.test/m\n\ngo 1.22\n"),
        ("lib/x.go", "package lib\n\nfunc F() {}\n"),
        (
            "app/app.go",
            "package app\n\nimport \"example.test/m/lib\"\n\nfunc A() {\n\tlib.F()\n}\n",
        ),
    ];
    for (rel, text) in base.iter().chain(files) {
        put(temp.path(), rel, text);
    }
    temp
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const EXACT: &[&str] = &["lib/x.go Exact 1"];
const NAMEONLY: &[&str] = &["lib/x.go NameOnly 1"];
const LIB: &str = "package lib\n\nfunc F() {}\n";

#[test]
fn a_lost_file_that_appears_and_disappears_moves_the_cached_edges() {
    let temp = go_repo(&[]);
    let root = temp.path();
    assert_cached_steps(
        root,
        &[
            (&|| (), EXACT),
            (
                &|| std::fs::write(root.join("lib/bin.go"), b"package lib\n\xff").unwrap(),
                NAMEONLY,
            ),
            (
                &|| std::fs::remove_file(root.join("lib/bin.go")).unwrap(),
                EXACT,
            ),
        ],
    );
}

#[test]
fn a_new_go_file_below_a_directory_skipped_by_name_moves_the_cached_edges() {
    // The import names `build/lib`; the decoy `lib/` is today's edge.
    let temp = go_repo(&[("build/README", "text\n")]);
    let root = temp.path();
    put(
        root,
        "app/app.go",
        "package app\n\nimport \"example.test/m/build/lib\"\n\nfunc A() {\n\tlib.F()\n}\n",
    );
    assert_cached_steps(
        root,
        &[
            (&|| (), &[]),
            (&|| put(root, "build/lib/x.go", LIB), NAMEONLY),
            (
                &|| std::fs::remove_dir_all(root.join("build/lib")).unwrap(),
                &[],
            ),
        ],
    );
}

#[cfg(unix)]
#[test]
fn a_link_that_changes_its_target_type_moves_the_cached_edges() {
    let temp = go_repo(&[("other/dir/text", "text\n"), ("other/file", "text\n")]);
    let root = temp.path();
    let relink = |target: &str| {
        let at = root.join("lib/l.go");
        let _ = std::fs::remove_file(&at);
        std::os::unix::fs::symlink(root.join(target), at).unwrap();
    };
    assert_cached_steps(
        root,
        &[
            (&|| relink("other/dir"), EXACT),
            (&|| relink("other/file"), NAMEONLY),
            (&|| relink("other/dir"), EXACT),
        ],
    );
}

#[test]
fn an_edited_go_mod_moves_the_cached_edges() {
    let temp = go_repo(&[]);
    let root = temp.path();
    assert_cached_steps(
        root,
        &[
            (&|| (), EXACT),
            (&|| put(root, "go.mod", "module example.test/n\n"), &[]),
            (&|| put(root, "go.mod", "module example.test/m\n"), EXACT),
            // A boundary above the package changes its import path.
            (&|| put(root, "lib/go.mod", "module example.test/z\n"), &[]),
        ],
    );
}

#[test]
fn the_inventory_entry_is_absent_without_go_files_and_without_losses() {
    let entry = |temp: &tempfile::TempDir| {
        let repo = load_repo(temp.path()).unwrap();
        assert_eq!(
            now(&repo),
            repo.manifest_hashes
                .iter()
                .filter(|(k, _)| k.starts_with("go-inventory:"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<BTreeMap<_, _>>()
        );
        // Never in the scope inputs, whose hashes the freshness probe rebuilds without it.
        let inputs = repo.scope_graph_inputs.unwrap();
        assert!(!inputs.manifest_hashes.keys().any(|k| k.starts_with("go-")));
        repo.manifest_hashes
            .keys()
            .any(|k| k.starts_with("go-inventory:"))
    };
    let clean = go_repo(&[]);
    assert!(!entry(&clean));
    let python = tempfile::tempdir().unwrap();
    put(python.path(), "a.py", "def f(): pass\n");
    std::fs::write(python.path().join("big.go"), b"package a\n\xff").unwrap();
    std::fs::create_dir_all(python.path().join("build/x")).unwrap();
    assert!(!entry(&python), "no Go file was parsed");
    std::fs::write(clean.path().join("lib/bin.go"), b"package lib\n\xff").unwrap();
    assert!(entry(&clean));
}

thread_local! {
    /// Directories `skipped_tree` read on this thread.
    pub(super) static TREE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn a_probe_reads_a_skipped_build_tree_again_only_when_it_changed() {
    let temp = go_repo(&[
        ("build/a/b/text", "text\n"),
        ("build/fork/go.mod", "module example.test/f\n"),
        ("elsewhere/dir/text", "text\n"),
        ("elsewhere/x.go", "package x\n"),
    ]);
    let root = temp.path();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("target.go"), root.join("build/link.go")).unwrap();
    type Step<'a> = (&'a str, &'a dyn Fn(), bool);
    let steps: [Step; 7] = [
        (
            "an object file",
            &|| put(root, "build/a/b/o.o", "x\n"),
            false,
        ),
        ("a Go file", &|| put(root, "build/a/b/x.go", LIB), true),
        ("a new directory", &|| put(root, "build/n/x.go", LIB), true),
        (
            "a go.mod below",
            &|| put(root, "build/fork/go.mod", "module example.test/other\n"),
            true,
        ),
        // The link itself does not change.
        (
            "the target of a link appears",
            &|| std::fs::create_dir(root.join("target.go")).unwrap(),
            cfg!(unix),
        ),
        (
            "the target of a link changes its type",
            &|| {
                std::fs::remove_dir(root.join("target.go")).unwrap();
                std::fs::copy(root.join("elsewhere/x.go"), root.join("target.go")).unwrap();
            },
            cfg!(unix),
        ),
        (
            "all of it goes",
            &|| std::fs::remove_dir_all(root.join("build")).unwrap(),
            true,
        ),
    ];
    for (name, change, moves) in steps {
        let repo = load_repo(root).unwrap();
        let probe = GoInventoryProbe::of(&repo).unwrap();
        assert!(probe.is_current(), "before {name}");
        let before = TREE_READS.with(|reads| reads.get());
        assert!(probe.is_current());
        let reads = TREE_READS.with(|reads| reads.get()) - before;
        assert_eq!(reads, 0, "an unchanged tree is not read again");
        change();
        assert_eq!(probe.is_current(), !moves, "{name}");
        assert_eq!(
            probe.identity(),
            load_repo(root)
                .unwrap()
                .manifest_hashes
                .get(IDENTITY_KEY)
                .cloned(),
            "{name}"
        );
    }
}

/// The losses of `root`'s skipped `build` as `(path, tree, file, manifest, module)`.
fn build_losses(root: &std::path::Path) -> Vec<(String, bool, Option<bool>, bool, Option<String>)> {
    classify(root, &[skip("build/", SkipReason::Ignored)])
        .into_iter()
        .map(|(path, loss)| {
            assert_eq!(loss.reason, "ignored");
            let GoHides {
                tree,
                file,
                manifest,
                module,
            } = loss.hides;
            (path, tree, file, manifest, module)
        })
        .collect()
}

#[test]
fn a_skipped_build_directory_is_read_for_the_names_of_go_input() {
    let temp = go_repo(&[
        ("build/a.go", LIB),
        ("build/b.go", LIB),
        ("build/a_test.go", LIB),
        ("build/_x.go", LIB),
        ("build/notes.txt", "text\n"),
        ("build/fork/go.mod", "module example.test/f\n"),
        ("build/odd/go.mod", "go 1.22\n"),
        ("build/node_modules/p/p.go", LIB),
        ("build/testdata/t.go", LIB),
        ("build/.cache/c.go", LIB),
    ]);
    let row = |path: &str, tree, file, manifest, module: Option<&str>| {
        (
            path.to_string(),
            tree,
            file,
            manifest,
            module.map(String::from),
        )
    };
    assert_eq!(
        build_losses(temp.path()),
        [
            // One name of each kind stands for its directory; `_x.go` is no Go input.
            row("build/a.go", false, Some(false), false, None),
            row("build/a_test.go", false, Some(true), false, None),
            row(
                "build/fork/go.mod",
                false,
                None,
                false,
                Some("example.test/f")
            ),
            // The loader skips this name anywhere.
            row("build/node_modules/", true, None, false, None),
            row("build/odd/go.mod", false, None, true, None),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_listed_is_a_loss_the_probe_agrees_with() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &std::path::Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    // `lib/sub` and `build/sub` may hold the package the import names.
    for (closed, loss) in [("lib/sub", "lib/sub/"), ("build/sub", "build/sub/")] {
        let app = format!(
            "package app\n\nimport \"example.test/m/{closed}\"\n\nfunc A() {{\n\tsub.F()\n}}\n"
        );
        let temp = go_repo(&[("app/app.go", &app), (&format!("{closed}/s.txt"), "x\n")]);
        let closed = temp.path().join(closed);
        mode(&closed, 0o000);
        if std::fs::read_dir(&closed).is_ok() {
            return; // running as root: every directory lists
        }
        let repo = load_repo(temp.path()).unwrap();
        let current = now(&repo);
        mode(&closed, 0o755);
        let record = repo.scope_graph_inputs.as_ref().unwrap();
        let losses = record.go_inventory.as_ref().unwrap().losses();
        assert_eq!(losses.keys().collect::<Vec<_>>(), [loss]);
        assert!(losses[loss].hides.tree);
        let key = "go-inventory:aggregate";
        assert_eq!(current.get(key), repo.manifest_hashes.get(key));
        assert!(current.contains_key(key));
        // A listing that hides nothing gives another identity.
        let open = load_repo(temp.path()).unwrap();
        assert!(!open.manifest_hashes.contains_key(key));
    }
}

#[test]
fn a_hidden_directory_holds_no_loss_for_the_load_or_the_probe() {
    let temp = go_repo(&[(".cache/readme.txt", "x\n")]);
    let big = vec![b' '; 2 * 1024 * 1024 + 1];
    std::fs::write(temp.path().join(".cache/big.go"), &big).unwrap();
    let repo = load_repo(temp.path()).unwrap();
    assert!(now(&repo).is_empty());
    assert!(!repo
        .manifest_hashes
        .keys()
        .any(|k| k.starts_with("go-inventory:")));
    // The same file where Go would read it is a loss for both.
    std::fs::write(temp.path().join("lib/big.go"), &big).unwrap();
    let repo = load_repo(temp.path()).unwrap();
    let current = now(&repo);
    let key = "go-inventory:aggregate";
    assert!(current.contains_key(key));
    assert_eq!(current.get(key), repo.manifest_hashes.get(key));
}

#[cfg(unix)]
#[test]
fn the_probe_sees_a_link_the_load_recorded_and_its_removal() {
    let temp = go_repo(&[("other/file", "x\n")]);
    let link = temp.path().join("lib/l.go");
    std::os::unix::fs::symlink(temp.path().join("other/file"), &link).unwrap();
    let repo = load_repo(temp.path()).unwrap();
    let key = "go-inventory:aggregate";
    let current = now(&repo);
    assert!(current.contains_key(key));
    assert_eq!(current.get(key), repo.manifest_hashes.get(key));
    std::fs::remove_file(&link).unwrap();
    assert!(now(&repo).is_empty());
}
