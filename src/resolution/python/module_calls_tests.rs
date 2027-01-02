//! Small programs for `module_calls` (#1087), in the format of `name_reads_tests`.

use crate::call_graph::CallGraph;

#[test]
fn a_call_through_an_import_has_the_function_that_the_modules_bind() {
    super::name_reads_tests::check(include_str!("name_reads_tests/module_calls.json"));
}

fn targets(files: &[(&str, &str)], changed: &[&str]) -> Vec<String> {
    targets_in(files, changed, "app.py")
}

fn targets_in(files: &[(&str, &str)], changed: &[&str], caller: &str) -> Vec<String> {
    let dir = tempfile::TempDir::new().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let changed: Vec<_> = changed
        .iter()
        .map(|f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let options = crate::api::ReviewOptions::new(dir.path());
    let inputs = crate::api::load_review_inputs(&options, &diff).unwrap();
    let graph =
        CallGraph::build_with_scope_graph_inputs(&inputs.files, Some(&inputs.scope_graph_inputs));
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.file == caller && site.callee_name == "f")
        .unwrap();
    let resolved = graph.resolve_call_site_full(site).resolved;
    resolved
        .iter()
        .map(|callee| format!("{} {:?}", callee.target.file, callee.confidence))
        .collect()
}

/// The listing names `top/sub/__init__.py`, which the review did not load: it may bind `mod` otherwise.
#[test]
fn a_package_file_that_is_not_loaded_proves_nothing() {
    let files = [
        (
            "app.py",
            "from top.sub import mod\n\n\ndef go():\n    return mod.f()\n",
        ),
        ("top/__init__.py", ""),
        ("top/sub/__init__.py", ""),
        ("top/sub/mod.py", "def f():\n    return 1\n"),
        ("lib.py", "def f():\n    return 2\n"),
    ];
    let mut loaded = vec!["app.py", "top/sub/mod.py", "lib.py"];
    assert!(targets(&files, &loaded).is_empty());
    loaded.extend(["top/__init__.py", "top/sub/__init__.py"]);
    assert_eq!(targets(&files, &loaded), ["top/sub/mod.py Exact"]);
}

const CALL: &str = "from top.sub import mod as m\ndef go(x):\n    return m.f(x)\n";
const DEF: &str = "def f(value):\n    return value\n";

