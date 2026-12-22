//! Review round 1 of #1106: every example the two reviews raised keeps main's outcome (#1087).
//! Sol's findings 1 to 6 and Sonnet's finding 1 each have a row; partial repository views
//! (a scoped build, a review over the diff's files, a loader-skipped module) keep main too.

use super::bare_import_tests::{exact, keeps_main, outcome, sources};
use crate::call_graph::CallGraph;
use crate::resolution::{DropReason, ResolutionKind};

// --- Sol 1: a module variable bound to a repository function. ---

#[test]
fn sol1_a_module_variable_holding_a_migration_function_keeps_main() {
    let files = sources(&[
        ("mig/m1.py", "def upgrade_slice(s):\n    return s\n"),
        (
            "tests/test_m1.py",
            "import importlib\n\nmod = importlib.import_module('mig.m1')\n\
             upgrade_slice = mod.upgrade_slice\n\n\n\
             def test_it():\n    upgrade_slice(1)  # row:module-value\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "tests/test_m1.py", "upgrade_slice(1)"),
        exact(
            &files,
            "mig/m1.py",
            "def upgrade_slice",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn sol1_a_global_installed_callable_keeps_main() {
    let files = sources(&[
        (
            "pkg/termui.py",
            "_getchar = None\n\n\ndef getchar(echo=False):\n    global _getchar\n\
             \x20   if _getchar is None:\n        from ._impl import getchar as f\n\
             \x20       _getchar = f\n    return _getchar(echo)  # row:getchar\n",
        ),
        ("pkg/_impl.py", "def getchar(echo):\n    return ''\n"),
        ("pkg/testing.py", "def _getchar(echo):\n    return 'A'\n"),
    ]);
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "pkg/termui.py", "_getchar(echo)"),
        exact(
            &files,
            "pkg/testing.py",
            "def _getchar",
            ResolutionKind::FreeSingle
        )
    );
}

// --- Sol 2: a renamed import never adds an edge. ---

fn renamed() -> std::collections::BTreeMap<String, crate::ast::ParsedFile> {
    sources(&[
        ("worker.py", "def f(x):\n    return x\n"),
        (
            "app/twice.py",
            "def root():\n    from worker import f as h\n    from math import sqrt as h\n\
             \x20   return h(9)  # row:renamed-twice\n",
        ),
        (
            "app/rebound.py",
            "from worker import f as h\nh = len\n\n\ndef run():\n    return h(1)  # row:rebound\n",
        ),
        (
            "app/typing_only.py",
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from worker import f as g\n\n\n\
             def run():\n    return g(1)  # row:type-checking\n",
        ),
        (
            "app/classcomp.py",
            "def build():\n    class Holder:\n        from worker import f as h\n\
             \x20       vals = [h(x) for x in range(3)]\n\n    return Holder\n",
        ),
        ("lenmod.py", "def lf(x):\n    return x\n\n\nlf = len\n"),
        (
            "app/uselen.py",
            "from lenmod import lf\n\n\ndef run():\n    return lf([1])  # row:exporter-rebound\n",
        ),
        ("pkgall/__init__.py", "from .core import *\n"),
        (
            "pkgall/core.py",
            "__all__ = []\n\n\ndef hidden():\n    return 1\n",
        ),
        (
            "app/useall.py",
            "from pkgall import hidden\n\n\ndef run():\n    return hidden()  # row:all-empty\n",
        ),
    ])
}

#[test]
fn sol2_a_name_imported_twice_under_one_alias_gets_no_new_edge() {
    let files = renamed();
    let graph = CallGraph::build(&files);
    let head = keeps_main(&graph, &files, "app/twice.py", "h(9)");
    assert!(
        head.iter().flatten().all(|edge| edge.0 != "worker.py"),
        "{head:?}"
    );
}

#[test]
fn sol2_rebound_type_checking_and_class_body_renamed_imports_keep_main() {
    let files = renamed();
    let graph = CallGraph::build(&files);
    let _ = keeps_main(&graph, &files, "app/rebound.py", "h(1)");
    let _ = keeps_main(&graph, &files, "app/typing_only.py", "g(1)");
    let _ = keeps_main(&graph, &files, "app/classcomp.py", "h(x)");
}

#[test]
fn sol2_an_exporter_rebinding_and_an_empty_all_keep_main() {
    let files = renamed();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/uselen.py", "lf([1])"),
        exact(&files, "lenmod.py", "def lf", ResolutionKind::FreeSingle)
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/useall.py", "hidden()"),
        exact(
            &files,
            "pkgall/core.py",
            "def hidden",
            ResolutionKind::FreeSingle
        )
    );
}

// --- Sol 3: evidence is per site, never per target. ---

#[test]
fn sol3_a_reexport_beside_an_unrelated_def_and_a_conditional_import_keep_main() {
    let files = sources(&[
        ("pkg3/__init__.py", "from .impl import f3\n"),
        ("pkg3/impl.py", "def f3():\n    return 1\n"),
        ("other3.py", "def f3():\n    return 2\n"),
        (
            "app/use3.py",
            "from pkg3 import f3\n\n\ndef run():\n    return f3()  # row:per-target\n",
        ),
        ("ca.py", "def fc():\n    return 1\n"),
        ("cb.py", "def gc():\n    return 2\n"),
        (
            "app/cond.py",
            "try:\n    from ca import fc\nexcept ImportError:\n    from cb import gc as fc\n\n\n\
             def run():\n    return fc()  # row:conditional\n",
        ),
        ("json.py", "def loads(s):\n    return s\n"),
        ("pkg/sub/json.py", "def loads(s):\n    return 'bait'\n"),
        (
            "app/use.py",
            "from json import loads\n\n\ndef use(s):\n    return loads(s)  # row:json-pool\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    let per_target = keeps_main(&graph, &files, "app/use3.py", "f3()").unwrap();
    assert_eq!(per_target.len(), 2, "{per_target:?}");
    let _ = keeps_main(&graph, &files, "app/cond.py", "fc()");
    let pool = keeps_main(&graph, &files, "app/use.py", "loads(s)").unwrap();
    assert_eq!(pool.len(), 2, "{pool:?}");
}

// --- Sol 4 and Sonnet 1: module paths match at any depth. ---

#[test]
fn sol4_and_sonnet1_modules_named_like_the_standard_library_keep_main_at_any_depth() {
    let files = sources(&[
        ("src/calendar.py", "def month_name():\n    return ''\n"),
        (
            "app/run.py",
            "from calendar import month_name\n\n\ndef run():\n    return month_name()  # row:src-calendar\n",
        ),
        ("backend/profile/__init__.py", ""),
        ("backend/profile/utils.py", "def pf():\n    return 1\n"),
        (
            "backend/app/views.py",
            "from profile.utils import pf\n\n\ndef view():\n    return pf()  # row:stdlib-named-package\n",
        ),
        ("sys.py", "def exit(code):\n    return code\n"),
        (
            "app/quit.py",
            "from sys import exit as quit_\n\n\ndef run():\n    return quit_(0)  # row:root-sys\n",
        ),
        ("pkg4/worker.py", "from math import sqrt as work\n"),
        ("fixtures/pkg4/worker.py", "def work(x):\n    return x\n"),
        (
            "app/w.py",
            "from pkg4.worker import work as invoke\n\n\ndef run():\n    return invoke(4)  # row:fixture-shadow\n",
        ),
        ("tools/utils.py", "def uf():\n    return 1\n"),
        (
            "app/u.py",
            "from utils import uf as ug\n\n\ndef run():\n    return ug()  # row:renamed-stem\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    assert!(keeps_main(&graph, &files, "app/run.py", "month_name()").is_ok());
    assert_eq!(
        keeps_main(&graph, &files, "backend/app/views.py", "pf()"),
        exact(
            &files,
            "backend/profile/utils.py",
            "def pf",
            ResolutionKind::FreeSingle
        )
    );
    let _ = keeps_main(&graph, &files, "app/quit.py", "quit_(0)");
    let _ = keeps_main(&graph, &files, "app/w.py", "invoke(4)");
    let _ = keeps_main(&graph, &files, "app/u.py", "ug()");
}

// --- Sol 5 and Sonnet 2: imports the re-export walk and binding collection dropped. ---

#[test]
fn sol5_global_nonlocal_spaced_class_and_match_bindings_keep_main() {
    let files = sources(&[
        ("pkg/__init__.py", ""),
        ("pkg/impl.py", "def helper(x):\n    return x\n"),
        (
            "app/glob.py",
            "def setup():\n    global helper\n    from pkg.impl import helper\n\n\n\
             def use(x):\n    return helper(x)  # row:global-import\n",
        ),
        (
            "app/cell.py",
            "def outer():\n    helper = None\n\n    def install():\n        nonlocal helper\n\
             \x20       from pkg.impl import helper\n\n    install()\n    return helper(1)  # row:nonlocal\n",
        ),
        (
            "app/spaced.py",
            "def run(x):\n    from pkg . impl import helper\n    return helper(x)  # row:spaced\n",
        ),
        ("klib.py", "class K:\n    pass\n"),
        ("kother.py", "def K():\n    return 1\n"),
        (
            "app/k.py",
            "from klib import K\n\n\ndef run():\n    return K()  # row:class-import\n",
        ),
        (
            "mmod.py",
            "import sys\nmatch sys.platform:\n    case 'linux':\n        def mfn():\n            return 1\n\
             \x20   case _:\n        def mfn():\n            return 2\n",
        ),
        (
            "app/m.py",
            "from mmod import mfn\n\n\ndef run():\n    return mfn()  # row:match-def\n",
        ),
        ("pkgb/__init__.py", "from . import core\nhelper_b = core.helper_b\n"),
        ("pkgb/core.py", "def helper_b():\n    return 1\n"),
        (
            "app/b.py",
            "from pkgb import helper_b\n\n\ndef run():\n    return helper_b()  # row:assigned-reexport\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    let helper = exact(
        &files,
        "pkg/impl.py",
        "def helper",
        ResolutionKind::FreeSingle,
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/glob.py", "helper(x)"),
        helper
    );
    let _ = keeps_main(&graph, &files, "app/cell.py", "helper(1)");
    assert_eq!(
        keeps_main(&graph, &files, "app/spaced.py", "helper(x)"),
        helper
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/k.py", "K()"),
        exact(&files, "kother.py", "def K", ResolutionKind::FreeSingle)
    );
    assert!(keeps_main(&graph, &files, "app/m.py", "mfn()").is_ok());
    assert_eq!(
        keeps_main(&graph, &files, "app/b.py", "helper_b()"),
        exact(
            &files,
            "pkgb/core.py",
            "def helper_b",
            ResolutionKind::FreeSingle
        )
    );
}

// --- Sol 6: partial repository views judge module paths against the whole repository. ---

fn scoped_repo() -> std::collections::BTreeMap<String, crate::ast::ParsedFile> {
    let mut rows = vec![
        (
            "app.py".to_string(),
            "from pkg import f\nfrom pkg import f as g\nfrom datetime import date\n\n\n\
             def use():\n    return f() + g() + date()  # row:scoped\n"
                .to_string(),
        ),
        ("pkg/__init__.py".into(), "from .impl import f\n".into()),
        ("pkg/impl.py".into(), "def f():\n    return 1\n".into()),
        ("lib/dates.py".into(), "def date():\n    return 0\n".into()),
    ];
    for i in 0..8 {
        rows.push((
            format!("unrelated/u{i}.py"),
            format!("def u{i}():\n    return {i}\n"),
        ));
    }
    let rows: Vec<(&str, &str)> = rows.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    sources(&rows)
}

#[test]
fn sol6_a_scoped_build_keeps_main_and_agrees_with_the_full_build() {
    let files = scoped_repo();
    let diff = crate::diff::DiffInput {
        files: vec![crate::diff::DiffInfo {
            file_path: "app.py".into(),
            modify_type: crate::diff::ModifyType::Modified,
            diff_lines: std::collections::BTreeSet::from([7]),
        }],
    };
    let ctx = crate::cpg::CpgContext::build_scoped(&files, &diff, None);
    let scope = &ctx.scope.as_ref().expect("a scoped build").scoped_files;
    assert!(!scope.contains("pkg/__init__.py"), "{scope:?}");
    let scoped = &ctx.cpg.call_graph;
    let full = CallGraph::build(&files);
    for graph in [scoped, &full] {
        let f = keeps_main(graph, &files, "app.py", "f() +").unwrap();
        assert!(f.iter().all(|edge| edge.0 == "pkg/impl.py"), "{f:?}");
        let _ = keeps_main(graph, &files, "app.py", "g() +");
        assert_eq!(
            outcome(graph, &files, "app.py", "date()"),
            Err(Some(DropReason::ImportExternal))
        );
    }
}

#[test]
fn a_scoped_build_widens_with_the_listing_stamped_on_its_repository_files() {
    let subset = sources(&[
        (
            "app.py",
            "from shim import f\n\n\ndef use():\n    return f()  # row:stamped-scope\n",
        ),
        ("impl.py", "def f():\n    return 1\n"),
    ]);
    let mut all = subset.clone();
    let listing = ["shim.py".to_string()];
    assert!(super::bare_import::stamp_unparsed(&mut all, Some(listing.iter())).is_some());
    let mut graph = CallGraph::build(&subset);
    assert_eq!(
        outcome(&graph, &subset, "app.py", "f()"),
        Err(Some(DropReason::ImportExternal))
    );
    graph.python_bare_imports.widen(&all);
    assert_eq!(
        keeps_main(&graph, &subset, "app.py", "f()"),
        exact(&subset, "impl.py", "def f", ResolutionKind::FreeSingle)
    );
}

fn write_repo(root: &std::path::Path, rows: &[(&str, &str)]) {
    for (name, text) in rows {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

const SHIM_REPO: &[(&str, &str)] = &[
    (
        "app.py",
        "from shim import f\nfrom datetime import date\n\n\n\
         def use():\n    return f() + date()\n",
    ),
    ("impl.py", "def f():\n    return 1\n"),
    ("dates.py", "def date():\n    return 0\n"),
];

#[test]
fn sol6_a_review_over_the_diffs_files_judges_modules_against_the_repository_listing() {
    let dir = tempfile::tempdir().unwrap();
    write_repo(dir.path(), SHIM_REPO);
    write_repo(dir.path(), &[("shim.py", "from impl import f\n")]);
    let entries: Vec<_> = ["app.py", "impl.py", "dates.py"]
        .iter()
        .map(|f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": entries });
    let opts = crate::api::ReviewOptions::new(dir.path());
    let inputs = crate::api::load_review_inputs(&opts, &diff.to_string()).unwrap();
    assert!(!inputs.files.contains_key("shim.py"));
    let graph = CallGraph::build(&inputs.files);
    assert_eq!(
        keeps_main(&graph, &inputs.files, "app.py", "f() +"),
        exact(
            &inputs.files,
            "impl.py",
            "def f",
            ResolutionKind::FreeSingle
        )
    );
    assert_eq!(
        outcome(&graph, &inputs.files, "app.py", "date()"),
        Err(Some(DropReason::ImportExternal))
    );
}

#[test]
fn a_module_the_loader_skipped_still_names_a_repository_file() {
    let dir = tempfile::tempdir().unwrap();
    write_repo(dir.path(), SHIM_REPO);
    // Over the loader's per-file limit: skipped, yet still a module of the repository.
    let pad = "#".repeat(2 * 1024 * 1024 + 1);
    write_repo(
        dir.path(),
        &[("shim.py", &format!("from impl import f\n{pad}\n"))],
    );
    let loaded = crate::repo_loader::load_repo(dir.path()).unwrap();
    assert!(loaded.skipped.iter().any(|s| s.path == "shim.py"));
    let graph = CallGraph::build(&loaded.files);
    assert_eq!(
        keeps_main(&graph, &loaded.files, "app.py", "f() +"),
        exact(
            &loaded.files,
            "impl.py",
            "def f",
            ResolutionKind::FreeSingle
        )
    );
}
