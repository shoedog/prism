use super::*;
use prism::repo_loader::{load_repo, scope_graph_build_inputs, SkipReason};
use std::cell::RefCell;
use std::os::unix::fs::{symlink, PermissionsExt};

// Synchronous, one-shot barriers are isolated per test thread.
type Hook = Box<dyn FnOnce()>;
thread_local! { static HOOK: RefCell<Option<(&'static str, Hook)>> = RefCell::new(None); }
pub(super) fn barrier(stage: &str) {
    let hook = HOOK.with(|h| {
        if h.borrow().as_ref().is_some_and(|(s, _)| *s == stage) {
            h.borrow_mut().take().map(|(_, f)| f)
        } else {
            None
        }
    });
    if let Some(hook) = hook {
        hook();
    }
}
pub(crate) fn on(stage: &'static str, f: impl FnOnce() + 'static) {
    HOOK.with(|h| *h.borrow_mut() = Some((stage, Box::new(f))));
}
fn source(root: &Path, rel: &str, text: &str) {
    fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
    fs::write(root.join(rel), text).unwrap();
}
fn mode(root: &Path, rel: &str, mode: u32) {
    fs::set_permissions(root.join(rel), fs::Permissions::from_mode(mode)).unwrap();
}
fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    source(d.path(), "a.py", "def old():\n    return 1\n");
    d
}
fn assert_probe(repo: &LoadedRepo, stale: bool, label: &str) {
    let report = FreshnessProbe::from_loaded_repo(repo).check();
    assert_eq!(report.stale, stale, "{label}: {report:?}");
}
const CONFIG: &str = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["*"]}}}"#;
const IMPORT: &str = "import {x} from '@/missing'; export const y = x;";

#[test]
fn freshness_truncate_rewrite_equal_content() {
    let d = fixture();
    let repo = load_repo(d.path()).unwrap();
    let path = d.path().join("a.py");
    let original = fs::read(&path).unwrap();
    fs::write(&path, "").unwrap();
    on("source-stamped", move || fs::write(path, original).unwrap());
    assert_probe(&repo, false, "length-zero save gets one re-check");
    // A stable truncated file still differs from the loaded bytes.
    fs::write(d.path().join("a.py"), "").unwrap();
    assert_probe(&repo, true, "unchanged truncation remains stale");
}

#[test]
fn freshness_directory_mtime_only_during_validation() {
    let d = fixture();
    let repo = load_repo(d.path()).unwrap();
    let root = d.path().to_path_buf();
    let before = PathStamp::read(&root, ".");
    on("inputs-between", move || {
        restamp_directory(&root);
        let after = PathStamp::read(&root, ".");
        assert_eq!(after.len, before.len, "membership/length unchanged");
        assert_ne!(after.modified, before.modified);
    });
    assert_probe(&repo, false, "stable retry adopts the directory restamp");
}

#[test]
fn freshness_directory_double_instability() {
    let d = fixture();
    let repo = load_repo(d.path()).unwrap();
    let root = d.path().to_path_buf();
    on("inputs-between", move || {
        restamp_directory(&root);
        on("inputs-between", move || {
            restamp_directory(&root);
        });
    });
    let probe = FreshnessProbe::from_loaded_repo(&repo);
    let report = probe.check();
    assert!(report.stale);
    assert!(report.changed_paths.contains(&"source_membership".into()));
}

fn restamp_directory(root: &Path) {
    let modified = fs::metadata(root).unwrap().modified().unwrap();
    fs::File::open(root)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified + std::time::Duration::from_secs(2)))
        .unwrap();
}

#[test]
fn freshness_before_capture_and_after_capture() {
    let d = fixture();
    let b = "def fresh():\n    return 2\n";
    source(d.path(), "a.py", b);
    let repo = load_repo(d.path()).unwrap();
    assert_probe(&repo, false, "edit before read is clean");
    source(d.path(), "a.py", b);
    assert_probe(&repo, false, "touch-only must be clean");
    source(d.path(), "a.py", &b.replace('2', "3"));
    assert_probe(&repo, true, "same-size edit binds loaded hash");
    source(d.path(), "a.py", "def edited():\n    pass\n");
    assert_probe(&repo, true, "post-read mismatch");
    source(d.path(), "a.py", b);
    let p = d.path().join("a.py");
    on("source-read", move || fs::write(p, b).unwrap());
    assert_probe(&repo, false, "one re-check certifies a touch");
    let p = d.path().join("a.py");
    on("source-read", move || {
        fs::write(p, "def during_validation():\n    pass\n").unwrap()
    });
    assert_probe(&repo, true, "validation race");
    let probe = FreshnessProbe::from_loaded_repo(&load_repo(d.path()).unwrap());
    source(d.path(), "a.py", "def after_validation():\n    pass\n");
    assert!(probe.check().stale, "service recheck");
    let repo = load_repo(d.path()).unwrap();
    let root = d.path().to_path_buf();
    on("directories-validated", move || {
        source(&root, "new.py", "x=1")
    });
    assert_probe(&repo, true, "directory membership race");
}

