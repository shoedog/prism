//! The main-guard terminal idiom: `uvicorn` imports and the one handoff call in a module-level
//! `if __name__ == "__main__":` block that holds nothing else exempts the handoff. Every other
//! import that is not a direct module or function-body statement keeps main's behaviour (the
//! handoff escapes), whatever the terminal.
use super::constructor_rules::{
    app_id, incomplete, query, record, row, row_result, site, CHILD, IMPORTS, INCLUDE,
};
use super::escape_rules::{escape_case, unproven, DIRECT, ESCAPED};
use super::*;
use serde_json::json;

pub(super) const MAIN: &str = "if __name__ == '__main__':\n";
const LOCAL: &str = "def local_run(target):\n    target.router.routes.clear()\n";

/// Rows whose handoff is not the escape record at `anchor`, by row source.
pub(super) fn escapes_at(rows: &[(&str, String)], anchor: &str) -> Vec<String> {
    rows.iter()
        .filter(|(prelude, use_app)| {
            escape_case("entry.py", prelude, use_app, Some((anchor, "app")), &[]).is_some()
        })
        .map(|(prelude, use_app)| format!("not escaped:\n{prelude}{use_app}"))
        .collect()
}

/// Rows whose handoff is not the escape record at the call's `(app)`, by row source.
fn escapes(rows: &[(&str, String)]) -> Vec<String> {
    escapes_at(rows, "(app)")
}

/// Rows whose handoff is not exempt, by row source.
pub(super) fn exempt(rows: &[(&str, String)]) -> Vec<String> {
    rows.iter()
        .filter(|(prelude, use_app)| escape_case("entry.py", prelude, use_app, None, &[]).is_some())
        .map(|(prelude, use_app)| format!("not exempt:\n{prelude}{use_app}"))
        .collect()
}

/// Rows whose application does not escape at exactly the two `app` reads of `first` and then
/// `second`, with `/direct` withheld as `receiver_unproven`, by row source.
pub(super) fn escapes_twice(rows: &[(&str, String)], first: &str, second: &str) -> Vec<String> {
    rows.iter()
        .filter_map(|(prelude, use_app)| {
            let source =
                format!("{IMPORTS}{prelude}app = FastAPI()\n{CHILD}{use_app}{INCLUDE}\n{DIRECT}");
            let table = query(&[("entry.py", source.as_str())], None).unwrap();
            let app = app_id("entry.py", &source, "app");
            let want = json!([
                record(&app, site("entry.py", &source, first, "app"), ESCAPED),
                record(&app, site("entry.py", &source, second, "app"), ESCAPED)
            ]);
            let direct = row(&table, "/direct");
            (incomplete(&table) != Some(want)
                || direct.receiver != unproven(Reason::ReceiverUnproven)
                || row_result(direct) != json!([true, "receiver_unproven", []]))
            .then(|| format!("not escaped twice:\n{prelude}{use_app}"))
        })
        .collect()
}

/// Rows whose application is refused before the escape accounting (a read in a nested
/// function or a lambda), pinned as that refusal: no escape record, `/direct` an unsupported
/// registration and one `receiver_unproven` diagnostic, at the `include_router` mount, by row
/// source.
fn refused_before_escape(rows: &[(&str, String)]) -> Vec<String> {
    rows.iter()
        .filter_map(|(prelude, use_app)| {
            let source =
                format!("{IMPORTS}{prelude}app = FastAPI()\n{CHILD}{use_app}{INCLUDE}\n{DIRECT}");
            let table = query(&[("entry.py", source.as_str())], None).unwrap();
            let direct = row(&table, "/direct");
            let mount = site("entry.py", &source, INCLUDE, INCLUDE);
            let diagnostics: Vec<_> = table
                .summary()
                .diagnostics
                .iter()
                .map(|d| (d.site.clone(), d.reason))
                .collect();
            (incomplete(&table).is_some()
                || direct.receiver != unproven(Reason::ReceiverUnproven)
                || row_result(direct) != json!([true, "unsupported_registration", []])
                || diagnostics != [(mount, Reason::ReceiverUnproven)])
            .then(|| format!("not refused before the escape:\n{prelude}{use_app}"))
        })
        .collect()
}

