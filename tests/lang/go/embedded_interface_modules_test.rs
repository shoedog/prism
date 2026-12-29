//! The modules that a call through an embedded interface touches (#1257), and what a change
//! elsewhere does to it. Go can take another copy of a module than the one in the repository, by
//! `replace`, `vendor` or `go.work`; within one module it takes the files that are here.

use super::call_answers::{answer, reviewed_answer};
use super::element_receiver_test::write;
use super::embedded_interface_test::{source, API, BOTH, CALLS};
use super::grouped_package_var_test::review;
use super::test_support::load_graph;
use std::path::Path;

const APP_MOD: &str = "module example.test/app\n\ngo 1.22\n\nrequire example.test/dep v1.0.0\n";
const DEP_MOD: &str = "module example.test/dep\n\ngo 1.22\n";
/// The copy that Go takes has one method more in the interface, so `Good` is no implementer.
const TAKEN: &str = "package api\n\ntype Doer interface {\n\tDo(s string) string\n\tSeal()\n}\n\n\
    type Good struct{}\n\nfunc (Good) Do(s string) string { return s }\n";

fn certain(root: &Path, file: &str, source: &str) -> [bool; 3] {
    let graph = load_graph(root);
    CALLS.map(|call| {
        answer(&graph, source, file, call).0 == BOTH.map(|t| t.replace("api/api.go", &api_of(file)))
    })
}

fn api_of(file: &str) -> String {
    let module = file.strip_suffix("app/app.go").expect("the caller");
    format!("{module}api/api.go")
}

/// The interface, or the struct that embeds it, comes from another module of the repository.
#[test]
fn another_module_gives_no_certain_target() {
    let interface = source(
        &["example.test/dep/api"],
        "type T struct{ api.Doer }",
        "api.Doer",
    );
    let of_struct = interface
        .replace(
            "import \"example.test/dep/api\"",
            "import \"example.test/dep/api\"\nimport \"example.test/dep/mid\"",
        )
        .replace("type T struct{ api.Doer }", "type T struct{ mid.Mid }");
    let mid = "package mid\n\nimport \"example.test/dep/api\"\n\ntype Mid struct{ api.Doer }\n";
    let replace = format!("{APP_MOD}\nreplace example.test/dep => ./other\n");
    let work = "go 1.22\n\nuse (\n\t.\n\t./dep\n)\n";
    for source in [&interface, &of_struct] {
        for (what, go_mod, more) in [
            ("no other copy", APP_MOD, None),
            (
                "replace",
                replace.as_str(),
                Some(("other/api/api.go", TAKEN)),
            ),
            (
                "vendor",
                APP_MOD,
                Some(("vendor/example.test/dep/api/api.go", TAKEN)),
            ),
            ("go.work", APP_MOD, Some(("go.work", work))),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut files = vec![
                ("app/app.go", source.as_str()),
                ("dep/go.mod", DEP_MOD),
                ("dep/api/api.go", API),
                ("dep/mid/mid.go", mid),
            ];
            files.extend(more);
            if what == "replace" {
                files.push(("other/go.mod", DEP_MOD));
            }
            write(root.path(), go_mod, &files);
            let graph = load_graph(root.path());
            for call in CALLS {
                let targets = answer(&graph, source, "app/app.go", call).0;
                assert!(
                    targets.iter().all(|t| !t.ends_with(" exact")),
                    "{what} {call}: {targets:?}"
                );
            }
        }
    }
}

