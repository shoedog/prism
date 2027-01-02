use super::{targets, targets_in, CALL, DEF};

const DOTTED: &str = "import top.sub.mod as m\ndef go(x):\n    return m.f(x)\n";
const EXACT: &[&str] = &["top/sub/mod.py Exact"];

fn resolve(
    caller: &str,
    root: &str,
    parent: &str,
    module: &str,
    extras: &[(&str, &str)],
) -> Vec<String> {
    let mut files = vec![
        ("app.py", caller),
        ("top/__init__.py", root),
        ("top/sub/__init__.py", parent),
        ("top/sub/mod.py", module),
        ("top/sub/other.py", "mod = object()\n"),
    ];
    files.extend_from_slice(extras);
    let loaded: Vec<_> = files.iter().map(|(path, _)| *path).collect();
    targets(&files, &loaded)
}

fn check(cases: &[(&str, Vec<String>, &[&str])]) {
    let errors: Vec<_> = cases
        .iter()
        .filter_map(|(label, got, want)| {
            (got != want).then(|| format!("{label}: got {got:?}, expected {want:?}"))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn python_loading_checks_alternates_for_the_full_module_and_loads_regular_packages() {
    let alternate = "def f(value): return 0\n";
    check(&[
        (
            "unrelated flat root suffix",
            resolve(CALL, "", "", DEF, &[("elsewhere/top.py", alternate)]),
            EXACT,
        ),
        (
            "full flat suffix",
            resolve(
                CALL,
                "",
                "",
                DEF,
                &[("elsewhere/top/sub/mod.py", alternate)],
            ),
            &[],
        ),
        (
            "alternate regular root",
            resolve(CALL, "", "", DEF, &[("elsewhere/top/__init__.py", "")]),
            &[],
        ),
        (
            "competing target",
            resolve(CALL, "", "", DEF, &[("top/sub/mod/__init__.py", alternate)]),
            &[],
        ),
        (
            "missing root initializer",
            targets(
                &[
                    ("app.py", CALL),
                    ("top/sub/__init__.py", ""),
                    ("top/sub/mod.py", DEF),
                ],
                &["app.py", "top/sub/__init__.py", "top/sub/mod.py"],
            ),
            &[],
        ),
        (
            "both packages loaded",
            resolve(CALL, "", "", DEF, &[]),
            EXACT,
        ),
    ]);
}

#[test]
fn python_loading_preserves_path_and_module_registry_guards() {
    let mut cases = Vec::new();
    for (label, safe, unsafe_init) in [
        ("path", "sub = object()\n", "__path__ = []\n"),
        (
            "path via namespace",
            "globals().update(sub=object())\n",
            "globals().update(__path__=[])\n",
        ),
        (
            "registry",
            "class Other: modules = {}\no = Other()\no.modules['top.sub.mod'] = object()\n",
            "import sys as s\ns.modules['top.sub.mod'] = object()\n",
        ),
        (
            "registry from import",
            "from top.sub.other import mod as modules\n",
            "from sys import modules as registry\nregistry['top.sub.mod'] = object()\n",
        ),
        (
            "computed attribute write",
            "",
            "import top\nsetattr(top, input(), object())\n",
        ),
    ] {
        cases.push((label, resolve(CALL, safe, "", DEF, &[]), EXACT));
        cases.push((label, resolve(CALL, unsafe_init, "", DEF, &[]), &[][..]));
        cases.push((label, resolve(CALL, "", unsafe_init, DEF, &[]), &[][..]));
    }
    let star = "from .other import *\n";
    cases.extend([
        (
            "unused module dictionary",
            resolve(CALL, "globals()\n", "", DEF, &[]),
            EXACT,
        ),
        (
            "read of the module dictionary",
            resolve(CALL, "globals().get('sub')\n", "", DEF, &[]),
            EXACT,
        ),
        (
            "ordinary star",
            resolve(
                CALL,
                star,
                "",
                DEF,
                &[("top/other.py", "__all__ = ['sub']\nsub = object()\n")],
            ),
            EXACT,
        ),
    ]);
    check(&cases);
}

#[test]
fn python_from_import_reads_only_the_named_package_attribute() {
    let mut cases = Vec::new();
    for (label, root, parent) in [
        ("stars", "from .other import *\n", "from .other import *\n"),
        (
            "getattr",
            "def __getattr__(name): return object()\n",
            "def __getattr__(name): return object()\n",
        ),
        ("own binding", "sub = object()\n", "mod = object()\n"),
        (
            "global declaration",
            "def assign():\n    global sub\n    sub = object()\n",
            "def assign():\n    global mod\n    mod = object()\n",
        ),
        (
            "globals",
            "globals()['sub'] = object()\n",
            "globals()['mod'] = object()\n",
        ),
        ("known external write", "", ""),
    ] {
        let extras: &[(&str, &str)] = &[("top/other.py", "sub = object()\n")];
        if label == "known external write" {
            cases.push((
                label,
                resolve(
                    CALL,
                    root,
                    parent,
                    DEF,
                    &[("writer.py", "import top\ntop.sub = object()\n")],
                ),
                EXACT,
            ));
            cases.push((
                label,
                resolve(
                    CALL,
                    root,
                    parent,
                    DEF,
                    &[(
                        "writer.py",
                        "import top.sub as package\npackage.mod = object()\n",
                    )],
                ),
                &[][..],
            ));
        } else {
            cases.push((label, resolve(CALL, root, "", DEF, extras), EXACT));
            cases.push((label, resolve(CALL, "", parent, DEF, extras), &[][..]));
            cases.push((label, resolve(DOTTED, root, "", DEF, extras), &[][..]));
        }
    }
    check(&cases);
}

#[test]
fn python_relative_from_import_reads_one_attribute() {
    let init = "def __getattr__(name): return object()\n";
    let caller = "from . import mod as m\ndef go(x):\n    return m.f(x)\n";
    let resolve = |root, parent| {
        let files = [
            (
                "app.py",
                "from top.sub import consumer\ndef go(x):\n    consumer.go(x)\n",
            ),
            ("top/__init__.py", root),
            ("top/sub/__init__.py", parent),
            ("top/sub/consumer.py", caller),
            ("top/sub/mod.py", DEF),
        ];
        // Use the inner call, while retaining a repository-root package layout.
        super::targets_in(&files, &files.map(|(path, _)| path), "top/sub/consumer.py")
    };
    check(&[
        (
            "relative from skips root attribute",
            resolve(init, ""),
            EXACT,
        ),
        (
            "relative from reads parent attribute",
            resolve("", init),
            &[],
        ),
    ]);
}

#[test]
fn python_dotted_alias_reads_each_package_attribute() {
    check(&[
        (
            "unrelated attrs",
            resolve(DOTTED, "other = 1\n", "other = 2\n", DEF, &[]),
            EXACT,
        ),
        (
            "root attr",
            resolve(
                DOTTED,
                "from types import SimpleNamespace\nfrom . import sub\nsub = SimpleNamespace(mod=SimpleNamespace(f=lambda x: 0))\n",
                "",
                DEF,
                &[],
            ),
            &[],
        ),
        (
            "immediate parent attr",
            resolve(
                DOTTED,
                "",
                "from types import SimpleNamespace\nfrom . import mod\nmod = SimpleNamespace(f=lambda x: 0)\n",
                DEF,
                &[],
            ),
            &[],
        ),
    ]);
}

#[test]
fn python_namespace_checks_follow_the_binding_and_execution_scope() {
    let mut cases = Vec::new();
    for (label, safe, unsafe_code) in [
        ("vars in a function", "def helper(name): return vars()[name]\n", "vars()[input()] = object()\n"),
        ("locals in a function", "def helper(name): return locals()[name]\n", "locals()[input()] = object()\n"),
        ("function local named vars", "def helper():\n    vars = dict\n    return vars()\n", "class C:\n    snapshot = vars()\n"),
        ("globals parameter", "def helper(globals): return globals()\n", "def helper(): return globals()\n"),
        ("exec parameter", "def helper(exec): return exec('')\n", "def helper():\n    run = exec\n    run('')\n"),
        ("locals default executes outside function", "def helper():\n    def inner(d=locals()): pass\n", "def helper(d=locals()): pass\n"),
        ("class body inside function", "def helper():\n    class C:\n        def method(self): return vars()\n", "def helper():\n    class C:\n        snapshot = locals()\n"),
        ("vars with argument", "vars(object)\n", "vars()\n"),
        ("keyword and attributes", "def helper(obj):\n    obj.inspect(vars=1, globals=2, exec=3, locals=4)\n    obj.globals()\n    obj.exec('')\n    return obj.modules\n", "import sys\nsys.modules\n"),
        ("module variables", "globals = 1\nvars = 2\nexec = 3\nlocals = 4\n", "locals(*())[input()] = object()\n"),
        ("alias of builtin", "from builtins import vars as snapshot\ndef helper(): return snapshot()\n", "from builtins import globals as snapshot\nsnapshot()[input()] = object()\n"),
        ("lambda body and default", "snapshot = lambda: vars()\n", "snapshot = lambda table=vars(): table\n"),
        ("comprehension body and first iterable", "snapshots = [vars() for i in range(1)]\n", "snapshots = [i for i in vars()]\n"),
        ("shadowed sys alias", "import sys as s\ndef helper(s): return s.platform\n", "import sys as s\ndef helper(s): return s.modules\n"),
        ("sys receiver", "def helper(sys): return sys.modules\n", "def helper():\n    import sys as s\n    return (s).modules\n"),
        ("eval", "def helper(eval): return eval('')\n", "eval('globals().clear()')\n"),
        ("builtins module", "def helper(builtins): return builtins.globals()\n", "import builtins\ndef helper(): builtins.exec('')\n"),
        ("global statement", "def helper():\n    exec = print\n    exec('')\n", "def helper():\n    global exec\n    exec('')\n"),
        ("builtin as a value", "table = vars(object)\n", "snapshot = vars\n"),
        ("parentheses", "table = (vars)(object)\n", "table = (vars)()\n"),
        ("later and nested iterable", "x = [i for j in range(1) for i in vars()]\n", "x = [i for i in (j for j in vars())]\n"),
        ("from sys import modules", "def helper(modules): return modules\n", "from sys import modules as registry\n"),
    ] {
        cases.push((label, resolve(&format!("{CALL}{safe}"), "", "", DEF, &[]), EXACT));
        cases.push((label, resolve(&format!("{CALL}{unsafe_code}"), "", "", DEF, &[]), &[][..]));
        cases.push((label, resolve(CALL, "", safe, DEF, &[]), EXACT));
        cases.push((label, resolve(CALL, "", unsafe_code, DEF, &[]), &[][..]));
        cases.push((label, resolve(CALL, "", "", &format!("{DEF}{safe}"), &[]), EXACT));
        cases.push((label, resolve(CALL, "", "", &format!("{DEF}{unsafe_code}"), &[]), &[][..]));
    }
    check(&cases);
}

#[test]
fn python_module_calls_inside_other_scopes_of_a_function() {
    let import = "from top.sub import mod as m\n";
    let at = |code: &str| resolve(&format!("{import}{code}"), "", "", DEF, &[]);
    check(&[
        (
            "lambda",
            at("def go():\n    return lambda x: m.f(x)\n"),
            EXACT,
        ),
        (
            "comprehension",
            at("def go(xs):\n    return [m.f(x) for x in xs]\n"),
            EXACT,
        ),
        (
            "nested function",
            at("def go():\n    def inner(x):\n        return m.f(x)\n"),
            EXACT,
        ),
        (
            "default value",
            at("def go():\n    def inner(x=m.f(1)): pass\n"),
            &[],
        ),
        (
            "class suite",
            at("def go():\n    class C:\n        x = m.f(1)\n"),
            &[],
        ),
        (
            "mangled head",
            resolve(
                "from top.sub import mod as __m\nclass C:\n    def go(self): return __m.f(1)\n",
                "",
                "",
                DEF,
                &[],
            ),
            &[],
        ),
    ]);
}

#[test]
fn python_module_calls_in_a_test_package_read_its_initializer() {
    let at = |init: &str| {
        let files = [
            (
                "tests/test_app.py",
                "from tests.pkg import mod as m\ndef go(x):\n    return m.f(x)\n",
            ),
            ("tests/__init__.py", ""),
            ("tests/pkg/__init__.py", init),
            ("tests/pkg/mod.py", DEF),
        ];
        targets_in(&files, &files.map(|(path, _)| path), "tests/test_app.py")
    };
    check(&[
        ("plain", at(""), &["tests/pkg/mod.py Exact"]),
        ("search path", at("__path__.insert(0, 'redirect')\n"), &[]),
        (
            "attribute",
            at("import tests.pkg as own\nown.mod = object()\n"),
            &[],
        ),
    ]);
}

#[test]
fn python_rule_seven_leaves_function_reexports_refused() {
    let extras = &[("implementation.py", DEF)];
    check(&[
        (
            "definition in the imported module",
            resolve(
                CALL,
                "def __getattr__(name): return object()\n",
                "",
                DEF,
                extras,
            ),
            EXACT,
        ),
        (
            "function re-export",
            resolve(
                CALL,
                "def __getattr__(name): return object()\n",
                "",
                "from implementation import f\n",
                extras,
            ),
            &[],
        ),
    ]);
}