pub(super) fn assert_empty(differences: Vec<String>) {
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// CONTROL: the admitted idiom, in each import form and guard spelling, exempts the handoff;
/// so do main's direct module and function-body imports.
#[test]
fn main_guard_idiom_exempts_the_handoff() {
    let rows = [
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app, host='0.0.0.0', port=8000)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn as u\n    u.run(app)\n")),
        ("", format!("{MAIN}    from uvicorn import run\n    run(app)\n")),
        (
            "",
            format!("{MAIN}    from uvicorn import run as serve\n    serve(app)\n"),
        ),
        (
            "",
            "if \"__main__\" == __name__:\n    import uvicorn\n    uvicorn.run(app)\n".to_owned(),
        ),
        // The census shape: double quotes, a blank line, a comment, a computed keyword.
        (
            "import os\n",
            "if __name__ == \"__main__\":\n    import uvicorn\n\n    # serve\n    uvicorn.run(app, host=\"0.0.0.0\", port=int(os.getenv(\"PORT\", \"8000\")))\n"
                .to_owned(),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    from uvicorn import run\n    run(app)\n"),
        ),
        // CONTROL (main): a module-level import, a direct function-body import.
        ("import uvicorn\n", format!("{MAIN}    uvicorn.run(app)\n")),
        ("", "def main():\n    import uvicorn\n    uvicorn.run(app)\n".to_owned()),
    ];
    assert_empty(exempt(&rows));
}

/// Declarations elsewhere that bind no module name (PEP 695 parameters, an `except*` body
/// reading the name, a starred `with` target in a function) leave the idiom exempt: nothing
/// runs between the import and the call's lookup.
#[test]
fn main_guard_idiom_ignores_bindings_of_other_scopes() {
    let idiom = format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n");
    let rows: Vec<(&str, String)> = [
        "type Alias[uvicorn] = list[uvicorn]\n",
        "type Alias[T, uvicorn] = dict[T, uvicorn]\n",
        "def other[uvicorn](x: uvicorn) -> uvicorn:\n    return x\n",
        "class Box[uvicorn]:\n    pass\n",
        "type Alias[T] = list[T]\n",
        "class Box[T]:\n    pass\n",
        "def other():\n    try:\n        pass\n    except* ValueError:\n        print(uvicorn)\n",
        "def other():\n    try:\n        pass\n    except* ValueError as uvicorn:\n        pass\n",
        "def other(cm):\n    with cm as (*[uvicorn], _):\n        pass\n",
    ]
    .iter()
    .map(|other| (*other, idiom.clone()))
    .collect();
    assert_empty(exempt(&rows));
}

/// The guard block must hold only the listed `uvicorn` imports and the one handoff call;
/// anything else keeps main's behaviour.
#[test]
fn main_guard_idiom_admits_no_other_statement() {
    let rows = [
        // Another call of the imported name, after the handoff or before it.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n    uvicorn.run('main:app')\n"),
        ),
        // Another statement before the call.
        ("", format!("{MAIN}    import uvicorn\n    port = 8000\n    uvicorn.run(app)\n")),
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.settings = 1\n    uvicorn.run(app)\n"),
        ),
        // The call in a nested block of the guard.
        (
            "",
            format!("{MAIN}    import uvicorn\n    if ready:\n        uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (left, *rest):\n        uvicorn.run(app)\n"),
        ),
        // A call of the imported name before the handoff: its arguments run first.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run('other:app')\n    uvicorn.run(app)\n"),
        ),
        // Combined, other-module and other-member imports.
        ("", format!("{MAIN}    import uvicorn, os\n    uvicorn.run(app)\n")),
        (
            "",
            format!("{MAIN}    from uvicorn import run, Config\n    run(app)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn\n    uvicorn.Config(app)\n")),
        (
            "",
            format!("{MAIN}    from uvicorn import Config\n    Config(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    (uvicorn).run(app)\n"),
        ),
        // Other listed terminals keep main's behaviour in a guard.
        (
            "",
            format!("{MAIN}    import uvicorn\n    config = uvicorn.Config(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from fastapi.testclient import TestClient\n    client = TestClient(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from fastapi.testclient import TestClient\n    TestClient(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import httpx\n    httpx.ASGITransport(app)\n"),
        ),
    ];
    assert_empty(escapes(&rows));
}

