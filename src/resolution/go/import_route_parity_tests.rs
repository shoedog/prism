//! Review round 1 of #1088 PR 1c. One rule per class of finding:
//!
//! - a review build is never surer than a full load of the same tree: every input its walk
//!   did not enter or read is the loss the loader records, and joins the review cache key;
//! - `module std` has no import prefix only beside `cmd/go.mod` (`module cmd`);
//! - Go's `.go` and `_test.go` are case-sensitive, and a lost `_test.go` file is seen by the
//!   `_test.go` callers of its directory only, whatever is known of its module;
//! - a `main` file is part of an imported package only for its own external test, and a
//!   `documentation` file of none;
//! - a function that only an unloaded file declares is counted as outside the graph.

use super::route_review_tests::{diff, repo, review_with, EXACT, NAMEONLY};
use super::route_tests::edges;
use super::tests::{class_of, load_graph, write_files, write_oversize_go_file};
use super::GoImportOutcome;
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::cpg_cache::{self, CacheResult};
use std::path::Path;

const FILES: [&str; 2] = ["app/app.go", "lib/x.go"];
const NESTED: &str = "module example.test/m\n";

fn full(root: &Path) -> Vec<String> {
    edges(&load_graph(root), "app/app.go", "lib.F")
}

/// One input neither build can read, made in and removed from a repository.
struct Kind {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    add: fn(&Path),
    remove: fn(&Path),
}