fn refuses(cases: &[(&str, &str, &str, &str, &str, &str)]) {
    let mut failures = Vec::new();
    for &(label, caller, root, package, module, writer) in cases {
        let files = [
            ("app.py", caller),
            ("top/__init__.py", root),
            ("top/sub/__init__.py", package),
            ("top/sub/mod.py", module),
            ("top/sub/other.py", "mod = object()\n"),
            ("writer.py", writer),
        ];
        let loaded: Vec<_> = files.iter().map(|(path, _)| *path).collect();
        let got = targets(&files, &loaded);
        if !got.is_empty() {
            failures.push(format!("{label}: {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_module_calls_refuse_stars_in_packages() {
    refuses(&[
        (
            "star first",
            CALL,
            "",
            "from .other import *\nfrom . import mod\n",
            DEF,
            "",
        ),
        (
            "star last",
            CALL,
            "",
            "from . import mod\nfrom .other import *\n",
            DEF,
            "",
        ),
        (
            "unread star",
            CALL,
            "",
            "from nowhere import *\nfrom . import mod\n",
            DEF,
            "",
        ),
    ]);
}

#[test]
fn python_module_calls_refuse_module_namespace_writes() {
    refuses(&[
        ("computed parent setattr", CALL, "", "", DEF, "import top\nsetattr(top, input(), object())\n"),
        ("computed parent delattr", CALL, "", "", DEF, "import top\ndelattr(top, input())\n"),
        ("computed target delattr", CALL, "", "", DEF, "from top.sub import mod\ndelattr(mod, input())\n"),
        ("module dict", CALL, "", "", DEF, "from top.sub import mod\nmod.__dict__['f'] = lambda x: 0\n"),
        ("vars of module", CALL, "", "", DEF, "from top.sub import mod\nvars(mod)[input()] = lambda x: 0\n"),
        ("alias of module dict", CALL, "", "", DEF, "from top.sub import mod\nns = mod.__dict__\nns['f'] = lambda x: 0\n"),
        ("patch.multiple", CALL, "", "", DEF, "from unittest.mock import patch\nfrom top.sub import mod\npatched = patch.multiple(mod, f=lambda x: 0)\npatched.start()\n"),
    ]);
}

#[test]
fn python_module_calls_refuse_dynamic_namespaces() {
    let mut failures = Vec::new();
    for write in [
        "globals()['m'] = object()",
        "locals()['m'] = object()",
        "vars()['m'] = object()",
        "exec('m = object()')",
        "import sys\nsys.modules['top.sub.mod'] = object()",
    ] {
        let caller = format!("{CALL}{write}\n");
        let files = [
            ("app.py", caller.as_str()),
            ("top/__init__.py", ""),
            ("top/sub/__init__.py", ""),
            ("top/sub/mod.py", DEF),
        ];
        let loaded: Vec<_> = files.iter().map(|(path, _)| *path).collect();
        let got = targets(&files, &loaded);
        if !got.is_empty() {
            failures.push(format!("{write}: {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn python_module_calls_refuse_unproved_package_and_module_bindings() {
    let files = [
        ("app.py", CALL),
        (
            "top/__init__.py",
            "def __getattr__(name): return object()\n",
        ),
        ("top/sub/__init__.py", ""),
        ("top/sub/mod.py", DEF),
    ];
    assert_eq!(
        targets(&files, &files.map(|(path, _)| path)),
        ["top/sub/mod.py Exact"],
    );
    refuses(&[
        ("root replaces submodule", CALL, "import sys\nsys.modules['top.sub.mod'] = object()\n", "", DEF, ""),
        ("module getattr", CALL, "", "", "def __getattr__(name): return lambda x: 0\nfrom app import go\ngo(1)\ndef f(value): return value\n", "import top.sub.mod\n"),
        ("other binding first", CALL, "", "mod = object()\nfrom . import mod\n", DEF, ""),
        ("other binding last", CALL, "", "from . import mod\nmod = object()\n", DEF, ""),
        ("same name from two imports", CALL, "", "from . import mod\nfrom .other import mod\n", DEF, ""),
        ("same name from two imports, reversed", CALL, "", "from .other import mod\nfrom . import mod\n", DEF, ""),
        ("conditional import", "if False:\n    from top.sub import mod as m\ndef go(x):\n    return m.f(x)\n", "", "", DEF, ""),
        ("uncalled function import", "def unused():\n    from top.sub import mod as m\ndef go(x):\n    return m.f(x)\n", "", "", DEF, ""),
        ("local conditional import", "def go(x):\n    if False:\n        from top.sub import mod as m\n    return m.f(x)\n", "", "", DEF, ""),
        ("local late import", "def go(x):\n    m.f(x)\n    from top.sub import mod as m\n", "", "", DEF, ""),
    ]);
}

#[test]
fn python_module_calls_leave_function_reexports_and_decorators_to_the_ladder() {
    refuses(&[
        (
            "reexport",
            CALL,
            "",
            "",
            "from writer import f\n",
            "def f(x): return x\n",
        ),
        (
            "ordinary decorator",
            CALL,
            "",
            "",
            "def replace(f): return lambda x: 0\n@replace\ndef f(x): return x\n",
            "",
        ),
        (
            "typing.final",
            CALL,
            "",
            "",
            "from typing import final\n@final\ndef f(x): return x\n",
            "",
        ),
    ]);
}

#[path = "module_calls_tests/steps.rs"]
mod steps;

#[test]
fn python_module_calls_respect_lexical_bindings() {
    let import = "from top.sub import mod as m\n";
    let locals = [
        ("parameter", "def go(m):\n    return m.f()\n"),
        (
            "exception",
            "def go():\n    try: pass\n    except Exception as m: m.f()\n",
        ),
        (
            "pattern",
            "def go(x):\n    match x:\n        case [m]: m.f()\n",
        ),
        ("walrus", "def go(x):\n    (m := x)\n    m.f()\n"),
        (
            "class attribute",
            "def go(x):\n    class C:\n        m = x\n        y = m.f()\n",
        ),
        (
            "comprehension",
            "def go(xs):\n    return [m.f() for m in xs]\n",
        ),
    ];
    for (label, body) in locals {
        let caller = format!("{import}{body}");
        refuses(&[(label, &caller, "", "", DEF, "")]);
    }
    let caller = "def go(x):\n    from top.sub import mod as m\n    return m.f(x)\n";
    let files = [
        ("app.py", caller),
        ("top/__init__.py", ""),
        ("top/sub/__init__.py", ""),
        ("top/sub/mod.py", DEF),
    ];
    assert_eq!(
        targets(&files, &files.map(|(path, _)| path)),
        ["top/sub/mod.py Exact"]
    );
}

type Sources = std::collections::BTreeMap<String, String>;
type Parsed = std::collections::BTreeMap<String, crate::ast::ParsedFile>;

fn sources() -> Sources {
    let mut sources: Sources = [
        ("app.py", CALL),
        ("top/__init__.py", ""),
        ("top/sub/__init__.py", ""),
        ("top/sub/mod.py", DEF),
    ]
    .map(|(path, text)| (path.to_owned(), text.to_owned()))
    .into();
    sources.extend((0..12).map(|i| (format!("extra{i}.py"), "# outside scope\n".into())));
    sources
}

fn parse(sources: &Sources) -> Parsed {
    sources
        .iter()
        .map(|(path, text)| {
            let parsed =
                crate::ast::ParsedFile::parse(path, text, crate::languages::Language::Python)
                    .unwrap();
            (path.clone(), parsed)
        })
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Snapshot {
    targets: std::collections::BTreeSet<(
        String,
        usize,
        &'static str,
        crate::resolution::ResolutionConfidence,
    )>,
    formals: std::collections::BTreeSet<(String, String)>,
}

fn snapshot(cpg: &crate::cpg::CodePropertyGraph) -> Snapshot {
    use petgraph::visit::EdgeRef;

    let graph = &cpg.call_graph;
    let targets = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.file == "app.py" && site.callee_name == "f")
        .flat_map(|site| graph.resolve_call_site_full(site).resolved)
        .map(|callee| {
            (
                callee.target.file.clone(),
                callee.target.start_line,
                callee.kind.as_str(),
                callee.confidence,
            )
        })
        .collect();
    let formals = cpg
        .graph
        .edge_references()
        .filter(|edge| matches!(edge.weight(), crate::cpg::CpgEdge::DataFlow(_)))
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.file == "app.py"
                && from.path.base == "x"
                && to.file != "app.py"
                && to.kind == crate::data_flow::VarAccessKind::Def)
                .then_some((to.file, to.path.base))
        })
        .collect();
    Snapshot { targets, formals }
}

fn certain(formal: &str) -> Snapshot {
    Snapshot {
        targets: [(
            "top/sub/mod.py".into(),
            1,
            "import_qualified",
            crate::resolution::ResolutionConfidence::Exact,
        )]
        .into(),
        formals: [("top/sub/mod.py".into(), formal.into())].into(),
    }
}

#[test]
fn python_module_calls_cached_and_partial_edits_match_cold() {
    use crate::cpg::CodePropertyGraph;
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};

    let cache = tempfile::tempdir().unwrap();
    let mut sources = sources();
    let initial = CodePropertyGraph::build(&parse(&sources));
    assert_eq!(snapshot(&initial), certain("value"));
    save_cache(
        &initial,
        &compute_file_hashes(&sources),
        false,
        cache.path(),
    )
    .unwrap();
    drop(initial);

    let init = "top/sub/__init__.py";
    for (path, text, expected) in [
        (
            init,
            "from . import mod\nmod = object()\n",
            Snapshot::default(),
        ),
        (init, "from . import mod\n", certain("value")),
        (
            "top/sub/mod.py",
            "def f(renamed, extra=0):\n    return renamed\n",
            certain("renamed"),
        ),
        (
            "app.py",
            "from top.sub import other as m\ndef go(x):\n    return m.f(x)\n",
            Snapshot::default(),
        ),
        ("app.py", CALL, certain("renamed")),
    ] {
        sources.insert(path.into(), text.into());
        let files = parse(&sources);
        let hashes = compute_file_hashes(&sources);
        let cold = CodePropertyGraph::build(&files);
        assert_eq!(snapshot(&cold), expected, "{path} cold");
        drop(cold);
        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("{path}: expected a partial hit");
        };
        assert_eq!(changed_files, [path.to_owned()].into());
        let partial = CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &files,
            None,
        );
        assert_eq!(snapshot(&partial), expected, "{path} partial");
        save_cache(&partial, &hashes, false, cache.path()).unwrap();
        let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
            panic!("{path}: expected a stored hit");
        };
        assert_eq!(snapshot(&stored), expected, "{path} stored");
    }
}

#[test]
fn python_module_calls_scoped_require_loaded_initializers() {
    use crate::call_graph::ScopeGraphBuildInputs;
    use crate::cpg::CpgContext;
    use crate::diff::DiffInput;
    use std::sync::Arc;

    let mut files = parse(&sources());
    let mut inputs = ScopeGraphBuildInputs::from_files_convention(&files);
    inputs.python_source_paths = Some(Arc::new(files.keys().cloned().collect()));
    let diff =
        DiffInput::parse_unified_diff("--- a/app.py\n+++ b/app.py\n@@ -3 +3 @@\n-old\n+new\n");
    for missing in [None, Some("top/sub/__init__.py"), Some("top/__init__.py")] {
        let unloaded = missing.map(|path| (path, files.remove(path).unwrap()));
        let scoped = CpgContext::build_scoped_with_scope_inputs(&files, &diff, None, Some(&inputs));
        let scope = scoped.scope.as_ref().expect("expected a scoped build");
        assert!(scope.scoped_files.contains("app.py"));
        assert!(scope.scoped_files.contains("top/sub/mod.py"));
        let expected = if missing.is_some() {
            Snapshot::default()
        } else {
            certain("value")
        };
        assert_eq!(snapshot(&scoped.cpg), expected, "{missing:?}");
        drop(scoped);
        if let Some((path, parsed)) = unloaded {
            files.insert(path.into(), parsed);
        }
    }
}
