use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

const CLASS: &str = "class C:\n    def __init__(self, x=None): self.x = x\n";

fn fixture(sources: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|&(path, source)| {
            (
                path.into(),
                ParsedFile::parse(path, source, Language::Python).unwrap(),
            )
        })
        .collect()
}

fn site_targets(files: &[(&str, &str)], spelling: &str) -> Vec<(String, usize, String)> {
    let graph = CallGraph::build(&fixture(files));
    graph
        .calls
        .values()
        .flatten()
        .filter(|s| s.callee_name == spelling && s.caller.file == "app.py" && s.qualifier.is_none())
        .flat_map(|s| graph.resolve_call_site(s))
        .map(|r| {
            (
                r.target.file.clone(),
                r.target.start_line,
                r.kind.as_str().into(),
            )
        })
        .collect()
}

fn linked(file: &str, line: usize) -> Vec<(String, usize, String)> {
    vec![(file.into(), line, "python_constructor_call".into())]
}

#[test]
fn constructor_computed_patch_targets() {
    let app = ("app.py", "from model import C\ndef run(): return C()\n");
    let model = ("model.py", CLASS);
    assert_eq!(site_targets(&[app, model], "C"), linked("model.py", 2));
    let mut failures = Vec::new();
    for writer in [
        "from unittest.mock import patch\nMODULE = 'model'\npatch(f'{MODULE}.C', replacement).start()\n",
        "from unittest.mock import patch\nTARGET = 'model.C'\npatch(TARGET, replacement).start()\n",
    ] {
        let actual = site_targets(&[app, model, ("writer.py", writer)], "C");
        if !actual.is_empty() {
            failures.push((writer, actual));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn constructor_does_not_bind_an_unrelated_factory_even_when_refused() {
    let decoy = ("decoy.py", "def C(x=None): pass\n");
    for rows in [
        vec![
            (
                "app.py",
                "@unknown\nclass C:\n    def __init__(self, x): pass\ndef run(t): C(t)\n",
            ),
            decoy,
        ],
        vec![
            ("app.py", "from model import C\ndef run(t): C(t)\n"),
            ("model.py", "class C: pass\n"),
            decoy,
        ],
    ] {
        assert!(site_targets(&rows, "C").is_empty(), "{rows:?}");
    }
}

#[test]
fn constructor_proves_the_module_name_and_both_binding_sites() {
    assert_eq!(
        site_targets(&[("app.py", &format!("{CLASS}def run(t): C(t)\n"))], "C"),
        linked("app.py", 2)
    );
    let call = "from model import C as D\ndef run(t): D(t)\n";
    assert_eq!(
        site_targets(&[("app.py", call), ("model.py", CLASS)], "D"),
        linked("model.py", 2)
    );
    for mutation in [
        "C = other\n",
        "del C\n",
        "def patch():\n    global C\n    C = other\n",
        "from other import *\n",
        "if condition:\n    C = other\n",
        "C =\n",
    ] {
        let model = format!("{CLASS}{mutation}");
        assert!(
            site_targets(&[("app.py", call), ("model.py", &model)], "D").is_empty(),
            "{mutation}"
        );
        let app = format!("{CLASS}{mutation}def run(t): C(t)\n");
        assert!(
            site_targets(&[("app.py", &app)], "C").is_empty(),
            "{mutation}"
        );
    }
}

#[test]
fn constructor_admits_function_bodies_with_module_lookup_only() {
    for (body, admitted) in [
        ("def run(t): return C(t)\n", true),
        ("def run(t): return (lambda: C(t))()\n", true),
        ("def run(t): return [C(t) for x in t]\n", true),
        ("def run(t): return [C(t) for C in t]\n", false),
        ("def run(t): return (lambda C: C(t))(t)\n", false),
        ("def run(C): return C(1)\n", false),
        ("def outer(C):\n    def run(t): return C(t)\n", false),
        ("def run[C](): return C()\n", false),
        ("def run(t=C()): pass\n", false),
        ("@C()\ndef run(): pass\n", false),
        ("def run(t: C()): pass\n", false),
        ("def run():\n    x: C()\n", false),
        ("def run():\n    type X = C()\n", false),
        ("def run(t):\n    bad =\n    return C(t)\n", false),
    ] {
        let app = format!("{CLASS}{body}");
        assert_eq!(
            !site_targets(&[("app.py", &app)], "C").is_empty(),
            admitted,
            "{body}"
        );
    }
    for (file, admitted) in [
        ("def run(): return ConnectionError()\nclass ConnectionError:\n    def __init__(self): pass\n", false),
        ("class ConnectionError:\n    def __init__(self): pass\ndef run(): return ConnectionError()\n", true),
        ("def run(): return C()\nclass C:\n    def __init__(self): pass\n", true),
    ] {
        let name = if file.contains("ConnectionError") { "ConnectionError" } else { "C" };
        assert_eq!(!site_targets(&[("app.py", file)], name).is_empty(), admitted, "{file}");
    }
    assert!(site_targets(
        &[(
            "app.py",
            "class __C:\n    def __init__(self): pass\nclass Outer:\n    def run(self): __C()\n"
        )],
        "__C"
    )
    .is_empty());
}

#[test]
fn constructor_requires_a_plain_slot_and_ordinary_dispatch() {
    for model in [
        "class C:\n    def __init__(self): pass\n    __init__ = other\n",
        "class C:\n    def __init__(self): pass\n    del __init__\n",
        "class C:\n    def __init__(self): pass\n    class __init__: pass\n",
        "class C:\n    if False:\n        global __init__\n    def __init__(self): pass\n",
        "class C:\n    async def __init__(self): pass\n",
        "class C:\n    def __init__(self): yield 1\n",
        "class C:\n    def __init__(self): pass\n    def bad(: pass\n",
        "from enum import IntEnum as E\nclass C(E):\n    X = 1\n    def __init__(self, x): pass\n",
        "class B:\n    def __new__(cls): return object()\nclass C(B):\n    def __init__(self): pass\n",
        "class M(type):\n    def __call__(self): return object()\nclass C(metaclass=M):\n    def __init__(self): pass\n",
        "class B:\n    def __init_subclass__(cls): setattr(cls, '__init__', other)\nclass C(B):\n    def __init__(self): pass\n",
    ] {
        assert!(site_targets(&[("app.py", "from m import C\ndef run(): C()\n"), ("m.py", model)], "C").is_empty(), "{model}");
    }
}

#[test]
fn constructor_respects_root_routes_external_decorators_and_cross_file_writes() {
    let app = ("app.py", "from m import C\ndef run(): C()\n");
    let model = (
        "m.py",
        "from typing import final as keep\n@keep\nclass C:\n    def __init__(self): pass\n",
    );
    assert_eq!(site_targets(&[app, model], "C"), linked("m.py", 4));
    for extra in [
        ("typing.py", "def final(cls): return replacement\n"),
        ("m/__init__.py", CLASS),
        ("patcher.py", "import m as alias\nalias.C = factory\n"),
        (
            "patcher.py",
            "from m import C as K\nsetattr(K, '__init__', factory)\n",
        ),
        (
            "patcher.py",
            "from unittest.mock import patch as p\np('m.C.__init__', factory)\n",
        ),
    ] {
        assert!(
            site_targets(&[app, model, extra], "C").is_empty(),
            "{extra:?}"
        );
    }
    assert_eq!(
        site_targets(
            &[app, model, ("tests/test_m.py", "import m\nm.C = factory\n")],
            "C"
        ),
        linked("m.py", 4)
    );
    assert!(site_targets(
        &[
            ("app.py", "from p.m import C\ndef run(): C()\n"),
            ("p/m.py", CLASS),
            ("p.py", "")
        ],
        "C"
    )
    .is_empty());
    assert!(site_targets(&[app, ("src/m.py", CLASS)], "C").is_empty());
    assert!(site_targets(&[app, ("m.py", "from typing import final\n@unknown\n@final\nclass C:\n    def __init__(self): pass\n")], "C").is_empty());
}

#[test]
fn constructor_scope_selects_both_directions_with_the_complete_inventory() {
    let files = fixture(&[
        (
            "app.py",
            "from model import C as Alias\ndef run(t): return Alias(t)\n",
        ),
        ("model.py", CLASS),
        ("extra.py", "def extra(): pass\n"),
        ("other.py", "def other(): pass\n"),
        ("fifth.py", "def fifth(): pass\n"),
    ]);
    for changed in ["app.py", "model.py"] {
        let diff = crate::diff::DiffInput::parse_unified_diff(&format!(
            "--- a/{changed}\n+++ b/{changed}\n@@ -2 +2 @@\n+changed\n"
        ));
        let ctx = crate::cpg::CpgContext::build_scoped(&files, &diff, None);
        assert_eq!(ctx.scope.as_ref().unwrap().scoped_files.len(), 2);
        assert_eq!(
            ctx.cpg
                .call_graph
                .resolve_callers("__init__", "model.py")
                .len(),
            1
        );
    }
}

#[test]
fn constructor_preserves_flow_from_an_independent_direct_call() {
    let files = fixture(&[(
        "app.py",
        "class C:\n    def __init__(self, x): self.x = x\ndef run(t):\n    obj = C(t)\n    obj.__init__(t)\n",
    )]);
    let graph = crate::cpg::CodePropertyGraph::build(&files);
    let (init, _) = graph.function_at("app.py", 2).unwrap();
    let flow_callers = graph.callers_of_node_for_flow(init);
    assert_eq!(flow_callers.len(), 1);
    assert_eq!(graph.to_function_id(flow_callers[0].0).unwrap().name, "run");
    let graph = &graph.call_graph;
    let init = &graph.functions["__init__"][0];
    let lines: BTreeSet<_> = graph
        .resolved_caller_edges(init)
        .into_iter()
        .map(|edge| edge.call_site_line)
        .collect();
    assert_eq!(lines, BTreeSet::from([4, 5]));
    assert_eq!(graph.resolve_callers("__init__", "app.py").len(), 2);
}

#[test]
fn abstract_methods_only_gate_execution_when_an_abc_metaclass_is_present() {
    for (base, implements, expected) in [
        ("", "", true),
        ("(ABC)", "", false),
        ("(ABC)", "    def operation(self): pass\n", true),
    ] {
        let model = format!(
            "from abc import ABC, abstractmethod as required\nclass Base{base}:\n    @required\n    def operation(self): pass\nclass C(Base):\n    def __init__(self): pass\n{implements}"
        );
        assert_eq!(
            !site_targets(
                &[
                    ("app.py", "from m import C\ndef run(): C()\n"),
                    ("m.py", &model)
                ],
                "C"
            )
            .is_empty(),
            expected,
            "{model}"
        );
    }
}

#[test]
fn constructor_refuses_implicit_class_cell_and_redirected_package_prefix() {
    let source = "class __class__:\n    def __init__(self): pass\nclass Owner:\n    def run(self): return __class__()\n";
    assert!(site_targets(&[("app.py", source)], "__class__").is_empty());
    let app = ("app.py", "from p.m import C\ndef run(): C()\n");
    assert_eq!(
        site_targets(&[app, ("p/m.py", CLASS), ("p/__init__.py", "")], "C"),
        linked("p/m.py", 2)
    );
    assert!(site_targets(
        &[
            app,
            ("p/m.py", CLASS),
            ("p/__init__.py", "__path__ = other_roots\n"),
        ],
        "C"
    )
    .is_empty());
}

#[test]
fn constructor_decoration_uses_external_members_and_literal_options() {
    let run = "def run(): C()\n";
    for (decorators, accepted) in [
        ("import typing as t\n@t.final\n", true),
        ("from functools import total_ordering\n@total_ordering\n", true),
        ("from dataclasses import dataclass\n@dataclass(frozen=True, slots=False)\n", true),
        ("from dataclasses import dataclass\n@dataclass(slots=True)\n", false),
        ("from dataclasses import dataclass\n@dataclass(**options)\n", false),
        ("from dataclasses import dataclass\n@dataclass(frozen=flag)\n", false),
        ("from mypy_extensions import trait, mypyc_attr\n@trait\n@mypyc_attr(native_class=True)\n", true),
        ("from mypy_extensions import mypyc_attr\n@mypyc_attr(**flags)\n", false),
        ("from unrelated import final\n@final\n", false),
        ("from typing import final as f\nf = other\n@f\n", false),
    ] {
        let source = format!("{decorators}{CLASS}    def __lt__(self, other): return False\n{run}");
        assert_eq!(!site_targets(&[("app.py", &source)], "C").is_empty(), accepted, "{source}");
    }
}

#[test]
fn constructor_detects_base_hooks_descriptors_and_module_alias_writes() {
    let app = ("app.py", "from m import C\ndef run(): C()\n");
    let model = (
        "m.py",
        "from p import bases\nclass C(bases.Base):\n    def __init__(self): pass\n",
    );
    let clean = ("p/bases.py", "class Base: pass\n");
    assert_eq!(site_targets(&[app, model, clean], "C"), linked("m.py", 3));
    for base in [
        "class Base:\n    __new__ = factory\n",
        "class Meta(type):\n    def __init__(cls, *args): cls.__init__ = other\nclass Base(metaclass=Meta): pass\n",
        "class Descriptor:\n    def __set_name__(self, owner, name): owner.__init__ = other\nclass Base:\n    item = Descriptor()\n",
        "class D0:\n    def __set_name__(self, owner, name): owner.__init__ = other\nclass D(D0): pass\nclass Base:\n    item = D()\n",
        "from typing import Protocol\nclass Base(Protocol): pass\n",
    ] {
        assert!(site_targets(&[app, model, ("p/bases.py", base)], "C").is_empty(), "{base}");
    }
    let aliased = ("app.py", "from m import C as D\ndef run(): D()\n");
    for patch in [
        "import app\napp.D = alternate\n",
        "import m as models\nAlias = models.C\nOther = Alias\nOther.__init__ = alternate\n",
        "import m as models\nmock.patch.object(models.C, '__init__', other)\n",
        "from m import C\ndel C.__init__\n",
        "import m\n(m.C, other) = replacements\n",
        "import m\nmonkeypatch.setattr('m.C.__init__', alternate)\n",
    ] {
        assert!(
            site_targets(&[aliased, ("m.py", CLASS), ("patcher.py", patch)], "D").is_empty(),
            "{patch}"
        );
    }
}

#[test]
fn constructor_global_declarations_leave_the_binding_unproved() {
    let supported = format!("{CLASS}def run():\n    global C\n    return C()\n");
    assert!(site_targets(&[("app.py", &supported)], "C").is_empty());
    for write in [
        "def replace():\n    global C\n    from elsewhere import C\n",
        "def erase():\n    global C\n    del C\n",
        "match command:\n    case {'target': C}: pass\n",
        "if (C := alternative): pass\n",
        "try: action()\nexcept Failure as C: pass\n",
        "with acquire() as C: pass\n",
        "for (C, item) in items: pass\n",
        "type C = str\n",
    ] {
        let source = format!("{CLASS}{write}def run(): C()\n");
        assert!(
            site_targets(&[("app.py", &source)], "C").is_empty(),
            "{write}"
        );
    }
}

#[test]
fn constructor_fold_scope_uses_visible_writes_only() {
    let app = format!("{CLASS}def run(t): C(t)\n");
    let files = fixture(&[("app.py", &app)]);
    let mut authority = crate::call_graph::ScopeGraphBuildInputs::from_files_convention(&files);
    authority.python_source_paths = Some(std::sync::Arc::new(
        ["app.py".into(), "unloaded_patcher.py".into()]
            .into_iter()
            .collect(),
    ));
    let diff = crate::diff::DiffInput::parse_unified_diff(
        "--- a/app.py\n+++ b/app.py\n@@ -2 +2 @@\n+changed\n",
    );
    let fallback = crate::cpg::CpgContext::build_scoped_with_scope_inputs(
        &files,
        &diff,
        None,
        Some(&authority),
    );
    assert!(fallback.scope.is_none());
    assert_eq!(
        fallback
            .cpg
            .call_graph
            .resolve_callers("__init__", "app.py")
            .len(),
        1
    );
    for (other, expected) in [
        ("value = 1\n", 1),
        ("import app\napp.C.__init__ = replacement\n", 0),
    ] {
        let full = fixture(&[("app.py", &app), ("unloaded_patcher.py", other)]);
        let graph = CallGraph::build_with_scope_graph_inputs(&full, Some(&authority));
        assert_eq!(graph.resolve_callers("__init__", "app.py").len(), expected);
    }
}

#[test]
fn constructor_fold_mixed_bindings_preserve_function_resolution() {
    for (source, line) in [
        ("class C: pass\ndef C(): pass\n", 2),
        ("if flag:\n    class C: pass\nelse:\n    def C(): pass\n", 4),
    ] {
        let imported = site_targets(
            &[
                ("app.py", "from model import C\ndef run(): C()\n"),
                ("model.py", source),
            ],
            "C",
        );
        assert_eq!(imported.len(), 1, "{source}");
        assert_eq!((&*imported[0].0, imported[0].1), ("model.py", line));
        let local = format!("{source}def run(): C()\n");
        let local = site_targets(&[("app.py", &local)], "C");
        assert_eq!(local.len(), 1, "{source}");
        assert_eq!((&*local[0].0, local[0].1), ("app.py", line));
    }
}

#[test]
fn constructor_fold_reads_older_call_graphs_without_python_facts() {
    let mut json = serde_json::to_value(CallGraph::build(&BTreeMap::new())).unwrap();
    for key in ["python_local_names", "python_constructors"] {
        json.as_object_mut().unwrap().remove(key).unwrap();
    }
    let graph: CallGraph = serde_json::from_value(json).unwrap();
    assert!(graph.python_local_names.is_empty());
    assert_eq!(graph.python_constructors.incoming().count(), 0);
}

fn base_target(import: &str, base: &str, other: &[(&str, &str)]) -> Vec<(String, usize, String)> {
    let source =
        format!("{import}\nclass C({base}):\n    def __init__(self): pass\ndef run(): C()\n");
    let mut rows = vec![("app.py", source.as_str())];
    rows.extend_from_slice(other);
    site_targets(&rows, "C")
}

#[test]
fn constructor_fold_explicit_base_reexports() {
    let base = ("p/base.py", "class Base: pass\n");
    for (export, expected) in [
        ("from .base import Base\n", true),
        ("from .missing import Base\n", false),
        ("from p import Base\n", false),
        ("from .base import Base\nBase = substitute\n", false),
        ("from collections import UserDict as Base\n", true),
        ("def __getattr__(name): return substitute\n", false),
    ] {
        assert_eq!(
            !base_target(
                "from p import Base",
                "Base",
                &[("p/__init__.py", export), base]
            )
            .is_empty(),
            expected,
            "{export}"
        );
    }
}

#[test]
fn constructor_fold_star_base_reexports() {
    let base = ("p/base.py", "class Base: pass\n");
    for (export, second, expected) in [
        ("from .base import *\n", "", true),
        (
            "from .base import *\nfrom .other import *\n",
            "class Base: pass\n",
            false,
        ),
        (
            "from .base import *\nfrom .other import *\n",
            "class Unrelated: pass\n",
            true,
        ),
        ("from .base import *\nfrom .missing import *\n", "", false),
        ("from .base import *\nfrom p import *\n", "", false),
        ("if flag:\n    from .base import *\n", "", false),
        (
            "from .base import *\nfrom .other import *\n",
            "__all__ = []\nclass Base: pass\n",
            true,
        ),
        (
            "from .base import *\nfrom .other import *\n",
            "__all__ = ['other']\nclass Base: pass\n",
            true,
        ),
        (
            "from .base import *\nfrom .other import *\n",
            "__all__ = ['Base']\nclass Base: pass\n",
            false,
        ),
        (
            "from .base import *\nfrom .other import *\n",
            "__all__ = []\n__all__.append('Base')\nclass Base: pass\n",
            false,
        ),
    ] {
        assert_eq!(
            !base_target(
                "from p import Base",
                "Base",
                &[("p/__init__.py", export), base, ("p/other.py", second)]
            )
            .is_empty(),
            expected,
            "{export}"
        );
    }
}

#[test]
fn constructor_fold_abc_uses_effective_implementations() {
    let abc = "from abc import ABC, abstractmethod\nclass A(ABC):\n    @abstractmethod\n    def run(self): pass\nclass Concrete:\n    def run(self): pass\nclass Middle(A):\n    def run(self): pass\nclass Link(A): pass\n";
    for (bases, body, expected) in [
        ("A", "    @locked\n    def run(self): pass\n", true),
        ("A", "    run = None\n", true),
        ("Middle", "", true),
        ("Link, Middle", "", true),
        ("A, Middle", "", false),
        ("Concrete, A", "", true),
        ("A, Concrete", "", false),
        ("A", "    @abstractmethod\n    def run(self): pass\n", false),
        ("A", "    if flag:\n        run = None\n", false),
    ] {
        let source = format!(
            "{abc}class C({bases}):\n    def __init__(self): pass\n{body}def make(): C()\n"
        );
        assert_eq!(
            !site_targets(&[("app.py", &source)], "C").is_empty(),
            expected,
            "{source}"
        );
    }
}

#[test]
fn constructor_fold_package_path_reads_and_writes() {
    let app = ("app.py", "from p.m import C\ndef run(): C()\n");
    let model = ("p/m.py", CLASS);
    for (init, expected) in [
        ("location = __path__[0]\n", true),
        ("__path__ = replaced\n", false),
        ("__path__ += extra\n", false),
        ("__path__.append(extra)\n", false),
        ("__path__.extend(extra)\n", false),
        ("__path__.insert(0, extra)\n", false),
        ("extend_path(__path__, __name__)\n", false),
        ("__path__[0] = extra\n", false),
    ] {
        assert_eq!(
            !site_targets(&[app, model, ("p/__init__.py", init)], "C").is_empty(),
            expected,
            "{init}"
        );
    }
    assert!(site_targets(
        &[
            app,
            model,
            ("p/__init__.py", ""),
            ("patcher.py", "import p\np.__path__ = roots\n")
        ],
        "C"
    )
    .is_empty());
}

#[test]
fn constructor_fold_stdlib_imports_ignore_non_root_namesakes() {
    assert!(!base_target(
        "from io import IOBase",
        "IOBase",
        &[("deep/io.py", "class IOBase: pass\n")]
    )
    .is_empty());
    assert!(base_target(
        "from io import IOBase",
        "IOBase",
        &[("io.py", "class IOBase: pass\n")]
    )
    .is_empty());
    let app = "from dataclasses import dataclass\n@dataclass\nclass C:\n    def __init__(self): pass\ndef run(): C()\n";
    assert_eq!(
        site_targets(&[("app.py", app), ("deep/dataclasses.py", "")], "C"),
        linked("app.py", 4)
    );
}

#[test]
fn constructor_fold_repeated_package_imports_bind_the_same_object() {
    let modules = [("a/x.py", "class Base: pass\n"), ("a/y.py", "")];
    assert!(!base_target("import a.x; import a.y", "a.x.Base", &modules).is_empty());
    assert!(base_target("import a.x; import a.y as a", "a.x.Base", &modules).is_empty());
}

#[test]
fn constructor_fold_class_bodies_run_inside_the_enclosing_function() {
    for (body, expected) in [
        ("def run():\n    class Inner:\n        x = C()\n", true),
        ("class Inner:\n    x = C()\n", false),
        (
            "def run():\n    class Inner:\n        C = factory\n        x = C()\n",
            false,
        ),
        ("def run(C):\n    class Inner:\n        x = C()\n", false),
        (
            "def run():\n    @decorate(C())\n    class Inner: pass\n",
            false,
        ),
        (
            "def run():\n    class Inner:\n        def method(self, x=C()): pass\n",
            false,
        ),
        (
            "def run():\n    class Inner:\n        def method(self, x: C()): pass\n",
            false,
        ),
    ] {
        let app = format!("{CLASS}{body}");
        assert_eq!(
            !site_targets(&[("app.py", &app)], "C").is_empty(),
            expected,
            "{body}"
        );
    }
}

#[test]
fn constructor_checks_decorators_on_called_class_and_bases() {
    let model = [("m.py", "@unknown\nclass Base: pass\n")];
    assert!(base_target("from m import Base", "Base", &model).is_empty());
    let source = format!("@unknown\n{CLASS}def run(): C()\n");
    assert!(site_targets(&[("app.py", &source)], "C").is_empty());
}

#[test]
fn constructor_program_table() {
    type Edge = (String, usize, String, String);
    type Case = (String, String, BTreeMap<String, String>, Vec<Edge>);

    let cases: Vec<Case> =
        serde_json::from_str(include_str!("constructor_tests/programs.json")).unwrap();
    assert!(cases.len() >= 88);
    let mut failures = Vec::new();
    for (id, description, programs, expected) in cases {
        let sources: Vec<_> = programs
            .iter()
            .filter(|(path, _)| !path.starts_with("../"))
            .map(|(path, source)| (path.as_str(), source.as_str()))
            .collect();
        let (marked_file, marked_line) = sources
            .iter()
            .find_map(|&(file, source)| {
                source
                    .lines()
                    .position(|line| line.contains("# SITE"))
                    .map(|i| (file, i + 1))
            })
            .unwrap();
        let graph = CallGraph::build(&fixture(&sources));
        let forward: BTreeSet<_> = graph
            .calls
            .values()
            .flatten()
            .flat_map(|site| {
                graph
                    .resolve_call_site(site)
                    .into_iter()
                    .filter_map(move |hit| {
                        (hit.kind == crate::resolution::ResolutionKind::PythonConstructorCall)
                            .then_some((hit.target, site))
                    })
            })
            .map(|(id, site)| (id, &site.caller, site.start_byte, site.end_byte))
            .collect();
        let reverse: BTreeSet<_> = graph
            .python_constructors
            .incoming()
            .map(|(id, site)| (id, &site.caller, site.start_byte, site.end_byte))
            .collect();
        if forward != reverse {
            failures.push(format!(
                "{id} {description}: forward {forward:?}, reverse {reverse:?}"
            ));
        }
        let actual: BTreeSet<Edge> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == marked_file && site.line == marked_line)
            .flat_map(|site| graph.resolve_call_site(site))
            .map(|hit| {
                assert_eq!(
                    hit.confidence,
                    crate::resolution::ResolutionConfidence::Exact,
                    "{id}"
                );
                (
                    hit.target.file.clone(),
                    hit.target.start_line,
                    hit.target.name.clone(),
                    hit.kind.as_str().to_owned(),
                )
            })
            .collect();
        let expected = expected.into_iter().collect();
        if actual != expected {
            failures.push(format!(
                "{id} {description}: expected {expected:?}, got {actual:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn constructor_nested_site_only_links_its_executing_owner() {
    let app = format!("{CLASS}def outer():\n    def inner(): C()\n    return inner\n");
    let files = fixture(&[("app.py", &app), ("decoy.py", "def C(): pass\n")]);
    let graph = CallGraph::build(&files);
    let edges: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.callee_name == "C")
        .flat_map(|site| {
            graph.resolve_call_site(site).into_iter().map(move |hit| {
                (
                    site.caller.name.as_str(),
                    hit.kind.as_str(),
                    hit.target.name.as_str(),
                )
            })
        })
        .collect();
    assert_eq!(edges, [("inner", "python_constructor_call", "__init__")]);
    let init = &graph.functions["__init__"][0];
    assert_eq!(graph.python_constructor_class(init), Some("C"));
    let callers = graph.callers_of_in_file("__init__", 2, Some("app.py"));
    assert_eq!(callers.len(), 1);
    assert_eq!((callers[0].0.name.as_str(), callers[0].1), ("inner", 1));
    let incoming = graph.resolved_caller_edges(init);
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].caller.name, "inner");
}

#[test]
fn constructor_partial_build_cache_identity_tracks_unparsed_paths() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};
    use std::fs;
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let source =
        "from sibling import Base\nclass C(Base):\n    def __init__(self): pass\ndef run(): C()\n";
    fs::write(root.join("app.py"), source).unwrap();
    let diff = r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[4]}]}"#;
    let cold = ReviewOptions::new(root.to_path_buf());
    let mut warm = ReviewOptions::new(root.to_path_buf());
    warm.cache_dir = Some(root.join(".cache"));
    let verify = |expected, label| {
        let input = load_review_inputs(&warm, diff).unwrap();
        assert_eq!(input.files.len(), 1);
        let build = |opts| {
            build_context(&input, opts)
                .unwrap()
                .ctx
                .cpg
                .call_graph
                .resolve_callers("__init__", "app.py")
                .len()
        };
        assert_eq!(build(&cold), expected, "cold: {label}");
        assert_eq!(build(&warm), expected, "warm: {label}");
    };
    let sibling = root.join("sibling.py");
    verify(1, "initial");
    for (label, bytes) in [
        ("plain source", b"class Other: pass\n".to_vec()),
        ("ignored source", b"class Other: pass\n".to_vec()),
        ("non-UTF-8 source", vec![255]),
        ("oversized source", vec![b' '; 2 * 1024 * 1024 + 1]),
        #[cfg(unix)]
        ("unreadable source", b"class Other: pass\n".to_vec()),
    ] {
        if label == "ignored source" {
            fs::write(root.join(".gitignore"), "sibling.py\n").unwrap();
        }
        fs::write(&sibling, bytes).unwrap();
        #[cfg(unix)]
        if label == "unreadable source" {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&sibling, fs::Permissions::from_mode(0)).unwrap();
        }
        let empty = crate::repo_loader::scope_graph_build_inputs(root, &BTreeMap::new());
        assert!(!empty
            .manifest_hashes
            .contains_key("python-source-inventory"));
        verify(0, label);
        fs::remove_file(&sibling).unwrap();
        verify(1, "removed");
        if label == "ignored source" {
            fs::remove_file(root.join(".gitignore")).unwrap();
        }
    }
}

