//! Which module an instance of a generic type is of (#1257). The repository can hold a module with
//! the import path, and Go takes another copy: by `replace`, `vendor` or `go.work`. So a call
//! that goes through an import is certain only if no file of the caller's module imports another
//! module of the repository. A type of the caller's own package needs no import. What instances
//! are read stands in `generic_type_test.rs`.

use super::call_answers::{answer, reviewed_answer};
use super::element_receiver_test::write;
use super::grouped_package_var_test::review;
use super::test_support::load_graph;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

/// The caller. `Other` has `Hit` too, so the name alone decides nothing. Each function has one call
/// and hands the method on; the value of `x` is the tainted one.
const HOST: &str = "package host\n\nimport \"example.test/dep\"\n\ntype Other struct{}\n\n\
    func (*Other) Hit(s string) {}\n\ntype Mine[E any] struct {\n\tnext *Mine[E]\n\tlib  *dep.Box[E]\n}\n\n\
    func (*Mine[E]) Hit(s string) {\n\tprintln(s)\n}\n\n\
    type Alias = dep.Box[int]\n\ntype OwnAlias = Mine[int]\n\n\
    type Held struct {\n\tbox  dep.Box[int]\n\tlist []*dep.Box[int]\n}\n\n\
    type Outer struct{ dep.Hold }\n\ntype Same = dep.Hold\n\nfunc use(...any) {}\n";
/// The receiver, its type, and whether something on the way is imported.
const CALLS: &[(&str, &str, bool)] = &[
    ("param", "param *dep.Box[int]", true),
    ("alias", "alias Alias", true),
    ("held.box", "held Held", true),
    ("held2.list[0]", "held2 Held", true),
    ("outer.F", "outer Outer", true),
    ("same.F", "same Same", true),
    ("dotted", "dotted Dotted", true),
    ("mine.lib", "mine Mine[int]", true),
    // The copy in the repository writes a type of the caller's package here.
    ("back.Own", "back dep.Hold", true),
    ("back2.Own", "back2 Same", true),
    ("back3.Own", "back3 Outer", true),
    ("back4.Own", "back4 *dep.Gen[int]", true),
    ("back5", "back5 dep.Back", true),
    ("own", "own *Mine[int]", false),
    ("own2.next", "own2 Mine[string]", false),
    ("own3", "own3 OwnAlias", false),
    ("own4[0]", "own4 []Mine[int]", false),
];

/// Known limit: no reader goes through an alias of a plain struct, or through a dot import.
const UNREAD: [&str; 3] = ["same.F", "back2.Own", "dotted"];

fn use_source() -> String {
    let mut text = String::from("package host\n\nimport \"example.test/dep\"\n");
    for (at, (receiver, declared, _)) in CALLS.iter().enumerate() {
        text.push_str(&format!(
            "\nfunc call{at}({declared}) {{\n\tx := \"tainted\"\n\t{receiver}.Hit(x)\n\t\
             use({receiver}.Hit)\n}}\n"
        ));
    }
    text
}

/// Package `dep`, whose types are `Box`, `Hold`, `Gen` and `Back`. `own` is the caller's package,
/// which only the copy that Go does not take can import.
fn dep(own: Option<&str>) -> String {
    let (import, mine) = match own {
        Some(own) => (format!("import host \"{own}\"\n\n"), "host.Mine[int]"),
        None => (String::new(), "Box[int]"),
    };
    format!(
        "package dep\n\n{import}type Box[E any] struct{{ v E }}\n\nfunc (*Box[E]) Hit(s string) {{\n\t\
         println(s)\n}}\n\ntype Hold struct {{\n\tF   Box[int]\n\tOwn *{mine}\n}}\n\n\
         type Gen[E any] struct{{ Own *{mine} }}\n\ntype Back = *{mine}\n"
    )
}

