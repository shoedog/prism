//! The shared inventory: every skip record kept, and module lookups that fail closed.
use super::inventory::{Inventory, InventorySkip, ModuleLookup, Withheld};
use crate::repo_loader::{load_ast_sources, SkipReason};
use std::fs;
use std::path::Path;

fn write(root: &Path, path: &str, source: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}

fn skip(path: &str, reason: SkipReason, selected: bool) -> InventorySkip {
    InventorySkip {
        path: path.into(),
        reason,
        selected,
    }
}

fn skipped(path: &str, reason: SkipReason) -> ModuleLookup {
    ModuleLookup::Unavailable(Withheld::Skipped {
        path: path.into(),
        reason,
    })
}

fn is_python(path: &str) -> bool {
    path.ends_with(".py")
}

#[test]
fn the_inventory_keeps_every_skip_record_and_the_old_entry_does_not_change() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "pkg/mod.py", b"x = 1\n");
    write(root, ".hidden/z.py", b"pass\n");
    write(root, "node_modules/a.py", b"pass\n");
    write(root, "build/b.py", b"pass\n");
    write(root, "latin.py", b"x = '\xe9'\n");
    write(root, "broken.py", b"x = $\n");
    write(root, "README.md", b"# not a source\n");
    let big = vec![b'#'; 2 * 1024 * 1024 + 1];
    write(root, "big.py", &big);

    let inventory = Inventory::load(root).unwrap();
    assert_eq!(inventory.files().keys().collect::<Vec<_>>(), ["pkg/mod.py"]);
    assert_eq!(
        inventory.skipped(),
        [
            skip(".hidden/", SkipReason::Hidden, false),
            skip("big.py", SkipReason::TooLarge { bytes: 2097153 }, true),
            skip("broken.py", SkipReason::ParseFailed, true),
            skip("build/", SkipReason::Ignored, false),
            skip("latin.py", SkipReason::NotUtf8, true),
            skip("node_modules/", SkipReason::Ignored, false),
        ]
    );

    let (files, old) = load_ast_sources(root, &is_python, &[], |p| p.error_rate()).unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["pkg/mod.py"]);
    let mut old: Vec<_> = old.into_iter().map(|s| s.path).collect();
    old.sort();
    assert_eq!(
        old,
        ["big.py", "broken.py", "latin.py"],
        "no unselected record"
    );
}

#[cfg(unix)]
#[test]
fn an_unselected_symlink_is_kept_and_withholds_the_module_it_could_be() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "real/fastapi/__init__.py", b"pass\n");
    std::os::unix::fs::symlink(root.join("real/fastapi"), root.join("fastapi")).unwrap();
    let inventory = Inventory::load(root).unwrap();
    assert!(inventory
        .skipped()
        .contains(&skip("fastapi", SkipReason::Symlink, false)));
    assert_eq!(
        inventory.resolve("fastapi.routing", 0, "app.py"),
        skipped("fastapi", SkipReason::Symlink)
    );
    let (_, old) = load_ast_sources(root, &is_python, &[], |p| p.error_rate()).unwrap();
    assert!(old.is_empty(), "load_ast_sources still drops it");
}

#[cfg(unix)]
#[test]
fn an_unreadable_fastapi_directory_withholds_instead_of_certifying_absence() {
    use std::os::unix::fs::PermissionsExt;

    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "app.py", b"from fastapi import APIRouter\n");
    write(root, "fastapi/__init__.py", b"pass\n");
    let locked = root.join("fastapi");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let refused = fs::read_dir(&locked).is_err();
    let inventory = Inventory::load(root);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    if !refused {
        eprintln!("permission refusal requires a user subject to fixture mode bits");
        return;
    }
    let inventory = inventory.unwrap();
    assert!(inventory
        .skipped()
        .contains(&skip("fastapi/", SkipReason::Unreadable, false)));
    let unavailable = skipped("fastapi/", SkipReason::Unreadable);
    assert_eq!(inventory.resolve("fastapi", 0, "app.py"), unavailable);
    assert_eq!(
        inventory.resolve("fastapi.routing", 0, "app.py"),
        unavailable
    );
    assert_eq!(
        inventory.resolve("starlette", 0, "app.py"),
        ModuleLookup::Absent
    );
}