#[test]
fn freshness_manifest_resolver_inputs() {
    for (path, old, new) in [
        ("tsconfig.json", CONFIG, "{}"),
        ("Cargo.toml", "[package]\nname='a'", "[package]\nname='b'"),
        ("node_modules/pkg/package.json", "{}", "{\"name\":\"b\"}"),
        (
            "node_modules/types.d.ts",
            "declare var a;",
            "declare var b;",
        ),
    ] {
        let d = fixture();
        source(d.path(), "tsconfig.json", CONFIG);
        source(d.path(), "main.ts", IMPORT);
        source(d.path(), path, old);
        let repo = load_repo(d.path()).unwrap();
        source(d.path(), path, new);
        assert_probe(&repo, true, path);
    }
    for replacement in ["create", "delete", "directory", "symlink", "external"] {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("repo");
        fs::create_dir(&root).unwrap();
        source(&root, "tsconfig.json", CONFIG);
        source(&root, "main.ts", IMPORT);
        if replacement != "create" {
            source(&root, "missing.ts", "export const x=1;");
        }
        let repo = load_repo(&root).unwrap();
        match replacement {
            "create" => source(&root, "missing.ts", "export const x=2;"),
            "external" => source(
                outer.path(),
                "node_modules/@types/new/index.d.ts",
                "declare var a;",
            ),
            other => {
                fs::remove_file(root.join("missing.ts")).unwrap();
                if other == "directory" {
                    fs::create_dir(root.join("missing.ts")).unwrap();
                }
                if other == "symlink" {
                    symlink("main.ts", root.join("missing.ts")).unwrap();
                }
            }
        }
        assert_probe(&repo, true, replacement);
    }
    let d = fixture();
    source(d.path(), "Cargo.toml", "[package]\nname='a'\n");
    let repo = load_repo(d.path()).unwrap();
    fs::remove_file(d.path().join("Cargo.toml")).unwrap();
    symlink("a.py", d.path().join("Cargo.toml")).unwrap();
    assert_probe(&repo, true, "manifest symlink refusal");
    assert_probe(&load_repo(d.path()).unwrap(), false, "stable refusal");
}