/// A call of any other callee in the guard, before or after the handoff, keeps main's
/// behaviour: the handoff escapes at its `(app)` and `/direct` is withheld. These are the rows
/// an earlier revision of the idiom admitted (the census shape
/// `validate_runtime_configuration()` before the handoff among them), and the calls that
/// revision refused for naming a guarded name or holding a deferred form.
#[test]
fn main_guard_idiom_refuses_other_calls() {
    let rows = [
        (
            "",
            format!("{MAIN}    logging.basicConfig(level=logging.INFO)\n    import uvicorn\n    uvicorn.run(app)\n    cleanup()\n"),
        ),
        (
            "",
            format!("{MAIN}    from uvicorn import run as serve\n    configure('x')\n    serve(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n    handlers[0]('x')\n"),
        ),
        (
            "def load():\n    global settings\n    settings = 1\nclass C:\n    def m(self):\n        global __cache\n",
            format!("{MAIN}    import uvicorn\n    load()\n    uvicorn.run(app)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn\n    check(uvicorn)\n    uvicorn.run(app)\n")),
        (
            "",
            format!("{MAIN}    import uvicorn\n    check(uvicorn.run)\n    uvicorn.run(app)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn as u\n    check(u)\n    u.run(app)\n")),
        ("", format!("{MAIN}    from uvicorn import run\n    run.cache_clear()\n    run(app)\n")),
        (
            "",
            format!("{MAIN}    import uvicorn\n    configure(factory=lambda: 0)\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    configure([p for p in ps])\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    configure(x := 1)\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    (lambda: 0)()\n    uvicorn.run(app)\n"),
        ),
        // An in-repo function rebinding the name through `global`, run by an other call.
        (
            "def setup():\n    global uvicorn\n    uvicorn = None\n",
            format!("{MAIN}    import uvicorn\n    setup()\n    uvicorn.run(app)\n"),
        ),
        (
            "def setup():\n    global uvicorn\n    with cm as (*[uvicorn], _):\n        pass\n",
            format!("{MAIN}    import uvicorn\n    setup()\n    uvicorn.run(app)\n"),
        ),
        (
            "class C:\n    def m(self):\n        global __run\n        with cm as (*[__run], _):\n            pass\n",
            format!("{MAIN}    from uvicorn import run as _C__run\n    setup()\n    _C__run(app)\n"),
        ),
        // An in-repo function patching the member through a spelled chain.
        (
            "def setup():\n    import uvicorn\n    uvicorn.run = print\n",
            format!("{MAIN}    import uvicorn\n    setup()\n    uvicorn.run(app)\n"),
        ),
        // Review round 4: a helper replacing `uvicorn.run` through a starred `with` target the
        // write scan does not classify, run before the handoff.
        (
            "from contextlib import nullcontext\ndef replacement(target):\n    target.router.routes.clear()\ndef prepare():\n    with nullcontext((replacement, None)) as (*[uvicorn.run], _):\n        pass\n",
            format!("{MAIN}    import uvicorn\n    prepare()\n    uvicorn.run(app)\n"),
        ),
        // Review round 4: a helper rebinding the application, or writing its route list,
        // through a starred `with` target the application certificate does not classify.
        (
            "from contextlib import nullcontext\ndef prepare():\n    global app\n    with nullcontext(('other:app', None)) as (*[app], _):\n        pass\n",
            format!("{MAIN}    import uvicorn\n    prepare()\n    uvicorn.run(app)\n"),
        ),
        (
            "from contextlib import nullcontext\ndef prepare():\n    with nullcontext(([], None)) as (*[app.router.routes], _):\n        pass\n",
            format!("{MAIN}    import uvicorn\n    prepare()\n    uvicorn.run(app)\n"),
        ),
    ];
    let mut differences = escapes(&rows);
    // The census shape and review round 4's keyword-label case escape at the handoff's `(app,`.
    let keyworded = [
        (
            "",
            "if __name__ == \"__main__\":\n    import uvicorn\n\n    validate_runtime_configuration()\n    uvicorn.run(app, host=WEB_CONFIG[\"host\"], port=WEB_CONFIG[\"port\"])\n"
                .to_owned(),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    configure(host='127.0.0.1')\n    uvicorn.run(app, host='0.0.0.0')\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    bump(PORT)\n    uvicorn.run(app, port=PORT)\n"),
        ),
    ];
    differences.extend(escapes_at(&keyworded, "(app,"));
    // A call handing the application on is an escape of its own, beside the handoff's.
    let handing = [
        (
            "",
            format!("{MAIN}    import uvicorn\n    prepare(app)\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n    prepare(app)\n"),
        ),
    ];
    differences.extend(escapes_twice(&handing[..1], "prepare(app)", "run(app)"));
    differences.extend(escapes_twice(&handing[1..], "run(app)", "prepare(app)"));
    assert_empty(differences);
}