/// What is certain of each call of `CALLS`: its targets, the rows of the method that it hands on,
/// and whether its argument reaches the body of a `Hit` in another place than `Other`.
fn certain(root: &Path, at: &str) -> BTreeSet<&'static str> {
    let repo = Arc::new(prism::repo_loader::load_repo(root).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    let session = NavigationSession { repo, index };
    let graph = load_graph(root);
    let file = format!("{at}use.go");
    let source = std::fs::read_to_string(root.join(&file)).unwrap();
    let mut out = BTreeSet::new();
    for (n, (receiver, ..)) in CALLS.iter().enumerate() {
        let targets = answer(&graph, &source, &file, &format!("{receiver}.Hit(x)")).0;
        let called = targets.iter().any(|t| t.ends_with(" exact"));
        let caller = format!("call{n}");
        let handed = graph
            .go_registrations
            .iter()
            .any(|row| row.enclosing.name == caller && row.target.name == "Hit");
        let line = source[..source.find(&format!("func {caller}(")).unwrap()]
            .lines()
            .count()
            + 2;
        let seed = SeedSpec::Loc {
            file: file.clone(),
            line,
        };
        let walk = taint_reaches(&session, &[seed], None).unwrap();
        let reached = walk.items.iter().any(|item| item.location.file != file);
        assert_eq!(
            (handed, reached),
            (called, called),
            "{receiver}: {targets:?}"
        );
        if called {
            out.insert(*receiver);
        }
    }
    out
}

fn own_calls() -> BTreeSet<&'static str> {
    let own = CALLS.iter().filter(|(.., imported)| !imported);
    own.map(|(receiver, ..)| *receiver).collect()
}

const DOT: &str = "package host\n\nimport . \"example.test/dep\"\n\ntype Dotted = Box[int]\n";
const APP: &str = "module example.test/app\n\ngo 1.22\n\nrequire example.test/dep v1.0.0\n";
const DEV_MOD: &str = "module example.test/dep\n\ngo 1.22\n";

/// `dev` has the module path that the caller requires, and Go takes another copy.
#[test]
fn a_copy_of_the_module_that_go_does_not_take_gives_no_certain_instance() {
    let elsewhere = tempfile::tempdir().unwrap();
    let absolute = format!("example.test/dep => {}", elsewhere.path().display());
    let vendored = ("vendor/example.test/dep/dep.go", "");
    let sub = |to: &'static str| (to, "module example.test/other\n\ngo 1.22\n");
    for (what, at, replace, copy) in [
        ("vendor", "", "", Some(vendored)),
        (
            "relative",
            "",
            "example.test/dep => ./other",
            Some(sub("other")),
        ),
        (
            "relative, below",
            "app/",
            "example.test/dep => ../other",
            Some(sub("other")),
        ),
        (
            "one version, outside",
            "",
            "example.test/dep v1.0.0 => ../outside",
            None,
        ),
        ("absolute", "", absolute.as_str(), None),
        (
            "another path",
            "",
            "example.test/dep => example.test/fork v1.1.0",
            None,
        ),
        ("renamed", "", "example.test/dep => ./dev", Some(vendored)),
        ("go.work", "app/", "", Some(sub("other"))),
    ] {
        let root = tempfile::tempdir().unwrap();
        let top = "module example.test/top\n\ngo 1.22\n";
        let manifest = match replace {
            "" => APP.to_string(),
            replace => format!("{APP}\nreplace {replace}\n"),
        };
        let dev_mod = if what == "renamed" {
            "module example.test/renamed\n\ngo 1.22\n"
        } else {
            DEV_MOD
        };
        let (back, plain) = (dep(Some("example.test/app")), dep(None));
        let source = use_source();
        let path = |name: &str| format!("{at}{name}");
        let mut files = vec![
            (path("host.go"), HOST),
            (path("dot.go"), DOT),
            (path("use.go"), source.as_str()),
            ("dev/go.mod".to_string(), dev_mod),
            ("dev/dep.go".to_string(), back.as_str()),
        ];
        if !at.is_empty() {
            files.push((path("go.mod"), manifest.as_str()));
        }
        match copy {
            Some((file, "")) => files.push((file.to_string(), plain.as_str())),
            Some((dir, module)) => {
                files.push((format!("{dir}/go.mod"), module));
                files.push((format!("{dir}/dep.go"), plain.as_str()));
            }
            None => {}
        }
        if what == "go.work" {
            let work = "go 1.22\n\nuse ./app\n\nreplace example.test/dep => ./other\n";
            files.push(("go.work".to_string(), work));
        }
        let files: Vec<_> = files.iter().map(|(p, s)| (p.as_str(), *s)).collect();
        write(
            root.path(),
            if at.is_empty() { &manifest } else { top },
            &files,
        );
        assert_eq!(certain(root.path(), at), own_calls(), "{what}");
    }
}