#[test]
fn an_oversized_fastapi_module_is_unavailable_not_absent() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "app.py", b"import fastapi\n");
    write(root, "fastapi.py", &vec![b'#'; 2 * 1024 * 1024 + 1]);
    write(root, "pkg/__init__.py", b"pass\n");
    write(root, "pkg/broken.py", b"x = $\n");
    write(root, "pkg/latin.py", b"x = '\xe9'\n");
    let inventory = Inventory::load(root).unwrap();
    let too_large = SkipReason::TooLarge { bytes: 2097153 };
    assert_eq!(
        inventory.resolve("fastapi", 0, "app.py"),
        skipped("fastapi.py", too_large)
    );
    assert_eq!(
        inventory.resolve("broken", 1, "pkg/app.py"),
        skipped("pkg/broken.py", SkipReason::ParseFailed)
    );
    assert_eq!(
        inventory.resolve("pkg.latin", 0, "app.py"),
        skipped("pkg/latin.py", SkipReason::NotUtf8)
    );
    assert_eq!(
        inventory.resolve("pydantic", 0, "app.py"),
        ModuleLookup::Absent
    );
}

#[test]
fn ignored_directories_withhold_and_hidden_directories_are_no_candidates() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "vendor/lib/__init__.py", b"pass\n");
    write(root, ".venv/fastapi/__init__.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    assert_eq!(
        inventory.resolve("vendor.lib", 0, "app.py"),
        skipped("vendor/", SkipReason::Ignored)
    );
    assert_eq!(
        inventory.resolve("fastapi", 0, "app.py"),
        ModuleLookup::Absent
    );
}

#[test]
fn sources_packages_namespaces_and_relative_levels_resolve_like_the_script() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "pkg/__init__.py", b"pass\n");
    write(root, "pkg/a.py", b"pass\n");
    write(root, "pkg/sub/b.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let source = |path: &str| ModuleLookup::Source(path.into());
    assert_eq!(
        inventory.resolve("pkg", 0, "main.py"),
        source("pkg/__init__.py")
    );
    assert_eq!(inventory.resolve("pkg.a", 0, "main.py"), source("pkg/a.py"));
    assert_eq!(
        inventory.resolve("", 1, "pkg/a.py"),
        source("pkg/__init__.py")
    );
    assert_eq!(
        inventory.resolve("a", 1, "pkg/sub/b.py"),
        ModuleLookup::Absent
    );
    assert_eq!(
        inventory.resolve("a", 2, "pkg/sub/b.py"),
        source("pkg/a.py")
    );
    assert_eq!(
        inventory.resolve("pkg.sub", 0, "main.py"),
        ModuleLookup::Namespace("pkg/sub".into())
    );
}

#[test]
fn extension_modules_bare_files_and_two_candidates_withhold() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "fastapi.cpython-312-darwin.so", b"\0");
    write(root, "pkg/__init__.py", b"pass\n");
    write(root, "pkg/__init__.cpython-312.pyc", b"\0");
    write(root, "pydantic", b"not a module\n");
    write(root, "m.py", b"pass\n");
    write(root, "m/__init__.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let non_source =
        |path: &str| ModuleLookup::Unavailable(Withheld::NonSource { path: path.into() });
    assert_eq!(
        inventory.resolve("fastapi", 0, "app.py"),
        non_source("fastapi.cpython-312-darwin.so")
    );
    // `pkg/__init__.cpython-312.pyc` keys `pkg/__init__`: the script's shadow test refuses `pkg`.
    assert_eq!(
        inventory.resolve("pkg", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NativeShadow {
            path: "pkg/__init__.cpython-312.pyc".into()
        })
    );
    assert_eq!(
        inventory.resolve("pydantic", 0, "app.py"),
        non_source("pydantic")
    );
    assert_eq!(
        inventory.resolve("m", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::Ambiguous)
    );
}

