//! The modules that a call through an embedded interface touches (#1257), and what a change
//! elsewhere does to it. Go can take another copy of a module than the one in the repository, by
//! `replace`, `vendor` or `go.work`; within one module it takes the files that are here.

use super::call_answers::{answer, reviewed_answer};
use super::element_receiver_test::write;
use super::embedded_interface_test::{source, API, BOTH, CALLS, NAMED};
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

fn written_hop(copy: &str) {
    use super::call_answers::vet_module;
    let app = "package app
import (\"example.test/dep\"; \"example.test/app/model\")
type X struct{ H dep.H }
func (x X) chain() { x.H.F.Do(\"\") }
type Named struct{ i model.I }
func (x Named) named() { x.i.Do(\"\") }
";
    let model = "package model
type I interface{ Do(string) string; N() }
type T struct{ I }
type Other struct{}
func (Other) Do(s string) string { return s }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}
";
    let hop = "package dep\nimport \"example.test/app/model\"\ntype H struct{ F model.T }";
    let taken = hop.replace("model.T", "model.Other");
    for copy in ["same module", copy] {
        let root = tempfile::tempdir().unwrap();
        let mut source = app.to_string();
        let mut files = vec![("model/model.go", model), ("dep/dep.go", hop)];
        let mut module = APP_MOD.to_string();
        match copy {
            "same module" => {
                module = "module example.test/app\n\ngo 1.22\n".to_string();
                source = source.replace("example.test/dep", "example.test/app/dep");
            }
            "vendor" => files.extend([
                ("dep/go.mod", DEP_MOD),
                ("vendor/example.test/dep/dep.go", taken.as_str()),
                (
                    "vendor/modules.txt",
                    "# example.test/dep v1.0.0\n## explicit; go 1.22\nexample.test/dep\n",
                ),
            ]),
            "replace" => {
                module.push_str("replace example.test/dep => ./testdata/taken\n");
                files.extend([
                    ("dep/go.mod", DEP_MOD),
                    ("testdata/taken/go.mod", DEP_MOD),
                    ("testdata/taken/dep.go", taken.as_str()),
                ]);
            }
            _ => unreachable!(),
        }
        files.push(("app/app.go", &source));
        write(root.path(), &module, &files);
        vet_module(root.path(), &[""]);
        let graph = load_graph(root.path());
        let named = answer(&graph, &source, "app/app.go", "x.i.Do(\"\")").0;
        assert_eq!(named, ["Plain model/model.go exact"]);
        let chain = answer(&graph, &source, "app/app.go", "x.H.F.Do(\"\")").0;
        if copy == "same module" {
            assert_eq!(chain, named);
        } else {
            assert!(
                chain.iter().all(|t| !t.ends_with(" exact")),
                "{copy}: {chain:?}"
            );
        }
    }
}

#[test]
fn written_hop_from_a_vendored_module() {
    written_hop("vendor");
}

#[test]
fn written_hop_from_a_replaced_module() {
    written_hop("replace");
}

#[test]
fn supplier_body_from_another_module() {
    use super::call_answers::vet_module;
    let root = tempfile::tempdir().unwrap();
    let decl = "type I interface{ Do(string) string; N() }\ntype T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}
";
    let dep = "package dep\ntype Decoy struct{}\nfunc (Decoy) Do(s string) string { return s }\nfunc (Decoy) N() {}";
    let taken = dep.replace("Decoy", "Real");
    for copy in ["same module", "vendor"] {
        let root = tempfile::tempdir_in(root.path()).unwrap();
        let app = if copy == "same module" {
            source(
                &["example.test/app/dep"],
                &format!("{decl}var _ I = dep.Decoy{{}}"),
                "I",
            )
        } else {
            source(
                &["example.test/dep"],
                &format!("{decl}var _ I = dep.Real{{}}"),
                "I",
            )
        };
        let mut files = vec![("app/app.go", app.as_str()), ("dep/dep.go", dep)];
        let go_mod = if copy == "same module" {
            "module example.test/app\n\ngo 1.22\n"
        } else {
            files.extend([
                ("dep/go.mod", DEP_MOD),
                ("vendor/example.test/dep/dep.go", taken.as_str()),
                (
                    "vendor/modules.txt",
                    "# example.test/dep v1.0.0\n## explicit; go 1.22\nexample.test/dep\n",
                ),
            ]);
            APP_MOD
        };
        write(root.path(), go_mod, &files);
        vet_module(root.path(), &[""]);
        let graph = load_graph(root.path());
        for call in CALLS {
            let targets = answer(&graph, &app, "app/app.go", call).0;
            if copy == "same module" {
                assert_eq!(
                    targets,
                    ["Decoy dep/dep.go exact", "Plain app/app.go exact"]
                );
            } else {
                // Go takes the vendored `Real`. The package in the repository answers for its
                // own import path in every Go rule, so the call has what the named field has.
                assert_eq!(targets, answer(&graph, &app, "app/app.go", NAMED).0);
                assert!(targets.contains(&"Decoy dep/dep.go exact".to_string()));
            }
        }
    }
}

fn outside_supply(private: bool, app_module: &str, dependency: &str, open: bool) {
    use super::call_answers::vet_module;
    let root = tempfile::tempdir().unwrap();
    let api = "package api\ntype Token struct{}\ntype Seal struct{}\nfunc (Seal) seal() {}\ntype I interface{ Do(string) string; seal() }";
    let api_path = format!("{app_module}/api");
    let ext = format!("package ext\nimport \"{api_path}\"\ntype Base struct{{}}\nfunc (Base) N(api.Token) {{}}\ntype Sealed struct{{ api.Seal }}");
    let module = format!("module {app_module}\n\ngo 1.22\nrequire {dependency} v1.0.0\nreplace {dependency} => ../external\n");
    std::fs::create_dir(root.path().join("external")).unwrap();
    write(
        &root.path().join("external"),
        &format!("module {dependency}\n\ngo 1.22\n"),
        &[("ext.go", &ext)],
    );
    let (interface, declarations, api) = if private {
        (
            "api.I",
            "",
            format!(
                "{api}
type Plain struct{{ Seal }}
func (Plain) Do(s string) string {{ return s }}"
            ),
        )
    } else {
        (
            "I",
            "type I interface{ Do(string) string; N(api.Token) }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N(api.Token) {}",
            api.to_string(),
        )
    };
    for outside in [false, true] {
        let embed = match (private, outside) {
            (_, false) => "*os.File",
            (true, true) => "ext.Sealed",
            (false, true) => "ext.Base",
        };
        let import = if outside { dependency } else { "os" };
        let decl = format!(
            "{declarations}
type T struct{{ {interface} }}
type Hidden struct{{ {embed} }}
func (Hidden) Do(s string) string {{ return s }}
{}",
            if outside {
                format!("var _ {interface} = Hidden{{}}")
            } else {
                String::new()
            }
        );
        let mut app = source(&[&api_path, import], &decl, interface);
        if outside {
            app = app.replace(
                &format!("import \"{import}\""),
                &format!("import ext \"{import}\""),
            );
        }
        let app_root = root.path().join("app");
        std::fs::create_dir_all(&app_root).unwrap();
        write(
            &app_root,
            &module,
            &[("api/api.go", &api), ("app/app.go", &app)],
        );
        vet_module(&app_root, &[""]);
        let graph = load_graph(&app_root);
        for call in CALLS {
            let targets = answer(&graph, &app, "app/app.go", call).0;
            if outside && open {
                assert!(
                    targets.iter().all(|t| !t.ends_with(" exact")),
                    "{call}: {targets:?}"
                );
            } else {
                let file = if private { "api/api.go" } else { "app/app.go" };
                assert_eq!(targets, [format!("Plain {file} exact")], "{call}");
            }
        }
    }
}

#[test]
fn outside_embed_with_repository_type_in_signature() {
    outside_supply(false, "github.com/team/app", "github.com/team/dep", true);
    // Known limit: this different-origin dependency really does import the repository.
    outside_supply(false, "github.com/team/app", "github.com/other/dep", false);
}

#[test]
fn outside_embed_with_repository_private_method() {
    outside_supply(true, "example.test/app", "example.test/dep", true);
}

#[test]
fn an_outside_generic_definition_obeys_the_embed_limit() {
    use super::call_answers::vet_module;
    let decl = "type Token int
type I interface{ Do(string) string; N() }
type T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}
type Hidden iter.Seq[int]
func (Hidden) Do(s string) string { return s }";
    for (decl, open) in [
        (decl.to_string(), true),
        (decl.replace("N()", "N(Token)"), false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let app = source(&["iter"], &decl, "I");
        write(
            root.path(),
            "module example\n\ngo 1.23\n",
            &[("app/app.go", &app)],
        );
        vet_module(root.path(), &[""]);
        let graph = load_graph(root.path());
        let named = answer(&graph, &app, "app/app.go", NAMED).0;
        assert_eq!(named, ["Plain app/app.go exact"]);
        for call in CALLS {
            let targets = answer(&graph, &app, "app/app.go", call).0;
            if open {
                assert!(
                    targets.iter().all(|target| !target.ends_with(" exact")),
                    "{call}: {targets:?}"
                );
            } else {
                assert_eq!(targets, named, "{call}");
            }
        }
    }
}

#[test]
fn workspace_suppliers_need_a_unique_package_path() {
    use super::call_answers::vet_module;
    let decl = "type I interface{ Do(string) string; N() }
type T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}";
    let dep = "package dep
type Server struct{}
func (Server) Do(s string) string { return s }
func (Server) N() {}";
    let app = source(
        &["example.test/dep"],
        &format!("{decl}\nvar _ I = dep.Server{{}}"),
        "I",
    );
    let expect = ["Plain app/app.go exact", "Server dep/dep.go exact"];
    for duplicate in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let mut files = vec![
            ("app/app.go", app.as_str()),
            ("dep/go.mod", DEP_MOD),
            ("dep/dep.go", dep),
        ];
        if duplicate {
            files.extend([("copy/go.mod", DEP_MOD), ("copy/dep.go", dep)]);
        }
        files.push(("go.work", "go 1.22\n\nuse (\n.\n./dep\n)\n"));
        let module = format!("{APP_MOD}replace example.test/dep => ./dep\n");
        write(root.path(), &module, &files);
        vet_module(root.path(), &[""]);
        let graph = load_graph(root.path());
        if !duplicate {
            assert_eq!(answer(&graph, &app, "app/app.go", NAMED).0, expect);
        }
        for call in CALLS {
            let actual = answer(&graph, &app, "app/app.go", call).0;
            if duplicate {
                assert!(
                    actual.iter().all(|hit| !hit.ends_with(" exact")),
                    "{call}: {actual:?}"
                );
            } else {
                assert_eq!(actual, expect, "{call}");
            }
        }
    }
}

#[test]
fn a_requirement_from_another_module_keeps_the_call_open() {
    use super::call_answers::vet_module;
    let root = tempfile::tempdir().unwrap();
    let app = source(
        &["example.test/dep"],
        "type I interface{ Do(string) string; dep.Companion }
type T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}
var _ I = Plain{}",
        "I",
    );
    write(
        root.path(),
        &format!("{APP_MOD}replace example.test/dep => ./dep\n"),
        &[
            ("app/app.go", &app),
            ("dep/go.mod", DEP_MOD),
            ("dep/dep.go", "package dep\ntype Companion interface{ N() }"),
            ("go.work", "go 1.22\n\nuse (\n.\n./dep\n)\n"),
        ],
    );
    vet_module(root.path(), &[""]);
    let graph = load_graph(root.path());
    assert_eq!(
        answer(&graph, &app, "app/app.go", NAMED).0,
        ["Plain app/app.go exact"]
    );
    for call in CALLS {
        let targets = answer(&graph, &app, "app/app.go", call).0;
        assert!(
            targets.iter().all(|target| !target.ends_with(" exact")),
            "{call}: {targets:?}"
        );
    }
}

#[test]
fn partial_reads_change_elsewhere_cold_stored_and_partial() {
    use super::call_answers::vet_module;
    let decl = "type I interface{ Do(string) string; Name() string }
type T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) Name() string { return \"\" }
type Base struct{}
func (Base) Do(s string) string { return s }
type Hidden struct{ *os.File }
type Alias = Hidden
";
    let app = source(&["os"], decl, "I");
    let empty = "package app";
    let local = "package app\nimport \"os\"\nfunc get() I { type Local struct{ Base; *os.File }; return Local{} }";
    let alias = "package app\nfunc (Alias) Do(s string) string { return s }\nvar _ I = Hidden{}";
    let body = "package app\nfunc (Hidden) Do(s string) string { return s }";
    let override_method = "package app\nfunc (Hidden) Name() int { return 0 }";
    let tagged = format!("//go:build special\n\n{override_method}");
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let files = ["app/app.go", "app/more.go", "app/override.go"];
    write(
        root.path(),
        "module example\n\ngo 1.22\n",
        &[(files[0], &app), (files[1], empty), (files[2], empty)],
    );
    use prism::api::{build_context, load_review_inputs, ReviewOptions};
    use prism::cpg_cache::{self, CacheResult};
    let diff = serde_json::json!({
        "files": files.map(|file| serde_json::json!({
            "file_path": file, "modify_type": "Modified", "diff_lines": [1]
        }))
    })
    .to_string();
    let cold_opts = ReviewOptions::new(root.path());
    let mut cached_opts = ReviewOptions::new(root.path());
    cached_opts.cache_dir = Some(cache.path().to_path_buf());
    let mut failures = Vec::new();
    let mut check = |case, open| {
        vet_module(root.path(), &["", "special"]);
        let inputs = load_review_inputs(&cached_opts, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        if case != "initial" {
            assert!(matches!(load(), CacheResult::PartialHit { .. }), "{case}");
        }
        let answers = |options| {
            let built = build_context(&inputs, options).unwrap();
            CALLS.map(|call| answer(&built.ctx.cpg.call_graph, &app, files[0], call).0)
        };
        let cold = answers(&cold_opts);
        let partial = answers(&cached_opts);
        assert!(matches!(load(), CacheResult::Hit(_)), "{case}");
        let stored = answers(&cached_opts);
        if cold != partial
            || cold != stored
            || cold
                .iter()
                .any(|targets| targets.iter().any(|target| target.ends_with(" exact")) == open)
        {
            failures.push((case, cold, partial, stored));
        }
    };
    check("initial", false);
    for (case, file, added, removed) in [
        ("local", files[1], local, empty),
        ("alias", files[1], alias, empty),
        (
            "tagged override",
            files[2],
            tagged.as_str(),
            override_method,
        ),
    ] {
        if file == files[2] {
            std::fs::write(root.path().join(files[2]), override_method).unwrap();
            std::fs::write(root.path().join(files[1]), body).unwrap();
            check("unconditional override", false);
        }
        std::fs::write(root.path().join(file), added).unwrap();
        check(case, true);
        std::fs::write(root.path().join(file), removed).unwrap();
        check(case, false);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_signature_path_does_not_name_a_directory_by_its_tail() {
    use super::call_answers::vet_module;
    let interface = "type I interface{ Do(string) string; ModTime() Stamp }
type T struct{ I }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) ModTime() Stamp { return Stamp{} }
type Hidden struct{ os.FileInfo }
func (Hidden) Do(s string) string { return s }
";
    for (stamp, open) in [
        ("type Stamp time.Time", false),
        ("type Stamp = time.Time\nvar _ I = Hidden{}", true),
    ] {
        let root = tempfile::tempdir().unwrap();
        let app_root = root.path().join("mod");
        std::fs::create_dir(&app_root).unwrap();
        let app = source(&["os", "time"], &format!("{interface}{stamp}"), "I");
        write(
            &app_root,
            "module example\n\ngo 1.22\n",
            &[("app/app.go", &app)],
        );
        std::fs::create_dir(root.path().join("time")).unwrap();
        std::fs::write(
            root.path().join("time/time.go"),
            "package time\ntype Time struct{}",
        )
        .unwrap();
        vet_module(&app_root, &[""]);
        let graph = load_graph(root.path());
        for call in CALLS {
            let targets = answer(&graph, &app, "mod/app/app.go", call).0;
            if open {
                assert!(
                    targets.iter().all(|target| !target.ends_with(" exact")),
                    "{call}: {targets:?}"
                );
            } else {
                assert_eq!(targets, ["Plain mod/app/app.go exact"], "{call}");
            }
        }
    }
}