/// Within one module the others do not matter: not one that a package of it imports from, and not the
/// root's when all stands in a nested one that `go.work` uses. Known limit: the promotion snapshot
/// reads no import in a nested module that no `go.work` uses.
#[test]
fn one_module_of_several() {
    let away = "package away\n\nimport _ \"example.test/dep/api\"\n";
    let other = "package api\n\ntype Other struct{}\n";
    let decl = "type T struct{ api.Doer }";
    let own = source(&["example.test/app/api"], decl, "api.Doer");
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("app/app.go", own.as_str()),
        ("api/api.go", API),
        ("away/away.go", away),
        ("dep/go.mod", DEP_MOD),
        ("dep/api/api.go", other),
    ];
    write(root.path(), APP_MOD, &files);
    assert_eq!(certain(root.path(), "app/app.go", &own), [true; 3]);

    let nested = source(&["example.test/dep/api"], decl, "api.Doer");
    let work = "go 1.22\n\nuse (\n\t.\n\t./dep\n)\n";
    for (more, answered) in [(Some(("go.work", work)), true), (None, false)] {
        let root = tempfile::tempdir().unwrap();
        let mut files = vec![
            ("top.go", "package top\n"),
            ("dep/go.mod", DEP_MOD),
            ("dep/api/api.go", API),
            ("dep/app/app.go", nested.as_str()),
        ];
        files.extend(more);
        write(root.path(), APP_MOD, &files);
        assert_eq!(
            certain(root.path(), "dep/app/app.go", &nested),
            [answered; 3]
        );
    }
}

/// A review that did not load a file of the struct on the way does not know the method set.
#[test]
fn a_review_without_a_file_of_the_way() {
    let source = source(
        &["example.test/app/mid", "example.test/app/api"],
        "type T struct{ mid.Mid }",
        "api.Doer",
    );
    let mid = "package mid\n\nimport \"example.test/app/api\"\n\ntype Mid struct{ api.Doer }\n";
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("app/app.go", source.as_str()),
        ("api/api.go", API),
        ("mid/mid.go", mid),
        ("mid/more.go", "package mid\n\nfunc (Mid) Else() {}\n"),
    ];
    write(root.path(), "module example.test/app\n\ngo 1.22\n", &files);
    let all = ["app/app.go", "api/api.go", "mid/mid.go", "mid/more.go"];
    for (reviewed, answered) in [(&all[..], true), (&all[..3], false)] {
        for call in CALLS {
            let call = ("app/app.go", source.as_str(), call);
            let targets = reviewed_answer(root.path(), reviewed, &["mid/more.go"], call).0;
            assert_eq!(targets == BOTH, answered, "{call:?}: {targets:?}");
        }
    }
}

/// The same for an embed that stands above the interface and could have the method.
#[test]
fn a_review_without_a_file_of_an_embed_above() {
    let imports = ["example.test/app/api", "example.test/app/side"];
    let decl = "type T struct {\n\tside.Side\n\tMid\n}\n\ntype Mid struct{ api.Doer }";
    let source = source(&imports, decl, "api.Doer");
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("app/app.go", source.as_str()),
        ("api/api.go", API),
        ("side/side.go", "package side\n\ntype Side struct{}\n"),
        ("side/more.go", "package side\n\nfunc (Side) Else() {}\n"),
    ];
    write(root.path(), "module example.test/app\n\ngo 1.22\n", &files);
    let all = ["app/app.go", "api/api.go", "side/side.go", "side/more.go"];
    for (reviewed, answered) in [(&all[..], true), (&all[..3], false)] {
        for call in CALLS {
            let call = ("app/app.go", source.as_str(), call);
            let targets = reviewed_answer(root.path(), reviewed, &["side/more.go"], call).0;
            assert_eq!(targets == BOTH, answered, "{call:?}: {targets:?}");
        }
    }
}

