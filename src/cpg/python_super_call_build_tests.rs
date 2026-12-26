//! Cold, cached, partial, refreshed and diff-scoped builds agree on `super()` calls (#1087).

use super::{CodePropertyGraph, CpgContext, CpgEdge};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::data_flow::VarAccessKind;
use crate::diff::DiffInput;
use crate::languages::Language;
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type Sources = BTreeMap<String, String>;

fn sources(changes: &[(&str, &str)]) -> Sources {
    let mut sources: Sources = [
        ("root.py", "class Root:\n    def go(self, x):\n        return x\n"),
        ("middle.py", "from root import Root\nclass Middle(Root):\n    pass\n"),
        (
            "a.py",
            "from middle import Middle\nclass A(Middle):\n    def go(self, x):\n        super().go(x)\n",
        ),
        (
            "b.py",
            "from root import Root\nclass B(Root):\n    def go(self, x):\n        return x\n",
        ),
        ("x.py", "class X:\n    pass\n"),
        (
            "ab.py",
            "from a import A\nfrom x import X\nclass AB(A, X):\n    pass\n",
        ),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_owned(), text.to_owned()))
    .collect();
    for i in 0..10 {
        sources.insert(format!("extra{i}.py"), "# out of scope\n".into());
    }
    for (path, text) in changes {
        sources.insert((*path).to_owned(), (*text).to_owned());
    }
    sources
}

const DISAGREEING: &str = "from a import A\nfrom b import B\nclass AB(A, B):\n    pass\n";
const MIDDLE_GETS_IT: &str =
    "from root import Root\nclass Middle(Root):\n    def go(self, y):\n        return y\n";
const RENAMED_BASE: &str = "class Root:\n    def go(self, renamed):\n        return renamed\n";

fn parse(sources: &Sources) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, text)| {
            (
                path.clone(),
                ParsedFile::parse(path, text, Language::Python).unwrap(),
            )
        })
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Snapshot {
    /// `(file, line, kind)` of every target of the `super()` call in `a.py`.
    targets: BTreeSet<(String, usize, &'static str)>,
    /// `(file, formal)` the argument of that call flows into.
    formals: BTreeSet<(String, String)>,
}

fn snapshot(cpg: &CodePropertyGraph) -> Snapshot {
    let graph = &cpg.call_graph;
    let targets = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.file == "a.py" && site.callee_name == "go")
        .flat_map(|site| graph.resolve_call_site_binding(site).resolved)
        .map(|r| (r.target.file.clone(), r.target.start_line, r.kind.as_str()))
        .collect();
    let formals = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.file == "a.py" && to.file != "a.py" && to.kind == VarAccessKind::Def)
                .then_some((to.file, to.path.base))
        })
        .collect();
    Snapshot { targets, formals }
}

fn certain(file: &str, line: usize, formal: &str) -> Snapshot {
    Snapshot {
        targets: BTreeSet::from([(file.to_owned(), line, "python_super_call")]),
        formals: BTreeSet::from([(file.to_owned(), formal.to_owned())]),
    }
}

#[test]
fn python_super_call_cached_partial_and_scoped_edits_match_cold() {
    let root = || certain("root.py", 2, "x");
    let edits = [
        // (a) the base changes
        (
            vec![],
            ("root.py", RENAMED_BASE),
            root(),
            certain("root.py", 2, "renamed"),
        ),
        // (b) the middle class gets the method
        (
            vec![],
            ("middle.py", MIDDLE_GETS_IT),
            root(),
            certain("middle.py", 3, "y"),
        ),
        // (c) an unchanged caller loses its target
        (vec![], ("ab.py", DISAGREEING), root(), Snapshot::default()),
        // (d) and gets it back
        (
            vec![("ab.py", DISAGREEING)],
            (
                "ab.py",
                "from a import A\nfrom x import X\nclass AB(A, X):\n    pass\n",
            ),
            Snapshot::default(),
            root(),
        ),
    ];
    for (initial, (path, text), before, after) in edits {
        assert_builds_agree(&sources(&initial), path, text, before, after, true);
    }
}