#[test]
fn a_candidate_written_after_the_walk_is_not_inventoried() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "app.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    assert_eq!(inventory.resolve("late", 0, "app.py"), ModuleLookup::Absent);
    write(root, "late.py", b"pass\n");
    assert!(inventory.on_disk("late.py"));
    assert!(!inventory.on_disk("never.py"));
    assert_eq!(
        inventory.resolve("late", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NotInventoried {
            path: "late.py".into()
        })
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_listed_withholds() {
    use std::os::unix::fs::PermissionsExt;

    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "pkg/a.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let locked = root.join("pkg");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let refused = fs::read_dir(&locked).is_err();
    let lookup = inventory.resolve("pkg.a", 0, "app.py");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    if !refused {
        eprintln!("permission refusal requires a user subject to fixture mode bits");
        return;
    }
    assert_eq!(
        lookup,
        ModuleLookup::Unavailable(Withheld::Unlisted { path: "pkg".into() })
    );
}

#[test]
fn a_query_above_the_root_or_of_nothing_is_unresolvable_not_absent() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "pkg/sub/b.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let unresolvable = ModuleLookup::Unavailable(Withheld::Unresolvable);
    assert_eq!(inventory.resolve("x", 4, "pkg/sub/b.py"), unresolvable);
    assert_eq!(inventory.resolve("", 0, "main.py"), unresolvable);
    assert_eq!(inventory.resolve("x", 3, "pkg/sub/b.py"), unresolvable);
    assert_eq!(inventory.resolve("x", 1, "main.py"), unresolvable);
}

#[test]
fn a_withheld_package_or_a_module_on_the_way_withholds_its_submodules() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "big/__init__.py", &vec![b'#'; 2 * 1024 * 1024 + 1]);
    write(root, "big/child.py", b"pass\n");
    write(root, "two.py", b"pass\n");
    write(root, "two/__init__.py", b"pass\n");
    write(root, "two/child.py", b"pass\n");
    write(root, "flat.py", b"pass\n");
    write(root, "flat/child.py", b"pass\n");
    write(root, "ok/__init__.py", b"pass\n");
    write(root, "ok/inner/child.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    assert_eq!(
        inventory.resolve("big.child", 0, "app.py"),
        skipped("big/__init__.py", SkipReason::TooLarge { bytes: 2097153 })
    );
    assert_eq!(
        inventory.resolve("two.child", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::Ambiguous)
    );
    assert_eq!(
        inventory.resolve("flat.child", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::Ambiguous)
    );
    assert_eq!(
        inventory.resolve("ok.inner.child", 0, "app.py"),
        ModuleLookup::Source("ok/inner/child.py".into())
    );
}

#[cfg(unix)]
#[test]
fn the_old_entry_asks_the_selector_once_about_an_unselected_symlink() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "real/x.py", b"pass\n");
    std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
    let asked = AtomicUsize::new(0);
    // Refuses `link` the first time it is asked and accepts it afterwards.
    let selector = |path: &str| path.ends_with(".py") || asked.fetch_add(1, Ordering::Relaxed) > 0;
    let (files, skipped) = load_ast_sources(root, &selector, &[], |p| p.error_rate()).unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["real/x.py"]);
    assert!(skipped.is_empty(), "the walk's refusal stands");
    assert_eq!(asked.into_inner(), 1);
}