/// What a file says that none of the calls names: a method of the struct on the way, the interface,
/// an implementer, a generic one, a build tag, a `go.mod`. Without a cache, after a partial rebuild
/// and from what it stored the answers are the same. Known limit: the promotion snapshot of a review
/// with `--scoped-cpg` reads no `go.mod`, so an embed that an import names is unread in it.
#[test]
fn a_change_elsewhere_is_the_same_cold_stored_and_partial() {
    let app = "package app\n\nimport \"example/mid\"\n\ntype T struct{ mid.Mid }\n\n\
        func (x *T) own() { x.Do(\"\") }\n\ntype one struct{ f mid.Mid }\n\nfunc (x *one) field() { x.f.Do(\"\") }\n";
    let mid = "package mid\n\nimport \"example/api\"\n\ntype Mid struct{ api.Doer }\n";
    let nearer = format!("{mid}\nfunc (Mid) Do(string) string {{ return \"\" }}\n");
    let tagged = format!("//go:build special\n\n{mid}");
    let more =
        "package more\n\ntype More struct{}\n\nfunc (More) Do(string) string { return \"\" }\n";
    let lost = more.replace("Do(", "Did(");
    let generic = more
        .replace("(More)", "(More[E])")
        .replace("More struct", "More[E any] struct");
    let sealed = API.replace("Do(s string) string }", "Do(s string) string; Seal() }");
    let nested = "module example/mid\n\ngo 1.22\n";
    let files = [
        ("app/app.go", app),
        ("api/api.go", API),
        ("mid/mid.go", mid),
        ("more/more.go", more),
        ("mid/go.mod.off", ""),
    ];
    let reviewed = ["app/app.go", "api/api.go", "mid/mid.go", "more/more.go"];
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let both = |scoped, cache: Option<&Path>| {
        [("own", "x.Do"), ("field", "x.f.Do")].map(|call| {
            let targets = review(root.path(), &reviewed, scoped, cache, call);
            // The nearer method of the struct is no question of this rule.
            targets
                .iter()
                .filter(|target| target.ends_with(" exact") && !target.starts_with("mid/"))
                .count()
        })
    };
    assert_eq!(both(false, Some(cache.path())), [3, 3]);
    for (file, text, expected) in [
        ("mid/mid.go", nearer.as_str(), 0),
        ("mid/mid.go", mid, 3),
        ("mid/mid.go", tagged.as_str(), 0),
        ("mid/mid.go", mid, 3),
        ("more/more.go", lost.as_str(), 2),
        ("more/more.go", generic.as_str(), 0),
        ("more/more.go", more, 3),
        ("api/api.go", sealed.as_str(), 0),
        ("api/api.go", API, 3),
        ("mid/go.mod", nested, 0),
    ] {
        std::fs::write(root.path().join(file), text).unwrap();
        assert_eq!(both(false, None), [expected; 2], "cold: {file} {text}");
        assert_eq!(both(true, None), [0; 2], "scoped: {file} {text}");
        for from in ["a rebuild", "the cache"] {
            assert_eq!(
                both(false, Some(cache.path())),
                [expected; 2],
                "{from}: {file} {text}"
            );
        }
    }
}

/// Without an import on the way a scoped review has the answers of a full one.
#[test]
fn a_scoped_review_of_one_package() {
    let decl = "type Doer interface{ Do(s string) string }\n\ntype T struct{ Doer }\n\n\
        type Good struct{}\n\nfunc (Good) Do(s string) string { return s }";
    let source = source(&[], decl, "Doer");
    let generic =
        "package app\n\ntype G[E any] struct{}\n\nfunc (G[E]) Do(s string) string { return s }\n";
    let root = tempfile::tempdir().unwrap();
    for (more, answered) in [("package app\n", 1), (generic, 0)] {
        let files = [("app/app.go", source.as_str()), ("app/more.go", more)];
        write(root.path(), "module example\n\ngo 1.22\n", &files);
        for scoped in [false, true] {
            for (caller, call) in [("own", "x.Do"), ("call", "x.f.Do")] {
                let files = ["app/app.go", "app/more.go"];
                let targets = review(root.path(), &files, scoped, None, (caller, call));
                let exact = targets.iter().filter(|target| target.ends_with(" exact"));
                assert_eq!(exact.count(), answered, "{call} {scoped}: {targets:?}");
            }
        }
    }
}