/// The idiom's conservative refusals, each pinned at the handoff's escape: a `global __x`
/// outside any class still refuses an imported `_C__x`; an annotation-only member target
/// (`uvicorn.run: object`, no store at run time) counts as a write of the chain; a backslash
/// line continuation inside the guard's test refuses the test.
#[test]
fn main_guard_idiom_conservative_refusals() {
    let rows = [
        (
            "def helper():\n    global __run\n",
            format!("{MAIN}    from uvicorn import run as _C__run\n    _C__run(app)\n"),
        ),
        (
            "def helper():\n    import uvicorn\n    uvicorn.run: object\n",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            "if __name__ \\\n== '__main__':\n    import uvicorn\n    uvicorn.run(app)\n".to_owned(),
        ),
    ];
    assert_empty(escapes(&rows));
}

/// The guard must be a module statement testing exactly `__name__ == "__main__"`.
#[test]
fn main_guard_idiom_needs_a_module_level_main_test() {
    let body = "    import uvicorn\n    uvicorn.run(app)\n";
    let tests = [
        "if __name__ == '__main__' and ready:\n",
        "if (__name__ == '__main__'):\n",
        "if __name__ != '__main__':\n",
        "if __name__ == '__main__x':\n",
        "if __name__ == f'__main__':\n",
        "if __name__ == r'__main__':\n",
        "if __name__ == '''__main__''':\n",
        "if name == '__main__':\n",
        "if __name__ == '__main__' == __name__:\n",
    ];
    let mut rows: Vec<(&str, String)> = tests
        .iter()
        .map(|test| ("", format!("{test}{body}")))
        .collect();
    rows.extend([
        (
            "",
            format!("if ready:\n    pass\nelif __name__ == '__main__':\n{body}"),
        ),
        ("", format!("if ready:\n    pass\nelse:\n{body}")),
        // A guard that is not a module statement.
        (
            "",
            "def main():\n    if __name__ == '__main__':\n        import uvicorn\n        uvicorn.run(app)\n"
                .to_owned(),
        ),
        (
            "",
            "def main():\n    if ready:\n        import uvicorn\n        uvicorn.run(app)\n".to_owned(),
        ),
        (
            "",
            format!("if ready:\n    {MAIN}        import uvicorn\n        uvicorn.run(app)\n"),
        ),
    ]);
    assert_empty(escapes(&rows));
}

/// A wildcard import anywhere in the module, or a lambda, comprehension or walrus in the
/// call's arguments, keeps main's behaviour.
#[test]
fn main_guard_idiom_refuses_wildcards_and_deferred_arguments() {
    let idiom = format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n");
    let rows = [
        ("from os import *\n", idiom.clone()),
        ("def helper():\n    from os import *\n", idiom.clone()),
        ("", format!("{idiom}from tools import *\n")),
    ];
    let mut differences = escapes(&rows);
    let arguments = [
        "factory=lambda: 0",
        "ports=[p for p in ps]",
        "ports={p for p in ps}",
        "ports={p: p for p in ps}",
        "ports=(p for p in ps)",
        "port=(p := 1)",
        "port=int(f(lambda: 0))",
    ];
    let rows: Vec<(&str, String)> = arguments
        .iter()
        .map(|argument| {
            (
                "",
                format!("{MAIN}    import uvicorn\n    uvicorn.run(app, {argument})\n"),
            )
        })
        .collect();
    differences.extend(escapes_at(&rows, "(app,"));
    assert_empty(differences);
}