/// The edit of `path` seen by a cold, a stored, a partial and a diff-scoped build; `a.py`, which
/// holds the call, does not change.
fn assert_builds_agree(
    original: &Sources,
    path: &str,
    text: &str,
    before: Snapshot,
    after: Snapshot,
    caller_in_scope: bool,
) {
    let mut edited = original.clone();
    edited.insert(path.to_owned(), text.to_owned());
    let cache = tempfile::tempdir().unwrap();
    let first = CodePropertyGraph::build(&parse(original));
    assert_eq!(snapshot(&first), before, "{path}: before");
    save_cache(&first, &compute_file_hashes(original), false, cache.path()).unwrap();

    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let cold = CodePropertyGraph::build(&parsed);
    assert_eq!(snapshot(&cold), after, "{path}: cold");
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("{path}: expected a partial hit");
    };
    assert_eq!(changed_files, BTreeSet::from([path.to_owned()]));
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &parsed,
        None,
    );
    assert_eq!(snapshot(&partial), after, "{path}: partial");
    let updated = tempfile::tempdir().unwrap();
    save_cache(&partial, &hashes, false, updated.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, updated.path()) else {
        panic!("{path}: expected a stored hit");
    };
    assert_eq!(snapshot(&stored), after, "{path}: stored");
    let diff = DiffInput::parse_unified_diff(&format!(
        "--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-old\n+new\n"
    ));
    let scoped = CpgContext::build_scoped(&parsed, &diff, None);
    let scope = scoped.scope.as_ref().expect("expected a scoped build");
    assert!(
        scope.scoped_files.contains("a.py") == caller_in_scope && scope.scoped_files.contains(path),
        "{path}: {:?}",
        scope.scoped_files
    );
    // A caller that the scope leaves out has no answer there at all.
    let in_scope = if caller_in_scope { after } else { refused() };
    assert_eq!(snapshot(&scoped.cpg), in_scope, "{path}: scoped");
}

