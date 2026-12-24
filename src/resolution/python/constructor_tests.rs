use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use std::collections::BTreeMap;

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
        ("def run():\n    class Inner:\n        x = C()\n", false),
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
fn constructor_global_reads_and_potential_class_writes_are_distinguished() {
    let supported = format!("{CLASS}def run():\n    global C\n    return C()\n");
    assert_eq!(
        site_targets(&[("app.py", &supported)], "C"),
        linked("app.py", 2)
    );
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
fn constructor_scope_fallback_keeps_authority_over_unloaded_product_sources() {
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
    assert!(fallback
        .cpg
        .call_graph
        .resolve_callers("__init__", "app.py")
        .is_empty());
    let convention = crate::cpg::CpgContext::build_scoped(&files, &diff, None);
    assert_eq!(
        convention
            .cpg
            .call_graph
            .resolve_callers("__init__", "app.py")
            .len(),
        1
    );
}
