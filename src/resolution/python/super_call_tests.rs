//! Calls through zero-argument `super()` (#1087, #1185).
//!
//! Every program of `super_call_cases.json` was run with Python 3.13; `ran` is what the calling
//! method entered, `super` the certain target and `targets` the whole candidate list.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, ScopeGraphBuildInputs};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Case {
    files: BTreeMap<String, String>,
    caller: (String, usize),
    call: String,
    ran: Vec<(String, usize)>,
    #[serde(rename = "super")]
    certain: Option<(String, usize)>,
    skip: Option<usize>,
    targets: Vec<(String, usize)>,
    dependency: Option<String>,
}

fn parse(files: &BTreeMap<String, String>) -> BTreeMap<String, ParsedFile> {
    files
        .iter()
        .map(|(path, source)| {
            (
                path.clone(),
                ParsedFile::parse(path, source, Language::Python).unwrap(),
            )
        })
        .collect()
}

fn super_sites<'a>(
    graph: &'a CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    name: &str,
) -> Vec<&'a CallSite> {
    graph
        .calls
        .values()
        .flatten()
        .filter(|site| {
            site.caller.file == file
                && site.callee_name == name
                && files[file].source[site.start_byte..site.end_byte].starts_with("super(")
        })
        .collect()
}

#[test]
fn python_super_call_table() {
    let cases: BTreeMap<String, Case> =
        serde_json::from_str(include_str!("super_call_cases.json")).unwrap();
    let mut failures = Vec::new();
    for (name, case) in cases {
        let files = parse(&case.files);
        let graph = CallGraph::build(&files);
        let sites = super_sites(&graph, &files, &case.caller.0, &case.call);
        // A nested `def` also lists its calls under the functions around it.
        let direct = sites
            .iter()
            .filter(|s| s.caller.start_line == case.caller.1);
        if direct.count() != 2 {
            failures.push(format!("{name}: expected two direct calls"));
            continue;
        }
        if let Some(dependency) = &case.dependency {
            let mut skeleton = CallGraph::build_skeleton(&files);
            skeleton.prepare_python_constructor_scope(&files, None);
            let changed = BTreeSet::from([dependency.clone()]);
            let mut scope = changed.clone();
            skeleton.extend_python_class_scope(&mut scope, &changed);
            if !scope.contains(&case.caller.0) {
                failures.push(format!(
                    "{name}: {dependency} did not reach {:?}",
                    case.caller
                ));
            }
        }
        // A certain target is one that ran; only the pinned limits disagree with Python.
        if let Some(target) = case
            .certain
            .as_ref()
            .filter(|_| !name.starts_with("limit_"))
        {
            assert_eq!(case.ran, std::slice::from_ref(target), "{name}");
        }
        for site in sites {
            let outcome = graph.resolve_call_site_binding(site);
            let mut listed: Vec<_> = outcome
                .resolved
                .iter()
                .map(|r| (r.target.file.clone(), r.target.start_line))
                .collect();
            listed.sort();
            let certain = outcome.resolved.iter().all(|r| {
                r.confidence == ResolutionConfidence::Exact
                    && r.kind == ResolutionKind::PythonSuperCall
                    && graph.python_super_offset(site, r.target) == case.skip
                    && graph.python_class_method_offset(site, r.target) == case.skip
            });
            let unproven = outcome.resolved.iter().all(|r| {
                r.kind != ResolutionKind::PythonSuperCall
                    && graph.python_super_offset(site, r.target).is_none()
                    && graph.python_class_method_offset(site, r.target).is_none()
            });
            let ok = listed == case.targets
                && if case.certain.is_some() {
                    certain
                } else {
                    unproven
                };
            if !ok {
                failures.push(format!(
                    "{name}:{}: {listed:?} != {:?} ({:?})",
                    site.line,
                    case.targets,
                    outcome
                        .resolved
                        .iter()
                        .map(|r| (r.confidence, r.kind.as_str()))
                        .collect::<Vec<_>>()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The targets of the two `super()` calls of `a.py` when `listed` is the repository.
fn listed_targets(
    sources: &BTreeMap<String, String>,
    listed: Option<&[&str]>,
) -> Vec<(String, usize)> {
    let files = parse(sources);
    let mut inputs = ScopeGraphBuildInputs::from_files_convention(&files);
    inputs.repo_root = "/listed-fixture".into();
    inputs.python_source_paths = listed.map(|extra| {
        sources
            .keys()
            .cloned()
            .chain(extra.iter().map(|path| (*path).to_owned()))
            .collect::<BTreeSet<_>>()
            .into()
    });
    let graph = CallGraph::build_with_scope_graph_inputs(&files, Some(&inputs));
    let sites = super_sites(&graph, &files, "a.py", "go");
    assert_eq!(sites.len(), 2);
    let targets: BTreeSet<_> = sites
        .iter()
        .flat_map(|site| graph.resolve_call_site_binding(site).resolved)
        .map(|r| (r.target.file.clone(), r.target.start_line))
        .collect();
    targets.into_iter().collect()
}

#[test]
fn python_super_call_and_files_that_are_listed_but_not_loaded() {
    let mut sources = BTreeMap::from([
        (
            "root.py".to_owned(),
            "class Root:\n    def go(self, x):\n        return x\n".to_owned(),
        ),
        (
            "a.py".to_owned(),
            "from root import Root\nclass A(Root):\n    def go(self, x):\n        super().go(x)\n        super().go(x=x)\n".to_owned(),
        ),
    ]);
    let root = vec![("root.py".to_owned(), 2)];
    // The mere existence of an unread file withholds nothing.
    assert_eq!(listed_targets(&sources, Some(&["elsewhere.py"])), root);
    // A loaded subclass with several bases, one of them in a file that is listed and not loaded.
    sources.insert(
        "ab.py".to_owned(),
        "from a import A\nfrom b import B\nclass AB(A, B):\n    pass\n".to_owned(),
    );
    assert_eq!(listed_targets(&sources, Some(&["b.py"])), []);
    // Outside the repository, the same base does not withhold.
    assert_eq!(listed_targets(&sources, Some(&[])), root);
    // Without a listing the import routes stay unproved: no certain target through them.
    assert_eq!(listed_targets(&sources, None), []);
}

/// The pattern above, for the source of a star import on the way to the base.
#[test]
fn python_super_star_source_that_is_listed_but_not_loaded() {
    let mut sources: BTreeMap<String, String> = [
        ("pkg/__init__.py", "from .one import *\nfrom .two import *\n"),
        ("pkg/one.py", "class Root:\n    def go(self, x):\n        return x\n"),
        ("pkg/two.py", "class Two: pass\n"),
        (
            "a.py",
            "from pkg import Root\nclass A(Root):\n    def go(self, x):\n        super().go(x)\n        super().go(x=x)\n",
        ),
    ]
    .into_iter()
    .map(|(path, source)| (path.to_owned(), source.to_owned()))
    .collect();
    let root = vec![("pkg/one.py".to_owned(), 2)];
    assert_eq!(listed_targets(&sources, Some(&[])), root);
    // The second source can hold another `Root`.
    sources.remove("pkg/two.py");
    assert_eq!(listed_targets(&sources, Some(&["pkg/two.py"])), []);
}

/// Rule 6 of the reading through re-exports: what keeps a module that was asked from being quiet.
#[test]
fn python_super_reexport_modules_have_to_be_quiet() {
    const CLASS: &str = "class Base:\n    def go(self, x):\n        return x\n";
    let app =
        "from pkg.api import Base\nclass A(Base):\n    def go(self, x):\n        super().go(x)\n";
    let target = |init: &str, api: &str, base: &str, other: &str| {
        let base = format!("{base}{CLASS}");
        let sources = [
            ("pkg/__init__.py", init),
            ("pkg/api.py", api),
            ("pkg/base.py", base.as_str()),
            ("other.py", other),
            ("app.py", app),
        ];
        !certain_in(&sources, "app.py", "go").is_empty()
    };
    const STAR: &str = "from .base import *\n";
    // The name `__all__` counts where the syntax tree has it, not in a string or a comment.
    for base in [
        "",
        "'''Has no __all__.'''\nHINT = '__all__'  # __all__\n",
        "__all__ = ['Base']  # __all__\n",
        "__all__ = ('Base',)\n",
    ] {
        assert!(target("", STAR, base, ""), "{base}");
    }
    for base in [
        "__all__ = ['Base']\n__all__ += ['More']\n",
        "__all__ = ['Base']\n__all__.append('More')\n",
        "__all__ = ['Base', '__doc__']\n",
        "__all__ = list(NAMES)\n",
        "from .names import __all__\n",
    ] {
        assert!(!target("", STAR, base, ""), "{base}");
    }
    let written = "from pkg import base\nbase.__all__ = ['Base']\n";
    assert!(!target("", STAR, "", written), "{written}");
    // The module asked, its star source and the package above bind none of the module's names.
    for name in [
        "__getattr__",
        "__path__",
        "__package__",
        "__spec__",
        "__name__",
    ] {
        let binds = format!("{name} = None\n");
        let from = format!("from .hooks import {name}\n");
        let global = format!("def f():\n    global {name}\n");
        for bound in [binds, from, global] {
            assert!(!target(&bound, STAR, "", ""), "package: {bound}");
            assert!(
                !target("", &format!("{STAR}{bound}"), "", ""),
                "module: {bound}"
            );
            assert!(!target("", STAR, &bound, ""), "source: {bound}");
        }
        let write = format!("import pkg\npkg.{name} = None\n");
        assert!(!target("", STAR, "", &write), "{write}");
    }
    // A package above that stars a module has a quiet, loaded source as well.
    assert!(target("from .base import *\n", STAR, "", ""));
    assert!(!target("from os.path import *\n", STAR, "", ""));
}

/// Each fixture runs on Python 3.13 and returns `base` or `alternate`.
#[test]
fn python_super_reexports_import_machinery() {
    const STAR: &str = "from .base import *\n";
    const BASE: &str = "class Base:\n    def go(self):\n        return 'base'\n";
    const ALTERNATE: &str = "class Base:\n    def go(self):\n        return 'alternate'\n";
    const JOB: &str = "class Job(Base):\n    def go(self):\n        return super().go()\n";
    let rows: &[(_, _, &[(&str, &str)], _)] = &[
        (
            "sys_modules",
            None,
            &[
                ("pkg/__init__.py", "import sys\nfrom .base import *\nfrom . import other\nsys.modules[__name__] = other\n"),
                ("pkg/other.py", ALTERNATE),
            ],
            false,
        ),
        (
            "sys_modules_class",
            None,
            &[
                ("pkg/__init__.py", "import sys\nfrom types import ModuleType\nfrom .base import *\nfrom .other import Base as Alternate\nclass Package(ModuleType):\n    @property\n    def Base(self):\n        return Alternate\nsys.modules[__name__].__class__ = Package\n"),
                ("pkg/other.py", ALTERNATE),
            ],
            false,
        ),
        (
            "from_sys_modules",
            None,
            &[
                ("pkg/__init__.py", "from sys import modules\nfrom .base import *\nfrom . import other\nmodules[__name__] = other\n"),
                ("pkg/other.py", ALTERNATE),
            ],
            false,
        ),
        (
            "from_sys_modules_as",
            None,
            &[
                ("pkg/__init__.py", "from sys import (modules as registry)\nfrom .base import *\nfrom . import other\nregistry[__name__] = other\n"),
                ("pkg/other.py", ALTERNATE),
            ],
            false,
        ),
        (
            "sys_alias_in_function",
            None,
            &[
                ("pkg/__init__.py", "from .base import *\nfrom . import other\ndef redirect():\n    import sys as runtime\n    (runtime).modules[__name__] = other\nredirect()\n"),
                ("pkg/other.py", ALTERNATE),
            ],
            false,
        ),
        (
            "spec_path",
            None,
            &[
                ("pkg/__init__.py", "__spec__.submodule_search_locations.insert(0, 'pkg/compat')\nfrom .base import *\n"),
                ("pkg/compat/base.py", ALTERNATE),
            ],
            false,
        ),
        (
            "path_attribute",
            None,
            &[
                ("pkg/__init__.py", "import pkg\npkg.__path__.insert(0, 'pkg/compat')\nfrom .base import *\n"),
                ("pkg/compat/base.py", ALTERNATE),
            ],
            false,
        ),
        (
            "relative_origin",
            Some(("pkg/job.py", "__package__ = 'alt'\nfrom .api import Base\n")),
            &[
                ("pkg/__init__.py", ""),
                ("pkg/api.py", "from .base import *\n"),
                ("alt/__init__.py", ""),
                ("alt/api.py", ALTERNATE),
            ],
            false,
        ),
        (
            "relative_origin_qualified",
            Some(("pkg/job.py", "__package__ = 'alt'\nfrom . import api\n")),
            &[
                ("pkg/__init__.py", ""),
                ("pkg/api.py", "from .base import *\n"),
                ("alt/__init__.py", ""),
                ("alt/api.py", ALTERNATE),
            ],
            false,
        ),
        (
            "absolute_origin_qualified",
            Some(("pkg/job.py", "__package__ = 'alt'\nfrom pkg import api\n")),
            &[
                ("pkg/__init__.py", ""),
                ("pkg/api.py", "from .base import *\n"),
            ],
            true,
        ),
        (
            "nested_star_ancestor",
            Some(("app.py", "from pkg.api import Base\n")),
            &[
                ("pkg/__init__.py", "from cfg.nested.helper import *\n"),
                ("pkg/api.py", "from .base import *\n"),
                ("cfg/__init__.py", "from .overlay import *\n"),
                ("cfg/overlay/__init__.py", "__all__ = ['__path__']\n"),
                ("cfg/nested/__init__.py", ""),
                ("cfg/nested/helper.py", "__all__ = []\n"),
                ("cfg/overlay/nested/__init__.py", ""),
                ("cfg/overlay/nested/helper/__init__.py", "__all__ = ['__path__']\n"),
                ("cfg/overlay/nested/helper/api.py", ALTERNATE),
            ],
            false,
        ),
        (
            "import_hook_reads",
            None,
            &[
                ("pkg/__init__.py", "from .base import *\nimport sys\ndef hooks():\n    return (__import__, sys.meta_path)\n"),
            ],
            false,
        ),
        (
            "name_and_text",
            None,
            &[
                ("pkg/__init__.py", "import logging\nlogging.getLogger(__name__)\nHINT = 'sys.modules __spec__ __package__ __import__ meta_path __path__'\n# sys.modules, __path__\nfrom .base import *\n"),
            ],
            true,
        ),
        (
            "sys_argv",
            None,
            &[
                ("pkg/__init__.py", "import sys\nARGV = sys.argv  # sys.modules\nfrom .base import *\n"),
            ],
            true,
        ),
        (
            "absolute_origin",
            Some(("pkg/job.py", "__package__ = 'alt'\nfrom pkg import Base\n")),
            &[],
            true,
        ),
        (
            "unrelated_sys_modules",
            None,
            &[
                ("unrelated.py", "import sys\nSEEN = sys.modules\n"),
            ],
            true,
        ),
    ];
    let mut failures = Vec::new();
    for &(name, caller, overrides, exact) in rows {
        let (caller, import) = caller.unwrap_or(("app.py", "from pkg import Base\n"));
        let mut job = format!("{import}{JOB}");
        if name.ends_with("_qualified") {
            job = job.replace("(Base)", "(api.Base)");
        }
        let mut sources = BTreeMap::from([
            ("pkg/__init__.py", STAR),
            ("pkg/base.py", BASE),
            (caller, job.as_str()),
        ]);
        sources.extend(overrides.iter().copied());
        let found = certain_in(&sources.into_iter().collect::<Vec<_>>(), caller, "go");
        let expected = exact.then(|| ("pkg/base.py".to_owned(), 2));
        if found.as_slice() != expected.as_slice() {
            failures.push(format!("{name}: {found:?} != {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_super_subclass_base_writes_are_kept_per_class() {
    let source = concat!(
        "class Root:\n",
        "    def go(self): pass\n",
        "    def stop(self): pass\n",
        "class Stable(Root):\n",
        "    def run(self):\n",
        "        super().go()\n",
        "        super().stop()\n",
        "class Patched(Root):\n",
        "    def run(self):\n",
        "        super().go()\n",
        "        super().stop()\n",
        "class StableChild(Stable): pass\n",
        "class PatchedChild(Patched): pass\n",
        "PatchedChild.__bases__ = (Patched,)\n",
    );
    let files = parse(&BTreeMap::from([("a.py".to_owned(), source.to_owned())]));
    let graph = CallGraph::build(&files);
    for name in ["go", "stop"] {
        let sites = super_sites(&graph, &files, "a.py", name);
        assert_eq!(sites.len(), 2);
        for site in sites {
            let proved = graph
                .resolve_call_site_binding(site)
                .resolved
                .iter()
                .any(|callee| callee.kind == ResolutionKind::PythonSuperCall);
            assert_eq!(proved, site.caller.start_line == 5, "{name}:{}", site.line);
        }
    }
}

#[test]
fn python_super_new_reads_files_above_the_holder() {
    let mut sources = BTreeMap::from([
        (
            "app.py".to_owned(),
            "from media import Media\nclass Fields(Media):\n    def __new__(cls, n, b, ns):\n        return super().__new__(cls, n, b, ns)\n".to_owned(),
        ),
        (
            "media.py".to_owned(),
            "from top import Top\nclass Media(Top):\n    def __new__(cls, n, b, ns):\n        return type.__new__(cls, n, b, ns)\n".to_owned(),
        ),
        ("top.py".to_owned(), "class Top(type): pass\n".to_owned()),
    ]);
    let files = parse(&sources);
    let mut skeleton = CallGraph::build_skeleton(&files);
    skeleton.prepare_python_constructor_scope(&files, None);
    let changed = BTreeSet::from(["top.py".to_owned()]);
    let mut scope = changed.clone();
    skeleton.extend_python_class_scope(&mut scope, &changed);

    sources.remove("top.py");
    let files = parse(&sources);
    let mut inputs = ScopeGraphBuildInputs::from_files_convention(&files);
    inputs.repo_root = "/listed-fixture".into();
    inputs.python_source_paths =
        Some(BTreeSet::from(["app.py", "media.py", "top.py"].map(str::to_owned)).into());
    let graph = CallGraph::build_with_scope_graph_inputs(&files, Some(&inputs));
    let sites = super_sites(&graph, &files, "app.py", "__new__");
    assert_eq!(sites.len(), 1);
    let targets = graph.resolve_call_site_binding(sites[0]).resolved;
    assert!(
        scope.contains("app.py") && scope.contains("media.py") && targets.is_empty(),
        "scope for top.py: {scope:?}, targets with top.py unread: {targets:?}"
    );
}

#[test]
fn python_super_scopes_decorator_dependencies() {
    let decorator = "django/utils/deconstruct.py";
    for (base, use_base, expected_files) in [
        // C3 reads B[int] even though the holder comes before B.
        ("Generic[T]", "B[int]", &["a.py", "c.py"][..]),
        // Both proofs examine B before the holder. The second one hits the binds cache.
        ("Root", "B", &["a.py", "c.py"][..]),
    ] {
        let caller = "from root import Root\nclass K(Root):\n    def go(self):\n        return super().go()\n";
        let subclass = |caller| {
            format!("from {caller} import K\nfrom b import B\nclass Down(K, {use_base}): pass\n")
        };
        let sources = [
            ("django/__init__.py", String::new()),
            ("django/utils/__init__.py", String::new()),
            (decorator, "def deconstructible(cls): return cls\n".to_owned()),
            ("root.py", "class Root:\n    def go(self): return 'root'\n".to_owned()),
            ("a.py", caller.to_owned()),
            ("c.py", caller.to_owned()),
            ("d.py", subclass("a")),
            ("e.py", subclass("c")),
            ("control.py", caller.to_owned()),
            ("b.py", format!("from typing import Generic, TypeVar\nfrom django.utils.deconstruct import deconstructible\nfrom root import Root\nT = TypeVar('T')\n@deconstructible\nclass B({base}): pass\n")),
        ];
        let files = parse(
            &sources
                .into_iter()
                .map(|(file, source)| (file.to_owned(), source))
                .collect(),
        );
        let graph = CallGraph::build(&files);
        for caller in expected_files.iter().copied().chain(["control.py"]) {
            let sites = super_sites(&graph, &files, caller, "go");
            assert_eq!(sites.len(), 1);
            let targets = graph.resolve_call_site_binding(sites[0]).resolved;
            assert_eq!(targets.len(), 1, "{base}: {caller}");
            assert_eq!(
                targets[0].kind,
                ResolutionKind::PythonSuperCall,
                "{base}: {caller}"
            );
        }
        let mut skeleton = CallGraph::build_skeleton(&files);
        skeleton.prepare_python_constructor_scope(&files, None);
        let changed = BTreeSet::from([decorator.to_owned()]);
        let mut scope = changed.clone();
        skeleton.extend_python_class_scope(&mut scope, &changed);
        assert_eq!(
            scope,
            [decorator, "root.py"]
                .into_iter()
                .chain(expected_files.iter().copied())
                .map(str::to_owned)
                .collect(),
            "{base}"
        );
    }
}

/// Known limits, pinned as they are: the certain target is not what Python 3.13 runs.
#[test]
fn python_super_certain_targets_that_python_does_not_run() {
    let limits = [
        // An unknown decorator on a sibling sets an ordinary name: `S.go` of `deco.py` runs.
        (
            vec![
                ("root.py", "class Root:\n    def go(self, x):\n        return x\n"),
                ("a.py", "from root import Root\nclass A(Root):\n    def go(self, x):\n        super().go(x)\n"),
                ("deco.py", "def patch_go(cls):\n    def go(self, x):\n        return x\n    cls.go = go\n    return cls\n"),
                ("s.py", "from deco import patch_go\nfrom root import Root\n@patch_go\nclass S(Root):\n    pass\n"),
                ("m.py", "from a import A\nfrom s import S\nclass M(A, S):\n    pass\n"),
            ],
            "go",
            ("root.py".to_owned(), 2),
        ),
        // A metaclass with its own `__getitem__` above the holder: `Other.run` runs.
        (
            vec![
                ("base.py", "class Meta(type):\n    def __getitem__(cls, item):\n        return Other\nclass Other:\n    def run(self, cmd):\n        return cmd\nclass Top(metaclass=Meta):\n    pass\nclass Base(Top):\n    def run(self, cmd):\n        return cmd\n"),
                ("app.py", "from base import Base\nclass Job(Base[int]):\n    def run(self, cmd):\n        super().run(cmd)\n"),
            ],
            "run",
            ("base.py".to_owned(), 10),
        ),
    ];
    for (sources, name, target) in limits {
        let files = parse(
            &sources
                .iter()
                .map(|&(path, text)| (path.to_owned(), text.to_owned()))
                .collect(),
        );
        let graph = CallGraph::build(&files);
        let listed: Vec<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.callee_name == name && site.caller.file != "base.py")
            .flat_map(|site| graph.resolve_call_site_binding(site).resolved)
            .filter(|r| r.kind == ResolutionKind::PythonSuperCall)
            .map(|r| (r.target.file.clone(), r.target.start_line))
            .collect();
        assert_eq!(listed, [target], "{name}");
    }
}

/// The certain `super()` targets of the calls in `caller`.
fn certain_in(sources: &[(&str, &str)], caller: &str, name: &str) -> Vec<(String, usize)> {
    let files = parse(
        &sources
            .iter()
            .map(|&(path, text)| (path.to_owned(), text.to_owned()))
            .collect(),
    );
    let graph = CallGraph::build(&files);
    super_sites(&graph, &files, caller, name)
        .into_iter()
        .flat_map(|site| graph.resolve_call_site_binding(site).resolved)
        .filter(|r| r.kind == ResolutionKind::PythonSuperCall)
        .map(|r| (r.target.file.clone(), r.target.start_line))
        .collect()
}

/// Python 3.13 drops `Generic[T]` from the bases when a later base is an alias of `typing`, and
/// keeps it before the alias of a class below `list`: there it then has no order.
#[test]
fn python_super_generic_leaves_the_bases_as_in_python() {
    let app = "from typing import Generic, TypeVar\nfrom left import Left\nT = TypeVar('T')\nclass N(Generic[T], Left[T]):\n    def run(self):\n        super().run()\n";
    let left = |bases: &str| {
        format!("from typing import Generic, TypeVar\nT = TypeVar('T')\nclass Left({bases}):\n    def run(self):\n        pass\n")
    };
    let target = vec![("left.py".to_owned(), 4)];
    for (bases, expected) in [
        ("Generic[T]", target.clone()),
        // `list` gives another kind of alias: Python refuses to create `N`.
        ("list, Generic[T]", Vec::new()),
    ] {
        let left = left(bases);
        let sources = [("left.py", left.as_str()), ("app.py", app)];
        assert_eq!(certain_in(&sources, "app.py", "run"), expected, "{bases}");
    }
}

/// Class statements that Python refuses, and the names it cannot be trusted on.
#[test]
fn python_super_bases_without_an_order_get_no_target() {
    let base = "class Base:\n    def run(self):\n        pass\nclass Other:\n    pass\n";
    for bases in [
        // `object` before another base.
        "object, Base",
        // The same base twice.
        "Base, Base",
        // No order keeps both.
        "Other, Both",
    ] {
        let app = format!(
            "from base import Base, Other\nclass Both(Other, Base):\n    pass\nclass Job({bases}):\n    def run(self):\n        super().run()\n"
        );
        let sources = [("base.py", base), ("app.py", app.as_str())];
        assert_eq!(certain_in(&sources, "app.py", "run"), [], "{bases}");
    }
}

/// `deconstructible` replaces `__new__`, so no constructor link passes through it.
#[test]
fn python_constructor_links_refuse_deconstructible() {
    for (decorator, expected) in [("final", 1), ("deconstructible", 0)] {
        let module = match decorator {
            "final" => "typing",
            _ => "django.utils.deconstruct",
        };
        let base = format!(
            "from {module} import {decorator}\n@{decorator}\nclass Base:\n    def __init__(self, value):\n        pass\n"
        );
        let files = parse(&BTreeMap::from([
            ("base.py".to_owned(), base),
            (
                "app.py".to_owned(),
                "from base import Base\ndef make():\n    Base(1)\n".to_owned(),
            ),
        ]));
        let graph = CallGraph::build(&files);
        let linked = graph
            .calls
            .values()
            .flatten()
            .flat_map(|site| graph.resolve_call_site(site))
            .filter(|r| r.kind == ResolutionKind::PythonConstructorCall)
            .count();
        assert_eq!(linked, expected, "{decorator}");
    }
}