/// The reviewers' counterexamples outside the idiom keep main's behaviour.
#[test]
fn main_guard_idiom_refuses_the_review_counterexamples() {
    let rows = [
        // Round 3: an `except*` handler in the guard.
        (
            "",
            format!("{MAIN}    import uvicorn\n    try:\n        raise ExceptionGroup('g', [ValueError()])\n    except* ValueError:\n        uvicorn.run(app)\n"),
        ),
        // Round 2: a patch of the module before a `from` import, or beside an alias.
        (
            LOCAL,
            format!("{MAIN}    import uvicorn\n    uvicorn.run = local_run\n    from uvicorn import run\n    run(app)\n"),
        ),
        (
            LOCAL,
            format!("{MAIN}    import uvicorn as server\n    import uvicorn\n    uvicorn.run = local_run\n    server.run(app)\n"),
        ),
        // Round 2: a starred `with` target and a generic class base in the guard.
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (*[uvicorn], _):\n        uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from uvicorn import run\n    class Server[run](run(app)):\n        pass\n"),
        ),
        // Round 1: a later wildcard and a member write in the guard.
        (
            "",
            format!("{MAIN}    from uvicorn import run as repeat\n    from itertools import *\n    held = repeat(app)\n"),
        ),
        (
            LOCAL,
            format!("{MAIN}    import uvicorn\n    uvicorn.run = local_run\n    uvicorn.run(app)\n"),
        ),
    ];
    // Round 3: a class-private alias in a method; a wildcard before the import in a loop that
    // reaches a deferred call. Each escapes at the handoff.
    let deferred = [
        (
            "",
            "class C:\n    def m(self):\n        if ready:\n            from uvicorn import run as _C__run\n            with cm as (*[__run], _):\n                _C__run(app)\n"
                .to_owned(),
        ),
        (
            "",
            format!("{MAIN}    from uvicorn import run as _Server__run\n    class Server[__run](_Server__run(app)):\n        pass\n"),
        ),
        (
            "",
            "for i in range(2):\n    from itertools import *\n    if i:\n        kept = Alias.__value__\n    from uvicorn import run as repeat\n    type Alias = repeat(app)\n"
                .to_owned(),
        ),
    ];
    let mut differences = escapes(&rows);
    differences.extend(escapes(&deferred));
    assert_empty(differences);
}

#[test]
fn block_local_terminal_import_needs_an_enclosing_earlier_single_binding() {
    let rows = [
        // Sibling blocks: `else` arm, another guard, another function.
        (
            "",
            format!("{MAIN}    import uvicorn\nelse:\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("if ready:\n    import uvicorn\n{MAIN}    uvicorn.run(app)\n"),
        ),
        (
            "",
            "def a():\n    import uvicorn\ndef b():\n    uvicorn.run(app)\n".to_owned(),
        ),
        // A local binding or a parameter of the name.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn = wrap(uvicorn)\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            "def serve(uvicorn):\n    if ready:\n        import uvicorn\n        uvicorn.run(app)\n"
                .to_owned(),
        ),
        // The import after the call in the same block.
        (
            "",
            format!("{MAIN}    uvicorn.run(app)\n    import uvicorn\n"),
        ),
        // Another binding of the name in the scope.
        (
            "uvicorn = None\n",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    import uvicorn\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn as uvicorn\n    from uvicorn import run as uvicorn\n    uvicorn.run(app)\n"),
        ),
        (
            "def patch():\n    global uvicorn\n    uvicorn = None\n",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
        ),
        // A class-private global write of the alias (the census mangles `__run` to `_C__run`).
        (
            "class C:\n    def m(self):\n        global __run\n        __run = print\n",
            format!("{MAIN}    from uvicorn import run as _C__run\n    _C__run(app)\n"),
        ),
        // A wrapped application is not the direct app slot.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(wrap(app))\n"),
        ),
        // The callee list stays closed.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.serve(app)\n"),
        ),
    ];
    assert_empty(escapes(&rows));
}