/// The same calls with `dep` in the caller's module, which imports no other module.
#[test]
fn a_package_of_the_own_module_gives_certain_instances() {
    let here = |source: &str| source.replace("example.test/dep", "example.test/app/dep");
    let (host, dot, using) = (here(HOST), here(DOT), here(&use_source()));
    let root = tempfile::tempdir().unwrap();
    let dep = dep(None);
    let files = [
        ("host.go", host.as_str()),
        ("dot.go", dot.as_str()),
        ("use.go", using.as_str()),
        ("dep/dep.go", dep.as_str()),
        ("dev/go.mod", DEV_MOD),
        ("dev/dep.go", dep.as_str()),
        ("away/away.go", "package away\n"),
    ];
    let app = "module example.test/app\n\ngo 1.22\n";
    write(root.path(), app, &files);
    let read = |receiver: &&str| !UNREAD.contains(receiver);
    let all: BTreeSet<_> = CALLS.iter().map(|call| call.0).filter(read).collect();
    assert_eq!(certain(root.path(), ""), all);
    // Any file of the module that leads out of it takes the certainty from the imported ones.
    let away = "package away\n\nimport _ \"example.test/dep\"\n";
    std::fs::write(root.path().join("away/away.go"), away).unwrap();
    assert_eq!(certain(root.path(), ""), own_calls());
}

/// The tests outside a package import it, so they follow the rule for imports. Known limit: Go reads
/// the package beside them, whatever the module imports.
#[test]
fn an_outside_test_of_the_own_package_goes_through_an_import() {
    let host = "package host\n\ntype Mine[E any] struct{ v E }\n\nfunc (*Mine[E]) Hit() {}\n";
    let inside = "package host\n\nfunc inner(m *Mine[int]) { m.Hit() }\n";
    let outside = "package host_test\n\nimport \"example.test/app\"\n\n\
        type Mine struct{}\n\nfunc (Mine) Hit() {}\n\nfunc outer(m *host.Mine[int]) { m.Hit() }\n";
    let away = "package away\n\nimport _ \"example.test/dep\"\n";
    for (away, certain) in [("package away\n", true), (away, false)] {
        let root = tempfile::tempdir().unwrap();
        let files = [
            ("host.go", host),
            ("in_test.go", inside),
            ("out_test.go", outside),
            ("away/away.go", away),
            ("dev/go.mod", DEV_MOD),
            ("dev/dep.go", "package dep\n"),
        ];
        write(root.path(), APP, &files);
        let graph = load_graph(root.path());
        let run = ["Mine[E] host.go exact"];
        assert_eq!(answer(&graph, inside, "in_test.go", "m.Hit()").0, run);
        let targets = answer(&graph, outside, "out_test.go", "m.Hit()").0;
        assert_eq!(targets == run, certain, "{targets:?}");
    }
}

/// A package is a directory: one of another module can have the clause of the caller's package.
#[test]
fn a_package_of_the_same_name_is_another_package() {
    let host = "package host\n\nimport dep \"example.test/dep\"\n\ntype Other struct{}\n\n\
        func (Other) Hit() {}\n\ntype Mine[E any] struct{}\n\nfunc (Mine[E]) Hit() {}\n\n\
        func f(theirs dep.Box[int], mine Mine[int]) {\n\ttheirs.Hit()\n\tmine.Hit()\n}\n";
    let dep = "package host\n\ntype Box[E any] struct{}\n\nfunc (Box[E]) Hit() {}\n";
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("host.go", host),
        ("dev/go.mod", DEV_MOD),
        ("dev/dep.go", dep),
    ];
    write(root.path(), APP, &files);
    let graph = load_graph(root.path());
    let theirs = answer(&graph, host, "host.go", "theirs.Hit()").0;
    assert!(theirs.iter().all(|t| !t.ends_with(" exact")), "{theirs:?}");
    let mine = answer(&graph, host, "host.go", "mine.Hit()").0;
    assert_eq!(mine, ["Mine[E] host.go exact"]);
}