fn write(root: &std::path::Path, sources: &Sources) {
    for (path, text) in sources {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

#[test]
fn python_super_call_refresh_follows_an_added_and_a_removed_subclass() {
    let dir = tempfile::tempdir().unwrap();
    let without = {
        let mut sources = sources(&[]);
        sources.remove("ab.py");
        sources
    };
    write(dir.path(), &without);
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let mut index = NavigationIndex::build(&repo);
    assert_eq!(snapshot(&index.cpg), certain("root.py", 2, "x"));
    let changed = BTreeSet::from(["ab.py".to_owned()]);
    for (subclass, expected) in [
        // (e) the file with `AB` is added
        (Some(DISAGREEING), Snapshot::default()),
        // (f) and removed
        (None, certain("root.py", 2, "x")),
    ] {
        match subclass {
            Some(text) => std::fs::write(dir.path().join("ab.py"), text).unwrap(),
            None => std::fs::remove_file(dir.path().join("ab.py")).unwrap(),
        }
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        index = NavigationIndex::build_incremental_from_previous(&index, &repo, &changed);
        assert_eq!(snapshot(&index.cpg), expected, "{subclass:?}: refreshed");
        let cold = NavigationIndex::build(&repo);
        assert_eq!(snapshot(&cold.cpg), expected, "{subclass:?}: cold");
    }
}

/// The files of one scenario: `a.py` holds the call, the rest is what the case needs.
fn scenario(files: &[(&str, &str)]) -> Sources {
    let mut sources: Sources = files
        .iter()
        .map(|&(path, text)| (path.to_owned(), text.to_owned()))
        .collect();
    for i in 0..10 {
        sources.insert(format!("extra{i}.py"), "# out of scope\n".into());
    }
    sources
}

const ROOT: &str = "class Root:\n    def go(self, x):\n        return x\n";
const PLAIN_LOG: &str = "class Log:\n    pass\n";

fn method_on(header: &str, formal: &str) -> String {
    format!("{header}\n    def go(self, {formal}):\n        return {formal}\n")
}

/// `class A(<bases>)` with the call, after the imports.
fn a(imports: &str, bases: &str) -> String {
    format!("{imports}class A({bases}):\n    def go(self, x):\n        super().go(x)\n")
}

/// `A(Log, Root)`.
fn mixed() -> String {
    a("from log import Log\nfrom root import Root\n", "Log, Root")
}

fn refused() -> Snapshot {
    Snapshot::default()
}

#[test]
fn python_super_order_edits_match_cold() {
    let log_gets_it = method_on("class Log:", "y");
    let left = method_on("from root import Root\nclass L(Root):", "l");
    let right = method_on("from root import Root\nclass R(Root):", "r");
    let mid = "from left import L\nfrom right import R\nclass Mid(L, R):\n    pass\n";
    let swapped = "from left import L\nfrom right import R\nclass Mid(R, L):\n    pass\n";
    let middle = "from log import Log\nfrom root import Root\nclass Middle(Log, Root):\n    pass\n";
    let decorated = "from log import Log\nfrom root import Root\ndef register(c):\n    return c\n@register\nclass Middle(Log, Root):\n    pass\n";
    let x = method_on("from root import Root\nclass X(Root):", "y");
    let a_x = "from a import A\nfrom x import X\nclass AB(A, X):\n    pass\n";
    let x_a = "from a import A\nfrom x import X\nclass AB(X, A):\n    pass\n";
    let generic =
        "from typing import Generic, TypeVar\nT = TypeVar('T')\nclass Top(Generic[T]):\n    pass\n";
    let getitem = "from typing import Generic, TypeVar\nT = TypeVar('T')\nclass Top(Generic[T]):\n    def __class_getitem__(cls, item):\n        return cls\n";
    let base = method_on("from top import Top, T\nclass Base(Top[T]):", "x");
    let generic_a = a("from base import Base\n", "Base[int]");
    // (a) the mixin before the base gets the method
    let files = scenario(&[("root.py", ROOT), ("log.py", PLAIN_LOG), ("a.py", &mixed())]);
    assert_builds_agree(
        &files,
        "log.py",
        &log_gets_it,
        certain("root.py", 2, "x"),
        certain("log.py", 2, "y"),
        true,
    );
    // (b) in another file `Mid(L, R)` becomes `Mid(R, L)`
    let files = scenario(&[
        ("root.py", ROOT),
        ("left.py", &left),
        ("right.py", &right),
        ("mid.py", mid),
        ("a.py", &a("from mid import Mid\n", "Mid")),
    ]);
    assert_builds_agree(
        &files,
        "mid.py",
        swapped,
        certain("left.py", 3, "l"),
        certain("right.py", 3, "r"),
        true,
    );
    // (c) a class of the way gets an unknown decorator, and loses it
    let call = a("from middle import Middle\n", "Middle");
    for (from, to, before, after) in [
        (middle, decorated, certain("root.py", 2, "x"), refused()),
        (decorated, middle, refused(), certain("root.py", 2, "x")),
    ] {
        let files = scenario(&[
            ("root.py", ROOT),
            ("log.py", PLAIN_LOG),
            ("middle.py", from),
            ("a.py", &call),
        ]);
        assert_builds_agree(&files, "middle.py", to, before, after, true);
    }
    // (d) `AB(A, X)` becomes `AB(X, A)`, where `X(Root)` binds the name, and back
    let call = a("from root import Root\n", "Root");
    for (from, to, before, after) in [
        (a_x, x_a, refused(), certain("root.py", 2, "x")),
        (x_a, a_x, certain("root.py", 2, "x"), refused()),
    ] {
        let files = scenario(&[
            ("root.py", ROOT),
            ("x.py", &x),
            ("ab.py", from),
            ("a.py", &call),
        ]);
        assert_builds_agree(&files, "ab.py", to, before, after, true);
    }
    // (e) a class above the holder gets `__class_getitem__`
    let files = scenario(&[
        ("top.py", generic),
        ("base.py", &base),
        ("a.py", &generic_a),
    ]);
    assert_builds_agree(
        &files,
        "top.py",
        getitem,
        certain("base.py", 3, "x"),
        refused(),
        true,
    );
}

/// Edits whose changed file holds no class of the way. `A(Root)` is the call that one base per
/// class already resolved; `A(Log, Root)` reads the method order.
#[test]
fn python_super_write_reexport_and_hierarchy_edits_match_cold() {
    let patched = "import root\ndef other(self, y):\n    return y\nroot.Root.go = other\n";
    for call in [a("from root import Root\n", "Root"), mixed()] {
        // (f) a file without a class replaces the method. Known, on the base of this change as
        // well: the diff-scoped build does not bring the caller in for such a write.
        let files = scenario(&[
            ("root.py", ROOT),
            ("log.py", PLAIN_LOG),
            ("patch.py", "import root\n"),
            ("a.py", &call),
        ]);
        assert_builds_agree(
            &files,
            "patch.py",
            patched,
            certain("root.py", 2, "x"),
            refused(),
            false,
        );
    }
    let two = method_on("class Base:", "z");
    for call in [
        a("from pkg import Base\n", "Base"),
        a("from log import Log\nfrom pkg import Base\n", "Log, Base"),
    ] {
        // (g) the package file that re-exports the base names another class
        let files = scenario(&[
            ("pkg/__init__.py", "from .one import Base\n"),
            ("pkg/one.py", &method_on("class Base:", "x")),
            ("pkg/two.py", &two),
            ("log.py", PLAIN_LOG),
            ("a.py", &call),
        ]);
        assert_builds_agree(
            &files,
            "pkg/__init__.py",
            "from .two import Base\n",
            certain("pkg/one.py", 2, "x"),
            certain("pkg/two.py", 2, "z"),
            true,
        );
    }
    let b = method_on("from root import Root\nclass B(Root):", "y");
    for call in [a("from root import Root\n", "Root"), mixed()] {
        // (h) the subclass that disagreed leaves the hierarchy. Known, on the base of this change
        // as well: after the edit no link leads from `ab.py` to the caller, so the scope is without it.
        let files = scenario(&[
            ("root.py", ROOT),
            ("log.py", PLAIN_LOG),
            ("b.py", &b),
            ("ab.py", DISAGREEING),
            ("a.py", &call),
        ]);
        assert_builds_agree(
            &files,
            "ab.py",
            "from b import B\nclass AB(B):\n    pass\n",
            refused(),
            certain("root.py", 2, "x"),
            false,
        );
    }
}

#[test]
fn python_super_call_refresh_follows_an_added_and_a_removed_base_file() {
    let dir = tempfile::tempdir().unwrap();
    // Without `log.py` the mixin is from outside and comes before the base.
    write(
        dir.path(),
        &scenario(&[("root.py", ROOT), ("a.py", &mixed())]),
    );
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let mut index = NavigationIndex::build(&repo);
    assert_eq!(snapshot(&index.cpg), refused());
    let changed = BTreeSet::from(["log.py".to_owned()]);
    for (log, expected) in [
        (Some(PLAIN_LOG), certain("root.py", 2, "x")),
        (None, refused()),
    ] {
        match log {
            Some(text) => std::fs::write(dir.path().join("log.py"), text).unwrap(),
            None => std::fs::remove_file(dir.path().join("log.py")).unwrap(),
        }
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        index = NavigationIndex::build_incremental_from_previous(&index, &repo, &changed);
        assert_eq!(snapshot(&index.cpg), expected, "{log:?}: refreshed");
        let cold = NavigationIndex::build(&repo);
        assert_eq!(snapshot(&cold.cpg), expected, "{log:?}: cold");
    }
}

/// Base classes through re-exports (#1087): the nine edits of the slice. The calling file `a.py`
/// does not change in any of them.
struct Reexport {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    path: &'static str,
    /// The new text; `None` removes the file.
    text: Option<&'static str>,
    /// `(file, line, formal)` of the certain target.
    before: Option<(&'static str, usize, &'static str)>,
    after: Option<(&'static str, usize, &'static str)>,
}
const A_PKG: &str =
    "from pkg import Base\nclass A(Base):\n    def go(self, x):\n        super().go(x)\n";
const A_TYPES: &str =
    "from pkg.types import Base\nclass A(Base):\n    def go(self, x):\n        super().go(x)\n";
const ONE: &str = "class Base:\n    def go(self, x):\n        return x\n";
const TWO: &str = "class Base:\n    def go(self, z):\n        return z\n";
const STAR_ONE: &str = "from .one import *\n";
const STAR_BOTH: &str = "from .one import *\nfrom .more import *\n";
const MORE: &str = "class More: pass\n";
const OTHER_BASE: &str = "class Base: pass\n";

/// An edit of a file that is there before and after.
const REEXPORT_EDITS: &[Reexport] = &[
    Reexport {
        name: "silent-source-gets-a-class",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_BOTH),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/more.py", MORE),
        ],
        path: "pkg/more.py",
        text: Some(OTHER_BASE),
        before: Some(("pkg/one.py", 2, "x")),
        after: None,
    },
    Reexport {
        name: "silent-source-loses-the-class",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_BOTH),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/more.py", OTHER_BASE),
        ],
        path: "pkg/more.py",
        text: Some(MORE),
        before: None,
        after: Some(("pkg/one.py", 2, "x")),
    },
    Reexport {
        name: "star-names-another-source",
        files: &[
            ("a.py", A_PKG),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/__init__.py", STAR_ONE),
        ],
        path: "pkg/__init__.py",
        text: Some("from .two import *\n"),
        before: Some(("pkg/one.py", 2, "x")),
        after: Some(("pkg/two.py", 2, "z")),
    },
    Reexport {
        name: "plain-module-names-another-source",
        files: &[
            ("a.py", A_TYPES),
            ("pkg/__init__.py", ""),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/types.py", "from .one import Base\n"),
        ],
        path: "pkg/types.py",
        text: Some("from .two import Base\n"),
        before: Some(("pkg/one.py", 2, "x")),
        after: Some(("pkg/two.py", 2, "z")),
    },
    Reexport {
        name: "all-gets-a-metadata-name",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_BOTH),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/more.py", MORE),
        ],
        path: "pkg/more.py",
        text: Some("__all__ = [\"__path__\"]\n"),
        before: Some(("pkg/one.py", 2, "x")),
        after: None,
    },
];