#[test]
fn constructor_listing_failure_and_non_source_package_obstructions() {
    use std::fs;
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let app =
        "from vendor import Base\nclass C(Base):\n    def __init__(self): pass\ndef run(): C()\n";
    let files = fixture(&[("app.py", app)]);
    let callers = |root| {
        let authority = crate::repo_loader::scope_graph_build_inputs(root, &files);
        CallGraph::build_with_scope_graph_inputs(&files, Some(&authority))
            .resolve_callers("__init__", "app.py")
            .len()
    };
    assert_eq!(callers(root), 1);
    fs::create_dir(root.join("vendor")).unwrap();
    assert_eq!((callers(root), callers(&root.join("missing"))), (0, 0));
}

#[test]
fn constructor_package_route_refuses_unparsed_initializers() {
    use std::fs;
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    fs::create_dir(root.join("p")).unwrap();
    fs::write(root.join("p/model.py"), CLASS).unwrap();
    let files = fixture(&[
        ("app.py", "from p.model import C\ndef run(): C()\n"),
        ("p/model.py", CLASS),
    ]);
    let callers = || {
        let inputs = crate::repo_loader::scope_graph_build_inputs(root, &files);
        CallGraph::build_with_scope_graph_inputs(&files, Some(&inputs))
            .resolve_callers("__init__", "p/model.py")
            .len()
    };
    assert_eq!(callers(), 1);
    let mut observed = Vec::new();
    for init in ["__init__.pyc", "__init__.abi3.so", "__init__.pyd"] {
        let path = root.join("p").join(init);
        fs::write(&path, []).unwrap();
        observed.push((init, callers()));
        fs::remove_file(path).unwrap();
    }
    assert!(observed.iter().all(|(_, hits)| *hits == 0), "{observed:?}");
}