/// A review loads a part of the repository. Each import on the way to a type stands in a file that
/// had to be loaded for it, so an unread file elsewhere changes no right answer.
#[test]
fn a_review_of_a_part_of_the_repository_sees_the_imports_on_the_way() {
    let caller = |import: &str| {
        format!(
            "package host\n\nimport \"{import}\"\n\ntype Other struct{{}}\n\n\
             func (*Other) Hit(string) {{}}\n\ntype Mine[E any] struct{{ next *Mine[E] }}\n\n\
             func (*Mine[E]) Hit(string) {{}}\n\n\
             func f(h via.Held, m Mine[int]) {{\n\th.B.Hit(\"\")\n\tm.next.Hit(\"\")\n}}\n"
        )
    };
    let via = |import: &str| {
        format!("package via\n\nimport \"{import}\"\n\ntype Held struct{{ B *dep.Box[int] }}\n")
    };
    let (own, other) = ("example.test/app/dep", "example.test/dep");
    let (caller, dep) = (caller("example.test/app/via"), dep(None));
    for (import, hit) in [
        (own, "Box[E] dep/dep.go exact"),
        (other, "drop ExternalReceiver"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let via = via(import);
        let files = [
            ("host.go", caller.as_str()),
            ("via/via.go", via.as_str()),
            ("dep/dep.go", dep.as_str()),
            ("dev/go.mod", DEV_MOD),
            ("dev/dep.go", dep.as_str()),
            (
                "away/away.go",
                "package away\n\nimport _ \"example.test/dep\"\n",
            ),
        ];
        write(root.path(), APP, &files);
        let ask = |call| {
            let reviewed = ["host.go", "via/via.go", "dep/dep.go", "dev/dep.go"];
            let call = ("host.go", caller.as_str(), call);
            reviewed_answer(root.path(), &reviewed, &["away/away.go"], call).0
        };
        assert_eq!(ask("h.B.Hit(\"\")"), [hit], "{import}");
        assert_eq!(ask("m.next.Hit(\"\")"), ["Mine[E] host.go exact"]);
    }
}

/// What a file says that neither call names: an import that leads out, a `go.mod`, the build
/// constraint of a method, the declarations themselves. Without a cache, scoped or not, after a
/// partial rebuild and from what it stored the answers are the same.
#[test]
fn a_change_elsewhere_is_the_same_cold_stored_and_partial() {
    let caller = "package a\n\nimport \"example/v\"\n\ntype own[E any] struct{ next *own[E] }\n\n\
        func (*own[E]) Run() {}\n\ntype decoy struct{}\n\nfunc (decoy) Run() {}\n\n\
        func f(b *v.Box[int], o own[int]) {\n\tb.Run()\n\to.next.Run()\n}\n";
    let run = "package v\n\nfunc (*Box[K]) Run() {}\n";
    let renamed = run.replace("Run", "Ran");
    let tagged = format!("//go:build special\n\n{run}");
    let away = "package away\n\nimport _ \"example.test/dep\"\n";
    let other_mod = "module example.test/renamed\n\ngo 1.22\n";
    let files = [
        ("a/a.go", caller),
        ("v/v.go", "package v\n\ntype Box[E any] struct{ v E }\n"),
        ("v/run.go", run),
        ("away/away.go", "package away\n"),
        ("dep/go.mod", DEV_MOD),
        ("dep/dep.go", "package dep\n"),
    ];
    let reviewed = ["a/a.go", "v/v.go", "v/run.go", "away/away.go", "dep/dep.go"];
    let (root, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let both = |scoped, cache: Option<&Path>| {
        ["b.Run", "o.next.Run"].map(|call| {
            let targets = review(root.path(), &reviewed, scoped, cache, ("f", call));
            targets.iter().any(|target| target.ends_with(" exact"))
        })
    };
    assert_eq!(both(false, Some(cache.path())), [true, true]);
    for (file, text, imported) in [
        ("away/away.go", away, false),
        ("dep/go.mod", other_mod, true),
        ("dep/go.mod", DEV_MOD, false),
        ("away/away.go", "package away\n", true),
        ("v/run.go", tagged.as_str(), false),
        ("v/run.go", run, true),
        ("v/run.go", renamed.as_str(), false),
        ("v/run.go", run, true),
    ] {
        std::fs::write(root.path().join(file), text).unwrap();
        for scoped in [false, true] {
            assert_eq!(both(scoped, None), [imported, true], "cold {file} {text}");
        }
        for from in ["a rebuild", "the cache"] {
            let stored = both(false, Some(cache.path()));
            assert_eq!(stored, [imported, true], "{from} {file} {text}");
        }
    }
}