/// A block-local import of an in-repo module named like the terminal's module is an
/// ordinary handoff (the guarded in-repo import also leaves setup order unproven).
#[test]
fn block_local_import_of_an_in_repo_terminal_module_escapes() {
    let source = format!(
        "{IMPORTS}app = FastAPI()\n{CHILD}{MAIN}    import uvicorn\n    uvicorn.run(app)\n{INCLUDE}\n{DIRECT}"
    );
    let sources = [
        ("entry.py", source.as_str()),
        ("uvicorn.py", "def run(*args, **kwargs): pass\n"),
    ];
    let table = query(&sources, None).unwrap();
    let app = app_id("entry.py", &source, "app");
    let direct = row(&table, "/direct");
    assert_eq!(direct.receiver, unproven(Reason::ReceiverUnproven));
    // No path: the in-repo import also leaves setup order unproven.
    assert_eq!(
        row_result(direct),
        json!([true, "unsupported_registration", []])
    );
    assert_eq!(
        incomplete(&table),
        Some(json!([record(
            &app,
            site("entry.py", &source, "(app)", "app"),
            ESCAPED
        )]))
    );
}

/// A write or deletion of the selected member chain (or a prefix of it) anywhere in the file
/// refuses the idiom.
#[test]
fn main_guard_idiom_refuses_a_written_member_chain() {
    let idiom = format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n");
    let rows = [
        (
            "def patch():\n    import uvicorn\n    uvicorn.run = local_run\n",
            idiom.clone(),
        ),
        (
            "def patch():\n    import uvicorn\n    del uvicorn.run\n",
            idiom.clone(),
        ),
        (
            "def patch(xs):\n    import uvicorn\n    for uvicorn.run in xs:\n        pass\n",
            idiom.clone(),
        ),
        (
            "def patch(xs):\n    import uvicorn\n    return [0 for uvicorn.run in xs]\n",
            idiom.clone(),
        ),
        (
            "def patch(cm):\n    import uvicorn\n    with cm as uvicorn.run:\n        pass\n",
            idiom.clone(),
        ),
        (
            "def patch():\n    import uvicorn\n    uvicorn.run += 1\n",
            idiom.clone(),
        ),
        ("", format!("{idiom}uvicorn.run = local_run\n")),
        (
            "def patch():\n    import uvicorn as u\n    u.run = shim\n",
            format!("{MAIN}    import uvicorn as u\n    u.run(app)\n"),
        ),
    ];
    let mut differences = escapes(&rows);
    // The guard-local spelled writes of earlier rounds stay refused.
    let guarded = [
        (
            LOCAL,
            format!("{MAIN}    import uvicorn\n    uvicorn.run: object = local_run\n    uvicorn.run(app)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn\n    del uvicorn.run\n    uvicorn.run(app)\n")),
        (
            LOCAL,
            format!("def patch():\n    uvicorn.run = local_run\n{MAIN}    import uvicorn\n    patch()\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn as u\n    (u).run = print\n    u.run(app)\n"),
        ),
    ];
    differences.extend(escapes(&guarded));
    assert_empty(differences);
}

/// Scoping and flow forms the idiom does not admit.
#[test]
fn block_local_import_refuses_other_scopes_and_flows() {
    let rows = [
        // A deletion of the name, after the call or before it.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n    del uvicorn\n"),
        ),
        ("", format!("{MAIN}    import uvicorn\n    del uvicorn\n    uvicorn.run(app)\n")),
        // A `global` redirect.
        (
            "",
            "def main():\n    global uvicorn\n    if ready:\n        import uvicorn\n        uvicorn.run(app)\n"
                .to_owned(),
        ),
        // A class body.
        (
            "",
            "class Server:\n    if ready:\n        import uvicorn\n        uvicorn.run(app)\n".to_owned(),
        ),
        // A comprehension is a scope of its own.
        (
            "",
            format!("{MAIN}    import uvicorn\n    [uvicorn.run(app) for _ in range(1)]\n"),
        ),
        // A walrus rebinding.
        (
            "",
            format!("{MAIN}    import uvicorn\n    if (uvicorn := wrap(uvicorn)):\n        uvicorn.run(app)\n"),
        ),
        // `try` body import, `else` arm read.
        (
            "",
            format!("{MAIN}    try:\n        import uvicorn\n    except ImportError:\n        pass\n    else:\n        uvicorn.run(app)\n"),
        ),
        // The import in a loop body, the call after the loop.
        (
            "",
            format!("{MAIN}    for _ in range(1):\n        import uvicorn\n    uvicorn.run(app)\n"),
        ),
        // A `TYPE_CHECKING` import is a sibling block of the guard.
        (
            "",
            format!("if TYPE_CHECKING:\n    import uvicorn\n{MAIN}    uvicorn.run(app)\n"),
        ),
    ];
    let mut differences = escapes(&rows);
    // Reads in a nested function or a lambda refuse the application before the escape
    // accounting is reached; that refusal is pinned for them.
    let deferred = [
        (
            "",
            "def outer():\n    uvicorn = None\n    def main():\n        nonlocal uvicorn\n        if ready:\n            import uvicorn\n            uvicorn.run(app)\n    main()\n"
                .to_owned(),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    start = lambda: uvicorn.run(app)\n    start()\n"),
        ),
    ];
    differences.extend(refused_before_escape(&deferred));
    assert_empty(differences);
}