/// A file that appears or goes.
const REEXPORT_LISTINGS: &[Reexport] = &[
    Reexport {
        name: "same-name-module-appears",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_ONE),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
        ],
        path: "pkg/Base.py",
        text: Some(""),
        before: Some(("pkg/one.py", 2, "x")),
        after: None,
    },
    Reexport {
        name: "same-name-module-goes",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_ONE),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/Base.py", ""),
        ],
        path: "pkg/Base.py",
        text: None,
        before: None,
        after: Some(("pkg/one.py", 2, "x")),
    },
    Reexport {
        name: "missing-source-appears",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_BOTH),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
        ],
        path: "pkg/more.py",
        text: Some(MORE),
        before: None,
        after: Some(("pkg/one.py", 2, "x")),
    },
    Reexport {
        name: "source-goes",
        files: &[
            ("a.py", A_PKG),
            ("pkg/__init__.py", STAR_BOTH),
            ("pkg/one.py", ONE),
            ("pkg/two.py", TWO),
            ("pkg/more.py", MORE),
        ],
        path: "pkg/more.py",
        text: None,
        before: Some(("pkg/one.py", 2, "x")),
        after: None,
    },
];

fn expected(target: Option<(&str, usize, &str)>) -> Snapshot {
    target.map_or_else(refused, |(file, line, formal)| certain(file, line, formal))
}