#[test]
fn only_plain_segments_and_single_entries_are_certified() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "pkg/__init__.py", b"pass\n");
    write(root, "pkg/a.py", b"pass\n");
    write(root, "pkg/conf.py", b"pass\n");
    write(root, "pkg/conf.json", b"{}\n");
    write(root, "pkg/sub/__init__/b.py", b"pass\n");
    write(root, "flat.py", b"pass\n");
    write(root, "rel.v1/__init__.py", b"pass\n");
    write(root, "rel.v1/app.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let not_identifier = |segment: &str| {
        ModuleLookup::Unavailable(Withheld::NotIdentifier {
            segment: segment.into(),
        })
    };
    assert_eq!(inventory.resolve("pkg..a", 0, "app.py"), not_identifier(""));
    assert_eq!(inventory.resolve("pkg.a.", 0, "app.py"), not_identifier(""));
    assert_eq!(
        inventory.resolve("pkg.__init__.a", 0, "app.py"),
        not_identifier("__init__")
    );
    assert_eq!(
        inventory.resolve("app", 1, "rel.v1/app.py"),
        not_identifier("rel.v1")
    );
    assert_eq!(
        inventory.resolve("päkg", 0, "app.py"),
        not_identifier("päkg")
    );
    assert_eq!(
        inventory.resolve("pkg.conf", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NonSource {
            path: "pkg/conf.json".into()
        })
    );
    assert_eq!(
        inventory.resolve("pkg.sub.b", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NotPackage {
            path: "pkg/sub/__init__".into()
        })
    );
    assert_eq!(
        inventory.resolve("flat.x", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NotPackage {
            path: "flat.py".into()
        })
    );
    assert_eq!(
        inventory.resolve("", 1, "flat/x.py"),
        ModuleLookup::Unavailable(Withheld::NotPackage {
            path: "flat.py".into()
        })
    );
    assert_eq!(
        inventory.resolve("pkg.a", 0, "app.py"),
        ModuleLookup::Source("pkg/a.py".into())
    );
}

#[test]
fn a_namespace_hop_is_certified_only_without_any_init_entry_and_not_as_a_native_root() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "ns/m.py", b"pass\n");
    write(root, "01_intro/app/__init__.py", b"pass\n");
    write(root, "01_intro/app/m.py", b"pass\n");
    write(root, "01_intro/app/z.py", b"pass\n");
    write(root, "stub/__init__.pyi", b"\n");
    write(root, "stub/m.py", b"pass\n");
    write(root, "fastapi/routing.py", b"pass\n");
    write(root, "fastapi/z.py", b"pass\n");
    let inventory = Inventory::load(root).unwrap();
    let source = |path: &str| ModuleLookup::Source(path.into());
    assert_eq!(inventory.resolve("ns.m", 0, "app.py"), source("ns/m.py"));
    assert_eq!(
        inventory.resolve("m", 1, "01_intro/app/z.py"),
        source("01_intro/app/m.py")
    );
    assert_eq!(
        inventory.resolve("stub.m", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NonSource {
            path: "stub/__init__.pyi".into()
        })
    );
    let native = ModuleLookup::Unavailable(Withheld::NativeNamespace {
        path: "fastapi".into(),
    });
    assert_eq!(inventory.resolve("fastapi.routing", 0, "app.py"), native);
    assert_eq!(inventory.resolve("routing", 1, "fastapi/z.py"), native);
}