fn rm(path: std::path::PathBuf) {
    if path.is_dir() && !path.is_symlink() {
        std::fs::remove_dir_all(path).unwrap();
    } else {
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(unix)]
fn chmod(path: std::path::PathBuf, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// `fork` is a second root of the module: `fork/lib` would have the import path.
#[cfg(unix)]
const KINDS: &[Kind] = &[
    Kind {
        name: "linked go.work",
        files: &[("w", "go 1.22\n")],
        add: |r| std::os::unix::fs::symlink("w", r.join("go.work")).unwrap(),
        remove: |r| rm(r.join("go.work")),
    },
    Kind {
        name: "unreadable go.work",
        files: &[("go.work", "go 1.22\n\nuse .\n")],
        add: |r| chmod(r.join("go.work"), 0o000),
        remove: |r| chmod(r.join("go.work"), 0o644),
    },
    Kind {
        name: "unreadable go.mod elsewhere",
        files: &[],
        add: |r| {
            write_files(r, &[("other/go.mod", "module example.test/o\n")]);
            chmod(r.join("other/go.mod"), 0o000);
        },
        remove: |r| rm(r.join("other")),
    },
    Kind {
        name: "linked go.mod elsewhere",
        files: &[("other/mod", "module example.test/o\n")],
        add: |r| std::os::unix::fs::symlink("mod", r.join("other/go.mod")).unwrap(),
        remove: |r| rm(r.join("other/go.mod")),
    },
    Kind {
        name: "linked directory",
        files: &[("fork/go.mod", NESTED), ("elsewhere/notes.txt", "x\n")],
        add: |r| std::os::unix::fs::symlink("../elsewhere", r.join("fork/lib")).unwrap(),
        remove: |r| rm(r.join("fork/lib")),
    },
    Kind {
        name: "dangling link",
        files: &[("fork/go.mod", NESTED)],
        add: |r| std::os::unix::fs::symlink("../gone", r.join("fork/lib")).unwrap(),
        remove: |r| rm(r.join("fork/lib")),
    },
    Kind {
        name: "unreadable directory",
        files: &[("fork/go.mod", NESTED), ("fork/lib/notes.txt", "x\n")],
        add: |r| chmod(r.join("fork/lib"), 0o000),
        remove: |r| chmod(r.join("fork/lib"), 0o755),
    },
    Kind {
        name: "unreadable parent directory",
        files: &[
            ("fork/go.mod", "module example.test\n"),
            ("fork/m/lib/notes.txt", "x\n"),
        ],
        add: |r| chmod(r.join("fork/m"), 0o000),
        remove: |r| chmod(r.join("fork/m"), 0o755),
    },
    Kind {
        name: "a path that is not one-to-one",
        files: &[],
        add: |r| write_files(r, &[("copy\\fake/notes.txt", "x\n")]),
        remove: |r| rm(r.join("copy\\fake")),
    },
    Kind {
        name: "go.mod below build/",
        files: &[],
        add: |r| write_files(r, &[("build/fork/go.mod", "module example.test/m/lib\n")]),
        remove: |r| rm(r.join("build")),
    },
    Kind {
        name: "too large sibling",
        files: &[],
        add: |r| write_oversize_go_file(r, "lib/big.go"),
        remove: |r| rm(r.join("lib/big.go")),
    },
    Kind {
        name: "sibling that is not UTF-8",
        files: &[],
        add: |r| std::fs::write(r.join("lib/bin.go"), b"package lib\n\xff").unwrap(),
        remove: |r| rm(r.join("lib/bin.go")),
    },
];

#[cfg(unix)]
#[test]
fn a_review_is_as_unsure_as_a_full_load_of_every_input_it_did_not_read() {
    let probe = tempfile::tempdir().unwrap();
    chmod(probe.path().to_path_buf(), 0o000);
    let root = std::fs::read_dir(probe.path()).is_ok();
    chmod(probe.path().to_path_buf(), 0o755);
    if root {
        return; // every mode is readable
    }
    let mut failures = Vec::new();
    for kind in KINDS {
        let temp = repo(kind.files);
        let cache = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut step = |state: &str, expected: &[&str]| {
            let warm = review_with(root, &FILES, false, Some(cache.path()));
            let got = [
                ("full load", full(root)),
                ("review", review_with(root, &FILES, false, None)),
                ("scoped review", review_with(root, &FILES, true, None)),
                ("warm review", warm),
            ];
            for (build, edges) in got {
                if edges != expected {
                    failures.push(format!("{} {state}, {build}: {edges:?}", kind.name));
                }
            }
        };
        step("before", &EXACT);
        (kind.add)(root);
        step("there", &NAMEONLY);
        (kind.remove)(root);
        step("gone", &EXACT);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_review_that_holds_a_file_too_damaged_for_the_full_load_is_as_unsure() {
    let temp = repo(&[(
        "lib/bad.go",
        "package lib\n\n)))) := := (((( func func {{{{ %% %% ]]]]\n",
    )]);
    let root = temp.path();
    assert_eq!(full(root), NAMEONLY, "the full load refuses it");
    let diff = ["app/app.go", "lib/x.go", "lib/bad.go"];
    for scoped in [false, true] {
        assert_eq!(
            review_with(root, &diff, scoped, None),
            NAMEONLY,
            "in the diff"
        );
        assert_eq!(
            review_with(root, &FILES, scoped, None),
            NAMEONLY,
            "beside the diff"
        );
    }
    std::fs::remove_file(root.join("lib/bad.go")).unwrap();
    assert_eq!(review_with(root, &FILES, false, None), EXACT, "control");
}

#[cfg(unix)]
#[test]
fn a_review_doubts_a_qualifier_another_default_import_may_carry() {
    // `other` is imported without a name and not loaded: its clause may be `lib`.
    let app = "package app\n\nimport (\n\t\"example.test/m/lib\"\n\t\"example.test/m/other\"\n)\n\nfunc A() {\n\tlib.F()\n\tother.G()\n}\n";
    let other = |text: &str, r: &Path| write_files(r, &[("other/o.go", text)]);
    type Setup<'a> = (&'a str, &'a dyn Fn(&Path), &'a [&'a str]);
    let rows: [Setup; 8] = [
        (
            "a package of its own name",
            &|r| other("package other\n", r),
            &EXACT,
        ),
        ("no directory", &|_| (), &EXACT),
        ("the clause lib", &|r| other("package lib\n", r), &NAMEONLY),
        (
            "a damaged clause",
            &|r| other("package\n\nfunc G() {}\n", r),
            &NAMEONLY,
        ),
        (
            "not UTF-8",
            &|r| {
                other("", r);
                std::fs::write(r.join("other/o.go"), b"package other\n\xff").unwrap();
            },
            &NAMEONLY,
        ),
        (
            "too large",
            &|r| write_oversize_go_file(r, "other/o.go"),
            &NAMEONLY,
        ),
        (
            "linked",
            &|r| {
                write_files(r, &[("elsewhere/o.go", "package other\n")]);
                std::os::unix::fs::symlink("elsewhere", r.join("other")).unwrap();
            },
            &NAMEONLY,
        ),
        (
            "unreadable",
            &|r| {
                other("package other\n", r);
                chmod(r.join("other"), 0o000);
            },
            &NAMEONLY,
        ),
    ];
    let mut failures = Vec::new();
    for (name, setup, expected) in rows {
        let temp = repo(&[("app/app.go", app)]);
        setup(temp.path());
        let closed = name == "unreadable";
        if closed && std::fs::read_dir(temp.path().join("other")).is_ok() {
            continue; // root
        }
        let got = [
            ("full load", full(temp.path())),
            ("review", review_with(temp.path(), &FILES, false, None)),
            (
                "scoped review",
                review_with(temp.path(), &FILES, true, None),
            ),
        ];
        if closed {
            chmod(temp.path().join("other"), 0o755);
        }
        for (build, edges) in got {
            if edges != expected {
                failures.push(format!("{name}, {build}: {edges:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[cfg(unix)]
#[test]
fn a_review_drops_no_call_a_full_load_keeps() {
    // The import path goes through a link or a directory the walk skips.
    for (path, link) in [("sub/lib", true), ("node_modules/lib", false)] {
        let app = format!(
            "package app\n\nimport \"example.test/m/{path}\"\n\nfunc A() {{\n\tlib.F()\n}}\n"
        );
        let temp = repo(&[("app/app.go", &app), ("sub/notes.txt", "x\n")]);
        if link {
            std::os::unix::fs::symlink("../lib", temp.path().join(path)).unwrap();
        } else {
            write_files(
                temp.path(),
                &[(&format!("{path}/x.go"), "package lib\n\nfunc F() {}\n")],
            );
        }
        assert_eq!(full(temp.path()), NAMEONLY, "{path}, full load");
        for scoped in [false, true] {
            let got = review_with(temp.path(), &FILES, scoped, None);
            assert_eq!(got, NAMEONLY, "{path}, review, scoped: {scoped}");
        }
    }
}

#[test]
fn a_boundary_with_a_backslash_in_its_name_certifies_no_other_directory() {
    if std::path::MAIN_SEPARATOR == '\\' {
        return;
    }
    // `copy\fake` is one directory name; `copy/fake` has no `go.mod`.
    let app = "package app\n\nimport \"example.test/p\"\n\nfunc A() {\n\tfake.F()\n}\n";
    let temp = repo(&[
        ("copy\\fake/go.mod", "module example.test/p\n"),
        ("copy/fake/x.go", "package fake\n\nfunc F() {}\n"),
        ("app/app.go", app),
    ]);
    let opts = ReviewOptions::new(temp.path());
    let inputs = load_review_inputs(&opts, &diff(&["app/app.go", "copy/fake/x.go"])).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    let got = edges(&built.ctx.cpg.call_graph, "app/app.go", "fake.F");
    assert!(got.iter().all(|e| e.ends_with("nameonly")), "{got:?}");
}

#[test]
fn a_go_file_in_a_scoped_review_keeps_the_rust_edges() {
    let temp = repo(&[
        (
            "src/lib.rs",
            "#[path = \"impl_x.rs\"]\nmod a;\nmod other;\nmod c;\n",
        ),
        ("src/impl_x.rs", "pub fn f(x: String) {}\n"),
        ("src/other.rs", "pub fn f(x: String) {}\n"),
        (
            "src/c.rs",
            "use crate::a;\n\npub fn run(v: String) {\n    a::f(v);\n}\n",
        ),
    ]);
    let rust = ["src/lib.rs", "src/impl_x.rs", "src/other.rs", "src/c.rs"];
    let edges = |files: &[&str]| {
        let mut opts = ReviewOptions::new(temp.path());
        opts.scoped_cpg = true;
        let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let cg = &built.ctx.cpg.call_graph;
        let sites = cg.calls.values().flatten();
        let site = sites.filter(|s| s.caller.file == "src/c.rs");
        site.flat_map(|s| cg.resolve_call_site_full(s).resolved)
            .map(|r| format!("{} {:?}", r.target.file, r.confidence))
            .collect::<Vec<_>>()
    };
    let without = edges(&rust);
    assert_eq!(without, ["src/impl_x.rs Exact"]);
    let mut with_go = rust.to_vec();
    with_go.push("lib/x.go");
    assert_eq!(edges(&with_go), without);
}

// ---- `module std`. ----

#[test]
fn a_module_named_std_outside_the_go_distribution_is_an_ordinary_module() {
    let app = "package app\n\nimport (\n\t\"strings\"\n\t\"std/localpkg\"\n)\n\nfunc A() {\n\tstrings.TrimSpace()\n\tlocalpkg.F()\n}\n";
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module std\n"),
            (
                "strings/strings.go",
                "package strings\n\nfunc TrimSpace() {}\n",
            ),
            ("localpkg/l.go", "package localpkg\n\nfunc F() {}\n"),
            ("app/app.go", app),
        ],
    );
    let cg = load_graph(temp.path());
    assert!(edges(&cg, "app/app.go", "strings.TrimSpace").is_empty());
    assert_eq!(
        edges(&cg, "app/app.go", "localpkg.F"),
        ["localpkg/l.go:3 exact"]
    );
}

#[test]
fn a_second_go_distribution_below_build_hides_its_packages() {
    let app = "package app\n\nimport \"a/path\"\n\nfunc A() {\n\tpath.F()\n}\n";
    for (cmd, expected) in [("module cmd\n", "nameonly"), ("module other\n", "exact")] {
        let temp = tempfile::tempdir().unwrap();
        write_files(
            temp.path(),
            &[
                ("src/go.mod", "module std\n"),
                ("src/cmd/go.mod", "module cmd\n"),
                ("src/a/path/p.go", "package path\n\nfunc F() {}\n"),
                ("src/cmd/app/app.go", app),
                ("build/alt/go.mod", "module std\n"),
                ("build/alt/cmd/go.mod", cmd),
                ("build/alt/a/path/notes.txt", "x\n"),
            ],
        );
        assert_eq!(
            edges(&load_graph(temp.path()), "src/cmd/app/app.go", "path.F"),
            [format!("src/a/path/p.go:3 {expected}")],
            "{cmd}"
        );
    }
}

// ---- Go's suffixes. ----

#[test]
fn a_lost_file_is_judged_by_gos_case_sensitive_suffixes() {
    for (lost, expected) in [
        // Go compiles `b_TEST.go` as an ordinary file of the package.
        ("lib/b_TEST.go", NAMEONLY),
        ("lib/b_test.go", EXACT),
        // Go does not read it.
        ("lib/b.GO", EXACT),
    ] {
        let temp = repo(&[]);
        write_oversize_go_file(temp.path(), lost);
        assert_eq!(full(temp.path()), expected, "{lost}, full load");
        let review = review_with(temp.path(), &FILES, false, None);
        assert_eq!(review, expected, "{lost}, review");
    }
}

#[test]
fn a_lost_test_file_of_a_root_without_a_module_is_its_test_callers_only() {
    let app = "package app\n\nimport \"x/lib\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let root_test = "package root_test\n\nimport \"x/lib\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("lib/x.go", "package lib\n\nfunc F() {}\n"),
            ("app/app.go", app),
            ("a_test.go", root_test),
        ],
    );
    write_oversize_go_file(temp.path(), "big_test.go");
    let cg = load_graph(temp.path());
    let of = |file| class_of(&cg, file, "lib.F").outcome;
    assert_eq!(of("app/app.go"), GoImportOutcome::NameOnly);
    let incomplete = GoImportOutcome::Unknown("inventory_incomplete");
    assert_eq!(of("a_test.go"), incomplete);
}

#[test]
fn a_go_mod_no_import_path_can_reach_does_not_doubt_the_repository() {
    for dir in ["testdata/bad", "lib/testdata", "third/vendor/x"] {
        let temp = repo(&[(&format!("{dir}/go.mod"), "go 1.22\n")]);
        assert_eq!(full(temp.path()), EXACT, "{dir}, full load");
        assert_eq!(
            review_with(temp.path(), &FILES, false, None),
            EXACT,
            "{dir}, review"
        );
    }
    let temp = repo(&[("cut/go.mod", "go 1.22\n")]);
    assert_eq!(full(temp.path()), EXACT, "one that only cuts itself out");
    let temp = repo(&[("bad/go.mod", "module a.test/x\nmodule a.test/y\n")]);
    assert_eq!(full(temp.path()), NAMEONLY, "control: a reachable one");
}

// ---- Files of another package clause. ----

#[test]
fn a_main_or_documentation_file_is_no_part_of_an_imported_package() {
    for (clause, expected) in [
        ("main", "exact"),
        ("documentation", "exact"),
        ("other", "nameonly"),
    ] {
        let gen = format!("//go:build ignore\n\npackage {clause}\n\nfunc F() {{}}\n");
        for spec in ["\"example.test/m/lib\"", "lib \"example.test/m/lib\""] {
            let app = format!("package app\n\nimport {spec}\n\nfunc A() {{\n\tlib.F()\n}}\n");
            let temp = repo(&[("lib/gen.go", &gen), ("app/app.go", &app)]);
            let got = full(temp.path());
            assert!(
                got.contains(&format!("lib/x.go:3 {expected}")),
                "{clause}, {spec}: {got:?}"
            );
            assert_eq!(
                got.len() == 1,
                expected == "exact" || !spec.starts_with("lib")
            );
        }
        assert_eq!(
            review_with(repo(&[("lib/gen.go", &gen)]).path(), &FILES, false, None),
            [format!("lib/x.go:3 {expected}")],
            "{clause}, review"
        );
    }
    // An unread clause proves nothing.
    let temp = repo(&[(
        "lib/gen.go",
        "//go:build ignore\n\npackage\n\nfunc main() {}\n",
    )]);
    assert_eq!(full(temp.path()), NAMEONLY, "damaged clause");
}

#[test]
fn an_aliased_import_binds_one_package_of_its_directory() {
    let app = "package app\n\nimport q \"example.test/m/lib\"\n\nfunc A() {\n\tq.F()\n}\n";
    let edges_of = |files: &[(&str, &str)]| {
        let mut all = vec![("app/app.go", app)];
        all.extend(files);
        edges(&load_graph(repo(&all).path()), "app/app.go", "q.F")
    };
    // Neither `main` nor `documentation` is ever the package of an import.
    for clause in ["main", "documentation"] {
        let gen = format!("//go:build ignore\n\npackage {clause}\n\nfunc F() {{}}\n");
        assert_eq!(edges_of(&[("lib/gen.go", &gen)]), EXACT, "{clause}");
    }
    for clause in ["main", "documentation"] {
        let only = format!("package {clause}\n\nfunc F() {{}}\n");
        let got = edges_of(&[("lib/x.go", &only)]);
        assert!(got.is_empty(), "its only clause, {clause}: {got:?}");
    }
    // Two real packages: the build chooses, whichever of them declares `F`.
    let other = "//go:build other\n\npackage other\n\nfunc G() {}\n";
    assert_eq!(edges_of(&[("lib/y.go", other)]), NAMEONLY);
    // A test file's own clause is no second package.
    let test = "package lib_test\n\nfunc G() {}\n";
    assert_eq!(
        edges_of(&[("lib/x_test.go", test)]),
        EXACT,
        "external test clause"
    );
}

#[test]
fn an_external_test_imports_the_package_it_tests() {
    // (the caller's clause, the files of its directory, the edges of `lib.F()`)
    let lib = ("x.go", "package lib\n\nfunc F() {}\n");
    let main = ("m.go", "package main\n\nfunc F() {}\n");
    let gen = |clause| format!("//go:build ignore\n\npackage {clause}\n\nfunc F() {{}}\n");
    let (generator, doc, sentinel) = (gen("main"), gen("documentation"), gen("not_supported"));
    let exact = |file: &str| vec![format!("lib/{file}:3 exact")];
    type Row<'a> = (&'a str, Vec<(&'a str, &'a str)>, Vec<String>);
    let rows: [Row; 6] = [
        ("lib_test", vec![lib, ("gen.go", &generator)], exact("x.go")),
        ("lib_test", vec![lib, ("doc.go", &doc)], exact("x.go")),
        ("main_test", vec![main], exact("m.go")),
        ("main_test", vec![main, ("doc.go", &doc)], exact("m.go")),
        ("documentation_test", vec![("doc.go", &doc)], vec![]),
        (
            "lib_test",
            vec![lib, ("s.go", &sentinel)],
            vec!["lib/s.go:5 nameonly".into(), "lib/x.go:3 nameonly".into()],
        ),
    ];
    for (clause, files, expected) in rows {
        let q = clause.trim_end_matches("_test");
        for (spec, q) in [("", q), ("alias ", "alias")] {
            let test = format!("package {clause}\n\nimport {spec}\"example.test/m/lib\"\n\nfunc A() {{\n\t{q}.F()\n}}\n");
            let temp = tempfile::tempdir().unwrap();
            write_files(
                temp.path(),
                &[
                    ("go.mod", "module example.test/m\n"),
                    ("lib/x_test.go", &test),
                ],
            );
            for (name, text) in &files {
                write_files(temp.path(), &[(&format!("lib/{name}"), text)]);
            }
            let got = edges(&load_graph(temp.path()), "lib/x_test.go", &format!("{q}.F"));
            // A default import takes the file with its own clause only.
            let mut expected = expected.clone();
            if spec.is_empty() {
                expected.retain(|edge| !edge.starts_with("lib/s.go"));
            }
            assert_eq!(got, expected, "{clause}, {q}, {files:?}");
        }
    }
}

/// `lib.F()` below `spec`, beside an unrelated type `lib` with a method `F`.
fn unbound(spec: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let app = format!("package app\n\nimport {spec}\n\nfunc A() {{\n\tlib.F()\n}}\n");
    let other = "package other\n\ntype lib struct{}\n\nfunc (lib) F() {}\n";
    let temp = tempfile::tempdir().unwrap();
    let all = [
        ("go.mod", "module example.test/m\n"),
        ("app/app.go", &app),
        ("other/other.go", other),
    ];
    write_files(temp.path(), &all);
    write_files(temp.path(), files);
    temp
}

#[test]
fn a_qualifier_an_unread_import_may_bind_leaves_the_ladder_unsure() {
    // An escaped literal, and a directory no plain import path names.
    for (spec, dir) in [
        ("\"example.test/m/\\u0078\"", "x"),
        ("\"example.test/m/testdata\"", "testdata"),
    ] {
        let lib = (format!("{dir}/x.go"), "package lib\n\nfunc F() {}\n");
        let temp = unbound(spec, &[(&lib.0, lib.1)]);
        assert_eq!(full(temp.path()), ["other/other.go:5 nameonly"], "{spec}");
    }
}

#[test]
fn a_qualifier_no_declaration_binds_is_an_external_package() {
    // Only the package clause of the import names it, and the path tells nothing.
    let review = |temp: &tempfile::TempDir| {
        let files = ["app/app.go", "other/other.go"];
        review_with(temp.path(), &files, false, None)
    };
    for spec in [
        "\"other.test/lib/v9\"",
        "\"other.test/go-lib\"",
        "\"other.test/lib.v3\"",
        "`other.test/lib/v9`",
    ] {
        let temp = unbound(spec, &[]);
        assert!(full(temp.path()).is_empty(), "{spec}, full load");
        assert!(review(&temp).is_empty(), "{spec}, review");
    }
    // A package-level name of the caller's package is a receiver, in any of its files.
    let external = "\"other.test/v9\"";
    let main_today = ["other/other.go:5 exact"];
    for (name, text) in [
        ("app/b.go", "package app\n\nvar lib = load()\n"),
        (
            "app/b_other.go",
            "//go:build other\n\npackage app\n\ntype lib struct{}\n",
        ),
    ] {
        let temp = unbound(external, &[(name, text)]);
        assert_eq!(full(temp.path()), main_today, "{name}, full load");
        assert_eq!(
            review(&temp),
            main_today,
            "{name}, review: a file it did not load"
        );
    }
    // A test caller has the names of its package's test files; another caller has not.
    let app = "package app\n\nimport \"other.test/v9\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let vars = ("app/b_test.go", "package app\n\nvar lib = load()\n");
    let temp = unbound(external, &[vars, ("app/a_test.go", app)]);
    let got = edges(&load_graph(temp.path()), "app/a_test.go", "lib.F");
    assert_eq!(got, main_today, "a test file's name, test caller");
    assert!(full(temp.path()).is_empty(), "a test file's name");
    // It may be there: a file of the package nothing read, or a dot import.
    let nameonly = ["other/other.go:5 nameonly"];
    let temp = unbound(external, &[]);
    write_oversize_go_file(temp.path(), "app/big.go");
    assert_eq!(full(temp.path()), nameonly, "unread sibling, full load");
    assert_eq!(review(&temp), nameonly, "unread sibling, review");
    let temp = unbound(
        external,
        &[
            ("app/app.go", "package app\n\nimport (\n\t. \"other.test/v9\"\n\t\"other.test/x/v9\"\n)\n\nfunc A() {\n\tLib.F()\n}\n"),
            ("other/other.go", "package other\n\ntype Lib struct{}\n\nfunc (Lib) F() {}\n"),
        ],
    );
    let got = edges(&load_graph(temp.path()), "app/app.go", "Lib.F");
    assert_eq!(got, nameonly, "dot import");
}

#[test]
fn a_file_go_ignores_declares_nothing_in_its_package() {
    let review = |temp: &tempfile::TempDir| {
        review_with(temp.path(), &["app/app.go", "other/other.go"], false, None)
    };
    let external = "\"other.test/lib/v9\"";
    for name in ["_gen.go", ".gen.go"] {
        let file = format!("app/{name}");
        let temp = unbound(external, &[(&file, "package app\n\ntype lib struct{}\n")]);
        assert!(full(temp.path()).is_empty(), "{name}, full load");
        assert!(review(&temp).is_empty(), "{name}, review");
        // Nor does it hide anything when nothing could read it.
        let temp = unbound(external, &[]);
        write_oversize_go_file(temp.path(), &file);
        assert!(full(temp.path()).is_empty(), "unread {name}, full load");
        assert!(review(&temp).is_empty(), "unread {name}, review");
    }
}

#[test]
fn a_dot_import_may_declare_an_exported_qualifier() {
    let other = "package other\n\ntype Lib struct{}\n\nfunc (Lib) F() {}\n";
    let run = |imports: &str, files: &[(&str, &str)]| {
        let app = format!("package app\n\nimport (\n{imports})\n\nfunc A() {{\n\tLib.F()\n}}\n");
        let temp = unbound("\"x\"", &[("app/app.go", &app), ("other/other.go", other)]);
        write_files(temp.path(), files);
        let got = edges(&load_graph(temp.path()), "app/app.go", "Lib.F");
        let mut loaded = vec!["app/app.go", "other/other.go"];
        loaded.extend(
            files
                .iter()
                .map(|(name, _)| *name)
                .filter(|n| !n.starts_with("app/")),
        );
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&loaded)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let review = edges(&built.ctx.cpg.call_graph, "app/app.go", "Lib.F");
        assert_eq!(got, review, "{imports}, review");
        got
    };
    let nameonly = ["other/other.go:5 nameonly"];
    let dot = "\t. \"other.test/v9\"\n";
    assert_eq!(run(dot, &[]), nameonly, "the only import");
    // The path of another import ends with the name, but its package is `extra`: the
    // spelling is no evidence for `extra.F`. An external import of that spelling is none.
    let stem = format!("{dot}\t\"example.test/m/Lib\"\n");
    let extra = ("Lib/x.go", "package extra\n\nfunc F() {}\n");
    let none: [&str; 0] = [];
    assert_eq!(run(&stem, &[extra]), none, "beside another package");
    let external = format!("{dot}\t\"other.test/Lib\"\n");
    assert_eq!(run(&external, &[extra]), none, "beside an external package");
    // The package declares it, and a dot import may not declare it again.
    let own = ("app/b.go", "package app\n\ntype Lib struct{}\n");
    assert_eq!(run(&stem, &[extra, own]), none, "a name of the package");
    assert_eq!(
        run(dot, &[own]),
        ["other/other.go:5 exact"],
        "a name of the package"
    );
}

#[test]
fn a_review_of_a_repository_without_a_module_finds_the_directories_a_full_load_finds() {
    let app = "package app\n\nimport p \"example.test/m/lib\"\n\nfunc A() {\n\tp.F()\n}\n";
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("app/app.go", app),
            ("lib/f.go", "package lib\n\nfunc F() {}\n"),
        ],
    );
    let site = |cg: &crate::call_graph::CallGraph| {
        let site = cg.calls.values().flatten().find(|s| s.callee_name == "F");
        format!("{:?}", cg.resolve_call_site_full(site.unwrap()).drop)
    };
    let cg = load_graph(temp.path());
    assert_eq!(edges(&cg, "app/app.go", "p.F"), ["lib/f.go:3 nameonly"]);
    let review = |files: &[&str]| {
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let cg = &built.ctx.cpg.call_graph;
        (edges(cg, "app/app.go", "p.F"), site(cg))
    };
    let (got, drop) = review(&["app/app.go"]);
    assert!(got.is_empty(), "its target is no graph node");
    assert_eq!(drop, "Some(ImportOutsideGraph)", "but it is known");
    let (got, _) = review(&["app/app.go", "lib/f.go"]);
    assert_eq!(got, ["lib/f.go:3 nameonly"], "control: loaded");
}

/// Without a module every trailing run of an import path is a candidate directory; a regular
/// file at one, or on the way to it, proves that there is none.
#[test]
fn a_regular_file_where_a_directory_would_be_is_no_unread_input() {
    let app = "package app\n\nimport \"net/http\"\n\nfunc A() {\n\thttp.F()\n}\n";
    let decoy = ("alt/http/h.go", "package http\n\nfunc F() {}\n");
    let review = |file: &str| {
        let temp = tempfile::tempdir().unwrap();
        write_files(temp.path(), &[("app/app.go", app), decoy, (file, "text\n")]);
        let loaded = edges(&load_graph(temp.path()), "app/app.go", "http.F");
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&["app/app.go", decoy.0])).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let got = edges(&built.ctx.cpg.call_graph, "app/app.go", "http.F");
        assert_eq!(got, loaded, "{file}: as a full load");
        got
    };
    let none: [&str; 0] = [];
    assert_eq!(review("notes"), none, "control");
    assert_eq!(review("net"), none, "a file on the way");
    assert_eq!(review("http"), none, "a file at the end");
}

#[test]
fn a_local_that_shadows_a_real_import_in_a_damaged_file_is_not_exact() {
    // Known limit: the import is read before the receiver scan, so the local's own method is
    // not among the edges. Without binding facts nothing is Exact and nothing is removed.
    let app = "package app\n\nimport \"example.test/m/lib\"\n\ntype T struct{}\n\nfunc (T) F() {}\n\nfunc A() {\n\tlib := T{}\n\tlib.F()\n}\n\nfunc broken() {\n\tx := := 1\n}\n";
    let temp = repo(&[("app/app.go", app)]);
    assert_eq!(full(temp.path()), NAMEONLY);
}

#[test]
fn a_local_receiver_in_a_damaged_file_is_no_import() {
    // `binding_at` answers nothing for a file with a parse error; the receiver scan does.
    let app = "package app\n\nimport \"other.test/v9\"\n\ntype T struct{}\n\nfunc (T) F() {}\n\nfunc A() {\n\tlib := T{}\n\tlib.F()\n}\n\nfunc broken() {\n\tx := := 1\n}\n";
    let temp = unbound("\"other.test/v9\"", &[("app/app.go", app)]);
    assert_eq!(full(temp.path()), ["app/app.go:7 exact"]);
    // Nothing recovers `lib`, so the package of the import may be meant.
    let app = app
        .replace("\tlib := T{}\n", "")
        .replace("type T struct{}\n\nfunc (T) F() {}\n\n", "");
    write_files(temp.path(), &[("app/app.go", &app)]);
    assert_eq!(full(temp.path()), ["other/other.go:5 nameonly"]);
}

// ---- What a review says of a function outside its graph. ----

#[test]
fn a_function_only_an_unloaded_file_declares_is_outside_the_graph() {
    let g = "package lib\n\nfunc G() {}\n";
    let temp = repo(&[
        ("lib/x.go", g),
        ("lib/f.go", "package lib\n\nfunc F() {}\n"),
    ]);
    let reason = |files: &[&str]| {
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let cg = &built.ctx.cpg.call_graph;
        assert!(edges(cg, "app/app.go", "lib.F").is_empty());
        let mut sites = cg.calls.values().flatten();
        let site = sites.find(|s| s.callee_name == "F").unwrap();
        format!("{:?}", cg.resolve_call_site_full(site).drop)
    };
    assert_eq!(
        reason(&FILES),
        "Some(ImportOutsideGraph)",
        "an unloaded sibling"
    );
    assert_eq!(
        reason(&["app/app.go"]),
        "Some(ImportOutsideGraph)",
        "an unloaded directory"
    );
    std::fs::remove_file(temp.path().join("lib/f.go")).unwrap();
    assert_eq!(
        reason(&FILES),
        "Some(UnknownName)",
        "control: no such function"
    );
    std::fs::remove_dir_all(temp.path().join("lib")).unwrap();
    assert_eq!(
        reason(&["app/app.go"]),
        "Some(UnknownName)",
        "control: no directory"
    );
}

#[test]
fn the_trace_counts_the_published_grades() {
    let sites = |files: &[(&str, &str)], lost: &str| {
        let temp = repo(files);
        if !lost.is_empty() {
            write_oversize_go_file(temp.path(), lost);
        }
        let cg = load_graph(temp.path());
        super::super::import_identity_trace::trace_block(&cg)["sites"].clone()
    };
    let get = |s: &serde_json::Value, key: &str| s[key].as_u64().unwrap();
    // An unproved premise demotes today's Exact edge.
    let doubted = sites(&[], "lib/big.go");
    assert_eq!(get(&doubted, "legacy_exact_demoted"), 1);
    assert_eq!(get(&doubted, "legacy_exact_kept"), 0);
    // A new pool is NameOnly: nothing Exact was added.
    let app = "package app\n\nimport \"example.test/m/v2\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let other = "//go:build other\n\npackage lib\n\nfunc F() {}\n";
    let pool = sites(
        &[
            ("app/app.go", app),
            ("v2/a.go", "package lib\n\nfunc F() {}\n"),
            ("v2/b.go", other),
        ],
        "",
    );
    assert_eq!(get(&pool, "pool_sites"), 1);
    assert_eq!(get(&pool, "exact_added"), 0);
}

// ---- The real cache states. ----

#[test]
fn a_partial_review_hit_binds_the_retained_caller_as_a_cold_build() {
    let temp = repo(&[("lib/y.go", "package lib\n\nfunc G() {}\n")]);
    let cache = tempfile::tempdir().unwrap();
    let state = |root: &Path| {
        let mut opts = ReviewOptions::new(root);
        opts.cache_dir = Some(cache.path().to_path_buf());
        let inputs = load_review_inputs(&opts, &diff(&FILES)).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let manifests = &inputs.scope_graph_inputs.manifest_hashes;
        let key = cpg_cache::compute_topology_key(&hashes, manifests);
        match cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()) {
            CacheResult::Hit(_) => "hit".to_string(),
            CacheResult::PartialHit { changed_files, .. } => format!("partial {changed_files:?}"),
            CacheResult::Miss => "miss".to_string(),
        }
    };
    let warm = || review_with(temp.path(), &FILES, false, Some(cache.path()));
    assert_eq!(state(temp.path()), "miss");
    assert_eq!(warm(), EXACT);
    assert_eq!(state(temp.path()), "hit");
    // The caller is retained; its target moved, then lost the name.
    for (lib, expected) in [
        (
            "package lib\n\nfunc H() {}\n\nfunc F() {}\n",
            &["lib/x.go:5 exact"][..],
        ),
        ("package lib\n\nfunc H() {}\n", &[][..]),
    ] {
        write_files(temp.path(), &[("lib/x.go", lib)]);
        assert_eq!(state(temp.path()), "partial {\"lib/x.go\"}");
        assert_eq!(
            review_with(temp.path(), &FILES, false, None),
            expected,
            "cold"
        );
        assert_eq!(warm(), expected, "partial hit");
        assert_eq!(state(temp.path()), "hit");
        assert_eq!(warm(), expected, "hit");
    }
}