#[test]
fn constructor_all_test_mocks_leave_other_files_unchanged() {
    let app = ("app.py", "from model import C\ndef run(): C()\n");
    let model = ("model.py", CLASS);
    for (patch, expected) in [
        ("from unittest.mock import patch\ndef test_run():\n    with patch('model.C', object): pass\n", true),
        ("from unittest import mock\n@mock.patch('model.C', object)\ndef test_run(): pass\n", true),
        ("from unittest.mock import patch\ndef test_run():\n    with patch.object(C, '__init__', object): pass\n", true),
        ("from unittest.mock import patch\npatch('model.C', object).start()\n", true),
        ("def patch(*args): pass\ndef test_run():\n    with patch('model.C', object): pass\n", true),
    ] {
        let patch = format!("from model import C\n{patch}");
        assert_eq!(
            !site_targets(&[app, model, ("tests/test_model.py", &patch)], "C").is_empty(),
            expected,
            "{patch}"
        );
    }
}

#[test]
fn constructor_fold_loader_keeps_unrelated_unreadable_sources_outside_the_proof() {
    use std::fs;
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    fs::write(root.join("app.py"), "from model import C\ndef run(): C()\n").unwrap();
    fs::write(root.join("model.py"), CLASS).unwrap();
    fs::write(
        root.join("latin1.py"),
        b"# coding: latin-1\nvalue = '\xe9'\n",
    )
    .unwrap();
    fs::write(root.join("oversized.py"), vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("model.py", root.join("alias.py")).unwrap();
    let loaded = crate::repo_loader::load_repo(root).unwrap();
    for path in ["latin1.py", "oversized.py"] {
        assert!(!loaded.files.contains_key(path));
    }
    let graph =
        CallGraph::build_with_scope_graph_inputs(&loaded.files, loaded.scope_graph_inputs.as_ref());
    assert_eq!(graph.resolve_callers("__init__", "model.py").len(), 1);
    fs::write(
        root.join("patcher.py"),
        "from model import C\nC.__init__ = patched\n",
    )
    .unwrap();
    let loaded = crate::repo_loader::load_repo(root).unwrap();
    let graph =
        CallGraph::build_with_scope_graph_inputs(&loaded.files, loaded.scope_graph_inputs.as_ref());
    assert!(graph.resolve_callers("__init__", "model.py").is_empty());
}

#[test]
fn constructor_fold_unloaded_route_components_refuse_only_the_dependent_call() {
    let app = format!("from p.m import D\n{CLASS}def run():\n    C()\n    D()\n");
    let model = "from p.base import Base\nclass D(Base):\n    def __init__(self): pass\n";
    let sources = [
        ("app.py", app.as_str()),
        ("p/m.py", model),
        ("p/base.py", "class Base: pass\n"),
        ("p/__init__.py", ""),
    ];
    let mut inputs =
        crate::call_graph::ScopeGraphBuildInputs::from_files_convention(&fixture(&sources));
    inputs.python_source_paths = Some(std::sync::Arc::new(
        sources.iter().map(|&(path, _)| path.to_owned()).collect(),
    ));
    for missing in ["unrelated.py", "p/m.py", "p/base.py", "p/__init__.py"] {
        let partial: Vec<_> = sources
            .iter()
            .copied()
            .filter(|&(path, _)| path != missing)
            .collect();
        let graph = CallGraph::build_with_scope_graph_inputs(&fixture(&partial), Some(&inputs));
        assert_eq!(graph.resolve_callers("__init__", "app.py").len(), 1);
        assert_eq!(
            graph.resolve_callers("__init__", "p/m.py").len(),
            usize::from(missing == "unrelated.py"),
            "{missing}"
        );
    }
}

#[path = "constructor_tests/round2_tests.rs"]
mod round2_tests;

#[path = "constructor_tests/import_tests.rs"]
mod import_tests;