#[test]
fn python_super_reexport_edits_match_cold() {
    assert_eq!(REEXPORT_EDITS.len(), 5);
    for case in REEXPORT_EDITS {
        let text = case.text.expect("an edit keeps the file");
        eprintln!("{}", case.name);
        assert_builds_agree(
            &scenario(case.files),
            case.path,
            text,
            expected(case.before),
            expected(case.after),
            true,
        );
    }
}

/// A stored graph is not used when the list of files changes: the active refresh, the cold build
/// and the diff-scoped build are compared. A unified diff names no deleted file, so for a removed
/// file the diff is of an edit elsewhere, and the caller stays out of the scope (known limit).
#[test]
fn python_super_reexport_added_and_removed_files_match_cold() {
    assert_eq!(REEXPORT_LISTINGS.len(), 4);
    let mut failures = Vec::new();
    for case in REEXPORT_LISTINGS {
        let dir = tempfile::tempdir().unwrap();
        let mut files = scenario(case.files);
        write(dir.path(), &files);
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = NavigationIndex::build(&repo);
        let before = snapshot(&index.cpg);
        let path = case.path;
        match case.text {
            Some(text) => {
                std::fs::write(dir.path().join(path), text).unwrap();
                files.insert(path.to_owned(), text.to_owned());
            }
            None => {
                std::fs::remove_file(dir.path().join(path)).unwrap();
                files.remove(path);
            }
        }
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let changed = BTreeSet::from([path.to_owned()]);
        let refreshed = NavigationIndex::build_incremental_from_previous(&index, &repo, &changed);
        let cold = NavigationIndex::build(&repo);
        let parsed = parse(&files);
        let named = case.text.map_or("extra0.py", |_| path);
        let diff = DiffInput::parse_unified_diff(&format!(
            "--- a/{named}\n+++ b/{named}\n@@ -1 +1 @@\n-old\n+new\n"
        ));
        let scoped = CpgContext::build_scoped(&parsed, &diff, None);
        let scope = scoped.scope.as_ref().expect("expected a scoped build");
        let caller_in_scope = scope.scoped_files.contains("a.py");
        let in_scope = case.text.map_or_else(refused, |_| expected(case.after));
        let got = (
            before,
            snapshot(&refreshed.cpg),
            snapshot(&cold.cpg),
            caller_in_scope,
            snapshot(&scoped.cpg),
        );
        let want = (
            expected(case.before),
            expected(case.after),
            expected(case.after),
            case.text.is_some(),
            in_scope,
        );
        if got != want {
            failures.push(format!("{}: {got:?} != {want:?}", case.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