#[test]
fn freshness_loader_skip_reasons() {
    let d = fixture();
    for (p, text) in [
        ("notes.txt", "hello"),
        ("target/x.py", "x=1"),
        ("testdata/x.go", "package x"),
        (".hidden/x.py", "x=1"),
        ("bad.py", "}\n"),
        ("locked.py", "x=1"),
    ] {
        source(d.path(), p, text);
    }
    fs::write(d.path().join("invalid.py"), [255, 254]).unwrap();
    fs::write(d.path().join("large.py"), vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    symlink("a.py", d.path().join("linked.py")).unwrap();
    mode(d.path(), "locked.py", 0);
    let repo = load_repo(d.path()).unwrap();
    for reason in [
        SkipReason::Unsupported,
        SkipReason::Ignored,
        SkipReason::GoTestdata,
        SkipReason::Symlink,
        SkipReason::Hidden,
        SkipReason::TooLarge {
            bytes: 2 * 1024 * 1024 + 1,
        },
        SkipReason::Unreadable,
        SkipReason::NotUtf8,
        SkipReason::ParseFailed,
    ] {
        assert!(
            repo.skipped.iter().any(|s| s.reason == reason),
            "fixture must exercise {reason:?}"
        );
    }
    assert_probe(&repo, false, "stable skips");
    mode(d.path(), "locked.py", 0o600);
}

fn unreadable_subdirectory(edit: bool) {
    let d = fixture();
    fs::create_dir(d.path().join("locked")).unwrap();
    mode(d.path(), "locked", 0);
    assert!(fs::read_dir(d.path().join("locked")).is_err());
    let repo = load_repo(d.path()).unwrap();
    if edit {
        source(d.path(), "new.py", "x=1\n");
    }
    assert_probe(&repo, edit, "unreadable sibling membership");
    mode(d.path(), "locked", 0o700);
}
#[test]
fn freshness_unreadable_subdirectory_edit() {
    unreadable_subdirectory(true);
}
#[test]
fn freshness_unreadable_subdirectory_unchanged() {
    unreadable_subdirectory(false);
}

#[test]
fn freshness_consumed_input_unavailable() {
    let d = fixture();
    source(d.path(), "tsconfig.json", CONFIG);
    let repo = load_repo(d.path()).unwrap();
    for path in ["a.py", "tsconfig.json"] {
        mode(d.path(), path, 0);
        let probe = FreshnessProbe::from_loaded_repo(&repo);
        assert!(probe.check().stale, "unavailable input: {path}");
        mode(d.path(), path, 0o600);
        assert!(probe.check().stale, "sticky evidence: {path}");
    }
}

#[test]
fn freshness_stable_incomplete_and_unrelated_churn() {
    let d = fixture();
    source(d.path(), "tsconfig.json", CONFIG);
    source(d.path(), "target/unrelated.txt", "ignored");
    let repo = load_repo(d.path()).unwrap();
    source(d.path(), "target/unrelated.txt", "churn");
    let current = scope_graph_build_inputs(d.path(), &repo.files);
    assert_eq!(
        repo.manifest_hashes, current.manifest_hashes,
        "equal topology"
    );
    let probe = FreshnessProbe::from_loaded_repo(&repo);
    assert!(!probe.check().stale);
    let count = probe.tracked_len();
    source(d.path(), "target/unrelated.txt", "more content");
    assert!(!probe.check().stale);
    assert_eq!(probe.tracked_len(), count);
    source(d.path(), "build/new.txt", "new skipped directory");
    assert_ne!(
        repo.manifest_hashes,
        scope_graph_build_inputs(d.path(), &repo.files).manifest_hashes
    );
    assert_probe(&repo, true, "skipped directory topology");
}

#[test]
fn freshness_budget_and_completeness() {
    let d = fixture();
    source(d.path(), "tsconfig.json", CONFIG);
    source(d.path(), "node_modules/huge.d.ts", "");
    // Sparse metadata-only budget stop: the scanner rejects before allocating/reading.
    fs::File::options()
        .write(true)
        .open(d.path().join("node_modules/huge.d.ts"))
        .unwrap()
        .set_len(1024 * 1024 * 1024 + 1)
        .unwrap();
    let repo = load_repo(d.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().unwrap();
    assert!(!inputs.js_paths_snapshot.complete);
    assert_probe(&repo, false, "unchanged budget stop is clean");
    let p = d.path().join("node_modules/huge.d.ts");
    on("inputs-between", move || fs::remove_file(p).unwrap());
    assert_probe(&repo, true, "completeness changed");
}

fn census_fixture() -> tempfile::TempDir {
    let d = fixture();
    source(
        d.path(),
        "m.c",
        "#include \"t.inl\"\n#include \"u.inc\"\nint f(void){return 1;}\n",
    );
    source(d.path(), "t.inl", "#define A 1\n");
    source(d.path(), "u.inc", "#define B 2\n");
    d
}

#[test]
fn freshness_census_text_edit_marks_stale() {
    let d = census_fixture();
    let repo = load_repo(d.path()).unwrap();
    assert_probe(&repo, false, "unchanged census texts");
    source(d.path(), "t.inl", "#define A 3\n");
    assert_probe(&repo, true, "edited .inl");
    // A probe built before the edit notices it through its own stamps too.
    source(d.path(), "t.inl", "#define A 1\n");
    let probe = FreshnessProbe::from_loaded_repo(&repo);
    assert!(!probe.check().stale);
    source(d.path(), "t.inl", "#define A 4 /* grown */\n");
    assert!(probe.check().stale, "stamp watches the text file");
}

#[test]
fn freshness_census_text_created_between_load_and_probe_marks_stale() {
    // Census membership is rediscovered at the probe, not read from the loaded skip list: an
    // angle-include target (any extension) or a text include created after load is a new
    // census input.
    let d = fixture();
    source(
        d.path(),
        "m.c",
        "#include <generated.payload>\n#include \"later.inc\"\nint f(void){return 1;}\n",
    );
    let repo = load_repo(d.path()).unwrap();
    assert_probe(&repo, false, "nothing created yet");
    source(
        d.path(),
        "inc/generated.payload",
        "#define RESTORE() x = saved\n",
    );
    assert_probe(&repo, true, "created angle-include target");
    fs::remove_file(d.path().join("inc/generated.payload")).unwrap();
    assert_probe(&repo, false, "removed again");
    source(d.path(), "later.inc", "#define LATER 1\n");
    assert_probe(&repo, true, "created quoted text include");
}

#[test]
fn freshness_census_text_removal_marks_stale() {
    let d = census_fixture();
    let repo = load_repo(d.path()).unwrap();
    fs::remove_file(d.path().join("u.inc")).unwrap();
    assert_probe(&repo, true, "removed .inc");
}

#[test]
fn freshness_census_unchanged_with_unreadable_directory_is_not_stale() {
    let d = census_fixture();
    fs::create_dir(d.path().join("locked")).unwrap();
    mode(d.path(), "locked", 0);
    let repo = load_repo(d.path()).unwrap();
    assert!(repo.manifest_hashes.contains_key("c-census:aggregate"));
    assert_probe(&repo, false, "unchanged repo, census texts, unreadable dir");
    mode(d.path(), "locked", 0o700);
}

#[test]
fn freshness_census_unrelated_edit_is_not_stale_but_new_define_file_is() {
    // A define-bearing C-like file counts included or not (the net), a payload only when an
    // include resolves to it; an unrelated edit or new file leaves the aggregate unchanged.
    let d = census_fixture();
    let repo = load_repo(d.path()).unwrap();
    source(d.path(), "README.md", "# notes\nno directives here\n");
    source(d.path(), "docs/more.txt", "plain text\n");
    assert_probe(&repo, false, "unrelated new files");
    source(d.path(), "README.md", "# notes edited\n");
    assert_probe(&repo, false, "unrelated edit");
    source(
        d.path(),
        "include/restore.payload",
        "#define RESTORE() x = saved\n",
    );
    assert_probe(&repo, false, "a payload nothing includes is not read");
    source(
        d.path(),
        "include/restore.inc",
        "#define RESTORE() x = saved\n",
    );
    assert_probe(&repo, true, "new never-included C-like define file");
    fs::remove_file(d.path().join("include/restore.inc")).unwrap();
    assert_probe(&repo, false, "removed again");
}

#[test]
fn freshness_census_define_bearing_file_edit_and_removal_mark_stale() {
    let d = census_fixture();
    source(
        d.path(),
        "m.c",
        "#include \"t.inl\"\n#include \"gen.payload\"\nint f(void){return 1;}\n",
    );
    source(d.path(), "x/gen.payload", "#define G() g_free\n");
    let repo = load_repo(d.path()).unwrap();
    assert_probe(&repo, false, "unchanged");
    source(d.path(), "x/gen.payload", "#define G() g_other\n");
    assert_probe(&repo, true, "edited define changes the facts");
    source(d.path(), "x/gen.payload", "#define G() g_free\n");
    fs::remove_file(d.path().join("x/gen.payload")).unwrap();
    assert_probe(&repo, true, "removed define-bearing file");
}

#[test]
fn freshness_repository_without_c_is_not_stale_and_has_no_census_entry() {
    let d = fixture();
    source(d.path(), "notes.txt", "#define NOT_C 1\n");
    let repo = load_repo(d.path()).unwrap();
    assert!(!repo
        .manifest_hashes
        .keys()
        .any(|k| k.starts_with("c-census:")));
    assert_probe(&repo, false, "no C/C++, no census");
    source(d.path(), "notes.txt", "#define NOT_C 2\n");
    assert_probe(&repo, false, "no C/C++, no census walk");
}

#[test]
fn freshness_go_inventory_sees_skipped_go_files() {
    // #1088: a `.go` file over the size limit, or a symlinked one, is invisible to the source
    // listing; the `go-inventory:skipped` entry recomputed from disk marks the session stale.
    let d = tempfile::tempdir().unwrap();
    source(d.path(), "go.mod", "module example.test/f\n");
    source(d.path(), "lib/lib.go", "package lib\n\nfunc F() {}\n");
    let big = d.path().join("lib/zz_big.go");
    let repo = load_repo(d.path()).unwrap();
    assert_probe(&repo, false, "unchanged");
    fs::write(&big, vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    assert_probe(&repo, true, "new oversize .go file");
    fs::remove_file(&big).unwrap();
    assert_probe(&repo, false, "removed again");
    symlink("lib.go", d.path().join("lib/linked.go")).unwrap();
    assert_probe(&repo, true, "new symlinked .go file");
    fs::remove_file(d.path().join("lib/linked.go")).unwrap();

    fs::write(&big, vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    let with = load_repo(d.path()).unwrap();
    assert!(with.manifest_hashes.contains_key("go-inventory:skipped"));
    assert_probe(&with, false, "a stable skipped file");
    fs::remove_file(&big).unwrap();
    assert_probe(&with, true, "removed oversize .go file");
}

#[test]
fn freshness_a_skipped_go_file_rewritten_before_the_probe_is_stale() {
    // #1088 review round 1: a `.go` file skipped for its bytes (here not UTF-8) and rewritten in
    // place as valid Go keeps its path on both sides of the source listing; its current content
    // identity in the `go-inventory:skipped` entry marks the session stale.
    let d = tempfile::tempdir().unwrap();
    source(d.path(), "go.mod", "module example.test/f\n");
    source(d.path(), "lib/lib.go", "package lib\n\nfunc G() {}\n");
    fs::write(d.path().join("lib/f.go"), b"package lib\n\n// \xff\xfe\n").unwrap();
    let repo = load_repo(d.path()).unwrap();
    assert!(repo
        .skipped
        .iter()
        .any(|s| s.path == "lib/f.go" && s.reason == SkipReason::NotUtf8));
    assert_probe(&repo, false, "an unchanged skipped file");
    fs::write(d.path().join("lib/f.go"), "package lib\n\nfunc F() {}\n").unwrap();
    assert_probe(&repo, true, "the skipped file became readable Go");
}

#[test]
fn freshness_a_skipped_go_file_changed_after_the_probe_is_stale() {
    // An oversize `.go` file shrunk in place after the probe was built: its path is stamped.
    let d = tempfile::tempdir().unwrap();
    source(d.path(), "go.mod", "module example.test/f\n");
    source(d.path(), "lib/lib.go", "package lib\n\nfunc G() {}\n");
    let big = d.path().join("lib/zz_big.go");
    fs::write(&big, vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    let repo = load_repo(d.path()).unwrap();
    let probe = FreshnessProbe::from_loaded_repo(&repo);
    assert!(!probe.check().stale, "nothing changed yet");
    fs::write(&big, "package lib\n\nfunc F() {}\n").unwrap();
    assert!(probe.check().stale, "the oversize file now loads");
}

#[test]
fn freshness_symlinked_entries_of_a_go_repository_are_stable_and_a_new_one_is_stale() {
    // A symlink that may be a directory joins the Go inventory entry; the probe's walk finds
    // it again, so a stable link (including a linked `Cargo.toml`, a manifest) is fresh.
    let d = tempfile::tempdir().unwrap();
    source(d.path(), "go.mod", "module example.test/f\n");
    source(d.path(), "real/x/x.go", "package x\n\nfunc X() {}\n");
    source(d.path(), "other.toml", "[package]\nname = \"x\"\n");
    symlink("real", d.path().join("link")).unwrap();
    symlink("other.toml", d.path().join("Cargo.toml")).unwrap();
    let repo = load_repo(d.path()).unwrap();
    assert!(repo.manifest_hashes.contains_key("go-inventory:skipped"));
    assert_probe(&repo, false, "stable links");
    symlink("real/x", d.path().join("link2")).unwrap();
    assert_probe(&repo, true, "a new directory link");
}

#[test]
fn freshness_of_a_python_repository_ignores_a_symlink_added_before_the_probe() {
    // #1088 review round 2, finding 4: the Go import facts take no part in freshness, so a
    // repository without Go answers as main does: a symlink added after the load and before
    // the probe is built touches no source or manifest and is fresh.
    let d = fixture();
    source(d.path(), "assets/logo.txt", "logo\n");
    let repo = load_repo(d.path()).unwrap();
    symlink("logo.txt", d.path().join("assets/logo-link")).unwrap();
    assert_probe(&repo, false, "a new symlink beside no Go input");
}