/// The script's native-shadow key of a tracked `.so`, `.pyd` or `.pyc` entry is its directory
/// joined with its name up to the first dot, empty parts dropped: `p/.x.so` names `p` itself, and
/// the script refuses every module whose way crosses `p` (or `p/__init__`).
#[test]
fn a_leading_dot_native_entry_shadows_the_directory_that_holds_it() {
    let shadowed = [
        ("p/.shadow.so", true, "p"),
        ("p/.shadow.pyd", false, "p"),
        ("q/p/.shadow.pyc", true, "q/p"),
        ("q/.a.b.so", true, "q/p"),
        ("p/..pyc", true, "p"),
    ];
    let mut granted = Vec::new();
    for (shadow, init, base) in shadowed {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        write(root, shadow, b"\0");
        write(root, &format!("{base}/child.py"), b"x = 1\n");
        write(root, &format!("{base}/app.py"), b"x = 1\n");
        if init {
            write(root, &format!("{base}/__init__.py"), b"x = 1\n");
        }
        if base == "q/p" {
            write(root, "q/__init__.py", b"x = 1\n");
        }
        let inventory = Inventory::load(root).unwrap();
        let dotted = base.replace('/', ".");
        let from_package = format!("{base}/app.py");
        let queries = [
            (format!("{dotted}.child"), 0, "app.py"),
            ("child".to_owned(), 1, from_package.as_str()),
            (dotted.clone(), 0, "app.py"),
            (String::new(), 1, from_package.as_str()),
        ];
        for (module, level, importing) in queries {
            let answer = inventory.resolve(&module, level, importing);
            if matches!(answer, ModuleLookup::Source(_)) {
                granted.push(format!(
                    "{shadow}: {module:?} level {level} from {importing}: {answer:?}"
                ));
            }
        }
    }
    assert!(
        granted.is_empty(),
        "{} granted:\n{}",
        granted.len(),
        granted.join("\n")
    );
}

/// Entries whose script key names another path do not shadow: a non-native suffix, a suffix in
/// another case, a native file inside a hidden subdirectory (key `p/.hidden/x`) and a leading-dot
/// native file at the repository root (key ``, which names no module).
#[test]
fn native_entries_keyed_elsewhere_do_not_shadow_the_package() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, ".root.so", b"\0");
    write(root, "p/__init__.py", b"x = 1\n");
    write(root, "p/child.py", b"x = 1\n");
    write(root, "p/.shadow.py", b"x = 1\n");
    write(root, "p/.upper.SO", b"\0");
    write(root, "p/.hidden/x.so", b"\0");
    let inventory = Inventory::load(root).unwrap();
    assert_eq!(
        inventory.resolve("p.child", 0, "app.py"),
        ModuleLookup::Source("p/child.py".into())
    );
    assert_eq!(
        inventory.resolve("p", 0, "app.py"),
        ModuleLookup::Source("p/__init__.py".into())
    );
}

#[test]
fn a_native_shadow_names_the_entry_that_keys_the_directory() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write(root, "p/__init__.py", b"x = 1\n");
    write(root, "p/child.py", b"x = 1\n");
    write(root, "p/.shadow.so", b"\0");
    let inventory = Inventory::load(root).unwrap();
    assert_eq!(
        inventory.resolve("p.child", 0, "app.py"),
        ModuleLookup::Unavailable(Withheld::NativeShadow {
            path: "p/.shadow.so".into()
        })
    );
}

/// A checked-out submodule is one tracked gitlink for the script (no candidate under it, so every
/// probe of its path refuses); on disk it is a directory holding `.git` (a gitfile or a
/// directory), which is never certified as a package or a namespace hop.
#[test]
fn a_directory_holding_git_is_a_submodule_and_never_certified() {
    let mut granted = Vec::new();
    for (git, base) in [("p/.git", "p"), ("q/p/.git/HEAD", "q/p"), ("p/.git", "p/s")] {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        write(root, git, b"gitdir: ../.git/modules/p\n");
        write(root, "q/__init__.py", b"x = 1\n");
        write(root, &format!("{base}/__init__.py"), b"x = 1\n");
        write(root, &format!("{base}/child.py"), b"x = 1\n");
        let inventory = Inventory::load(root).unwrap();
        let dotted = base.replace('/', ".");
        let from_package = format!("{base}/app.py");
        for (module, level, importing) in [
            (format!("{dotted}.child"), 0, "app.py"),
            ("child".to_owned(), 1, from_package.as_str()),
            (dotted.clone(), 0, "app.py"),
        ] {
            let answer = inventory.resolve(&module, level, importing);
            if matches!(answer, ModuleLookup::Source(_)) {
                granted.push(format!("{git}: {module:?} level {level}: {answer:?}"));
            }
        }
    }
    assert!(
        granted.is_empty(),
        "{} granted:\n{}",
        granted.len(),
        granted.join("\n")
    );
}