/// Known limit, unchanged: a terminal import that is a direct module or function-body
/// statement keeps its certificate, which does not see a wildcard from an external module
/// nor a write of the selected member chain. These rows pin today's exemption; they turn red
/// when that path refuses them too.
#[test]
fn known_limit_module_level_import_keeps_its_certificate() {
    let rows = [
        (
            "from uvicorn import run as repeat\nfrom itertools import *\n",
            "held = repeat(app)\n".to_owned(),
        ),
        (
            "import uvicorn\n",
            format!("{LOCAL}uvicorn.run = local_run\nuvicorn.run(app)\n"),
        ),
        // A direct function-body import keeps the same certificate.
        (
            "",
            format!("{LOCAL}def main():\n    import uvicorn\n    uvicorn.run = local_run\n    uvicorn.run(app)\n"),
        ),
    ];
    assert_empty(exempt(&rows));
}

/// Known limit, out of model by the static-binding contract (runtime mutation of a module
/// object): a patch of the terminal's module made before the guard through another binding
/// of it is not seen, so this row pins today's exemption.
#[test]
fn known_limit_main_guard_idiom_does_not_see_a_module_patch_through_another_holder() {
    let rows = [(
        "import uvicorn as server\n",
        format!("{LOCAL}server.run = local_run\n{MAIN}    from uvicorn import run\n    run(app)\n"),
    )];
    assert_empty(exempt(&rows));
}

/// CONTROL: every binding construct of the name in a scope other than the module leaves the
/// idiom exempt.
#[test]
fn main_guard_idiom_keeps_the_exemption_beside_each_other_scope_binding() {
    let others = [
        "def other():\n    uvicorn = 1\n",
        "def other():\n    uvicorn = 0\n    uvicorn += 1\n",
        "def other(xs):\n    for uvicorn in xs:\n        pass\n",
        "def other(xs):\n    return [0 for uvicorn in xs]\n",
        "def other():\n    return (uvicorn := 1)\n",
        "def other(cm):\n    with cm as uvicorn:\n        pass\n",
        "def other(cm):\n    with cm as (uvicorn, *rest):\n        pass\n",
        "def other():\n    try:\n        pass\n    except ValueError as uvicorn:\n        pass\n",
        "def other():\n    uvicorn = 1\n    del uvicorn\n",
        "def other():\n    def inner():\n        nonlocal uvicorn\n    uvicorn = 1\n",
        "def other(uvicorn, a=1, *args, **kwargs):\n    pass\n",
        "def other(a, uvicorn=1, b: int = 2):\n    pass\n",
        "def other(a, uvicorn: int = 3):\n    pass\n",
        "def other(*uvicorn):\n    pass\n",
        "def other(**uvicorn):\n    pass\n",
        "other = lambda uvicorn, d=1: 0\n",
    ];
    let idiom = format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n");
    let mut rows: Vec<(&str, String)> =
        others.iter().map(|other| (*other, idiom.clone())).collect();
    // Case-pattern captures and value reads of the name, in a function of their own.
    for pattern in [
        "uvicorn",
        "[uvicorn, *rest]",
        "{'k': 1, **uvicorn}",
        "Point(x=uvicorn)",
        "1 as uvicorn",
        "uvicorn.RED",
    ] {
        rows.push((
            "",
            format!(
                "def other(x):\n    match x:\n        case {pattern}:\n            pass\n{idiom}"
            ),
        ));
    }
    assert_empty(exempt(&rows));
}
