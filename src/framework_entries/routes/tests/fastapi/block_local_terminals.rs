//! A listed terminal (`uvicorn.run`/`Config`, `TestClient`, `httpx.ASGITransport`) whose import
//! is a statement of the handoff call's own block or an enclosing block of it: the block-local
//! relaxation of certificate clause (b), which also refuses a later wildcard import, a
//! write of the selected member chain and a binding construct the write scan does not classify.
use super::constructor_rules::{
    app_id, incomplete, query, record, row, site, CHILD, IMPORTS, INCLUDE,
};
use super::escape_rules::{escape_case, unproven, DIRECT, ESCAPED};
use super::*;
use serde_json::json;

const MAIN: &str = "if __name__ == '__main__':\n";

/// A terminal imported in the handoff call's own block or an enclosing block of it, earlier in
/// source order and the only binding of its name in the scope, exempts the handoff.
#[test]
fn block_local_terminal_import_exempts_the_handoff() {
    let launch = "uvicorn.run(app, host='0.0.0.0', port=8000)";
    let rows = [
        // 1. guard-local import (two census applications).
        ("", format!("{MAIN}    import uvicorn\n    {launch}\n")),
        // 1b. the call in a nested block of the importing guard body.
        (
            "",
            format!("{MAIN}    import uvicorn\n    if ready:\n        {launch}\n"),
        ),
        // 2. function-local import with the call in the same function.
        (
            "",
            format!("def main():\n    import uvicorn\n    {launch}\n"),
        ),
        // 2b. function-local import inside a block of the function.
        (
            "",
            format!("def main():\n    if ready:\n        import uvicorn\n        {launch}\n"),
        ),
        // 6. aliased and from-imports in the guard.
        (
            "",
            format!("{MAIN}    import uvicorn as u\n    u.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from uvicorn import run\n    run(app)\n"),
        ),
        // 8. CONTROL: the module-level import still exempts a guarded call.
        ("import uvicorn\n", format!("{MAIN}    {launch}\n")),
    ];
    let differences: Vec<_> = rows
        .iter()
        .filter_map(|(prelude, use_app)| escape_case("entry.py", prelude, use_app, None, &[]))
        .collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn block_local_terminal_import_needs_an_enclosing_earlier_single_binding() {
    let rows = [
        // 3. sibling blocks: `else` arm, another guard, another function.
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
        // 4. a local binding or a parameter of the name.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn = wrap(uvicorn)\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            "def serve(uvicorn):\n    if ready:\n        import uvicorn\n        uvicorn.run(app)\n"
                .to_owned(),
        ),
        // 5. the import after the call in the same block.
        (
            "",
            format!("{MAIN}    uvicorn.run(app)\n    import uvicorn\n"),
        ),
        // 9. another binding of the name in the scope.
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
            "def main():\n    if ready:\n        import uvicorn\n    else:\n        import uvicorn\n        uvicorn.run(app)\n"
                .to_owned(),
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
    let differences: Vec<_> = rows
        .iter()
        .filter_map(|(prelude, use_app)| {
            escape_case("entry.py", prelude, use_app, Some(("(app)", "app")), &[])
        })
        .collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// 7. A block-local import of an in-repo module named like the terminal's module is an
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
    assert_eq!(
        row(&table, "/direct").receiver,
        unproven(Reason::ReceiverUnproven)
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

/// Rows whose handoff is not the escape record at the call's `(app)`, by row source.
fn escapes(rows: &[(&str, String)]) -> Vec<String> {
    rows.iter()
        .filter(|(prelude, use_app)| {
            escape_case("entry.py", prelude, use_app, Some(("(app)", "app")), &[]).is_some()
        })
        .map(|(prelude, use_app)| format!("not escaped:\n{prelude}{use_app}"))
        .collect()
}

/// Rows whose handoff is not exempt, by row source.
fn exempt(rows: &[(&str, String)]) -> Vec<String> {
    rows.iter()
        .filter(|(prelude, use_app)| escape_case("entry.py", prelude, use_app, None, &[]).is_some())
        .map(|(prelude, use_app)| format!("not exempt:\n{prelude}{use_app}"))
        .collect()
}

/// Rows the exemption holds for (the app is refused another way, or escapes), by row source.
fn not_exempt(rows: &[(&str, String)]) -> Vec<String> {
    rows.iter()
        .filter(|(prelude, use_app)| escape_case("entry.py", prelude, use_app, None, &[]).is_none())
        .map(|(prelude, use_app)| format!("exempt:\n{prelude}{use_app}"))
        .collect()
}

/// Every listed terminal, imported in the guard, exempts the handoff (positional and `app=`).
#[test]
fn block_local_import_exempts_each_listed_terminal() {
    let rows = [
        ("", format!("{MAIN}    import uvicorn\n    config = uvicorn.Config(app)\n")),
        ("", format!("{MAIN}    import uvicorn\n    config = uvicorn.Config(app=app)\n")),
        (
            "",
            format!("{MAIN}    from fastapi.testclient import TestClient\n    client = TestClient(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from starlette.testclient import TestClient\n    client = TestClient(app=app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import starlette.testclient\n    client = starlette.testclient.TestClient(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import httpx\n    transport = httpx.ASGITransport(app=app)\n"),
        ),
        (
            "",
            format!("def main():\n    from httpx import ASGITransport\n    return ASGITransport(app)\n"),
        ),
        // A write of another member is no write of the selected chain.
        (
            "",
            format!("{MAIN}    import uvicorn\n    uvicorn.settings = 1\n    uvicorn.run(app)\n"),
        ),
        // A wildcard BEFORE the import is displaced by it on every route to the call.
        ("from os import *\n", format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n")),
    ];
    let differences = exempt(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A wildcard import after the terminal import can rebind the name the call reads, whatever
/// its source (an external module is never indexed, so it is refused unseen).
#[test]
fn block_local_import_refuses_a_later_wildcard() {
    let rows = [
        (
            "",
            format!("{MAIN}    from uvicorn import run as repeat\n    from itertools import *\n    held = repeat(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    from tools import *\n    uvicorn.run(app)\n"),
        ),
        // Textually after the call, but a loop reaches the call again after it.
        (
            "",
            format!("{MAIN}    import uvicorn\n    for _ in range(2):\n        uvicorn.run(app)\n        from tools import *\n"),
        ),
        // A module-level wildcard after the guard's import, in another guard.
        (
            "",
            format!("{MAIN}    import uvicorn\n    if ready:\n        from tools import *\n    uvicorn.run(app)\n"),
        ),
    ];
    let differences = escapes(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A write or deletion of the selected member chain (or a prefix of it) anywhere in the file
/// can replace the terminal before the call.
#[test]
fn block_local_import_refuses_a_written_member_chain() {
    let local = "def local_run(target):\n    target.router.routes.clear()\n";
    let rows = [
        (
            local,
            format!("{MAIN}    import uvicorn\n    uvicorn.run = local_run\n    uvicorn.run(app)\n"),
        ),
        (
            local,
            format!("{MAIN}    import uvicorn\n    uvicorn.run: object = local_run\n    uvicorn.run(app)\n"),
        ),
        ("", format!("{MAIN}    import uvicorn\n    del uvicorn.run\n    uvicorn.run(app)\n")),
        (
            local,
            format!("def patch():\n    uvicorn.run = local_run\n{MAIN}    import uvicorn\n    patch()\n    uvicorn.run(app)\n"),
        ),
        (
            local,
            format!("{MAIN}    import uvicorn\n    for _ in range(2):\n        uvicorn.run(app)\n        uvicorn.run = local_run\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    for uvicorn.run in [print]:\n        pass\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    with ctx() as uvicorn.run:\n        pass\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn as u\n    (u).run = print\n    u.run(app)\n"),
        ),
        // A prefix of the chain: the submodule itself is replaced.
        (
            "",
            format!("{MAIN}    import starlette.testclient\n    starlette.testclient = shim\n    starlette.testclient.TestClient(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import starlette.testclient\n    starlette.testclient.TestClient = Fake\n    starlette.testclient.TestClient(app)\n"),
        ),
    ];
    let differences = escapes(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Scoping and flow forms the block-local rule does not admit.
#[test]
fn block_local_import_refuses_other_scopes_and_flows() {
    let rows = [
        // A deletion of the name, after the call's block or before the call.
        (
            "",
            format!("{MAIN}    import uvicorn\n    if ready:\n        uvicorn.run(app)\n    del uvicorn\n"),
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
    // accounting is reached; only "not exempt" is asserted for them.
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
    differences.extend(not_exempt(&deferred));
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Known limit, unchanged by the block-local relaxation: a terminal import that is a direct
/// module or function-body statement keeps its certificate, which does not see a wildcard
/// from an external module nor a write of the selected member chain. These rows pin today's
/// exemption; they turn red when that path refuses them too.
#[test]
fn known_limit_module_level_import_keeps_its_certificate() {
    let local = "def local_run(target):\n    target.router.routes.clear()\n";
    let rows = [
        (
            "from uvicorn import run as repeat\nfrom itertools import *\n",
            "held = repeat(app)\n".to_owned(),
        ),
        (
            "import uvicorn\n",
            format!("{local}uvicorn.run = local_run\nuvicorn.run(app)\n"),
        ),
        // A direct function-body import keeps the same certificate.
        (
            "",
            format!("{local}def main():\n    import uvicorn\n    uvicorn.run = local_run\n    uvicorn.run(app)\n"),
        ),
    ];
    let differences = exempt(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A binding construct the scan does not classify withholds the block-local exemption: a
/// starred `with` target (`list_splat`, which can rebind the name or write the member chain)
/// and a PEP 695 type parameter (an annotation scope whose parameter shadows the import).
#[test]
fn block_local_import_refuses_an_unclassified_binding_construct() {
    let rows = [
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (*[uvicorn], _):\n        uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (_, *uvicorn):\n        uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (*[uvicorn.run], _):\n        pass\n    uvicorn.run(app)\n"),
        ),
        (
            "",
            format!("{MAIN}    from uvicorn import run\n    class Server[run](run(app)):\n        pass\n"),
        ),
    ];
    let differences = escapes(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// CONTROL: classified `with` targets and a type parameter of another name keep the exemption.
#[test]
fn block_local_import_keeps_the_exemption_beside_classified_constructs() {
    let rows = [
        (
            "",
            format!("{MAIN}    import uvicorn\n    with cm as (left, *rest):\n        uvicorn.run(app)\n"),
        ),
        (
            "class Box[T]:\n    pass\n",
            format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
        ),
    ];
    let differences = exempt(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Known limit, out of model by the static-binding contract (runtime mutation of a module
/// object): a patch of the terminal's module seen through another binding of it is not seen,
/// so these rows pin today's exemption.
#[test]
fn known_limit_block_local_import_does_not_see_a_module_patch_through_another_holder() {
    let local = "def local_run(target):\n    target.router.routes.clear()\n";
    let rows = [
        (
            local,
            format!("{MAIN}    import uvicorn\n    uvicorn.run = local_run\n    from uvicorn import run\n    run(app)\n"),
        ),
        (
            local,
            format!("{MAIN}    import uvicorn as server\n    import uvicorn\n    uvicorn.run = local_run\n    server.run(app)\n"),
        ),
    ];
    let differences = exempt(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// CONTROL: every binding construct the write scan classifies, in a scope other than the
/// import's, leaves the block-local exemption (the certificate reads each construct kind).
#[test]
fn block_local_import_keeps_the_exemption_beside_each_classified_construct() {
    let others = [
        "def other():\n    uvicorn = 1\n",
        "def other():\n    uvicorn = 0\n    uvicorn += 1\n",
        "def other(xs):\n    for uvicorn in xs:\n        pass\n",
        "def other(xs):\n    return [0 for uvicorn in xs]\n",
        "def other():\n    return (uvicorn := 1)\n",
        "def other(cm):\n    with cm as uvicorn:\n        pass\n",
        "def other(cm):\n    with cm as (uvicorn, *rest):\n        pass\n",
        "def other():\n    try:\n        pass\n    except ValueError as uvicorn:\n        pass\n",
        "def other():\n    try:\n        pass\n    except* ValueError as uvicorn:\n        pass\n",
        "def other():\n    uvicorn = 1\n    del uvicorn\n",
        "def other():\n    global uvicorn\n",
        "def other():\n    def inner():\n        nonlocal uvicorn\n    uvicorn = 1\n",
        "def other(uvicorn, a=1, *args, **kwargs):\n    pass\n",
        "def other(a, uvicorn=1, b: int = 2):\n    pass\n",
        "def other(a, uvicorn: int = 3):\n    pass\n",
        "def other(a, uvicorn: int):\n    pass\n",
        "def other(*uvicorn):\n    pass\n",
        "def other(**uvicorn):\n    pass\n",
        "other = lambda uvicorn, d=1: 0\n",
    ];
    let mut rows: Vec<(&str, String)> = others
        .iter()
        .map(|other| {
            (
                *other,
                format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
            )
        })
        .collect();
    // Case-pattern captures and value reads of the name, in a function of their own.
    for pattern in [
        "uvicorn",
        "[uvicorn, *rest]",
        "[first, *uvicorn]",
        "{'k': uvicorn}",
        "{'k': 1, **uvicorn}",
        "Point(x=uvicorn)",
        "Point(uvicorn)",
        "1 as uvicorn",
        "uvicorn.RED",
        "uvicorn()",
        "uvicorn(x=1)",
        "Point(uvicorn=1)",
        "Point(x=uvicorn.RED)",
        "'a' | 'b'",
    ] {
        rows.push((
            "",
            format!("def other(x):\n    match x:\n        case {pattern}:\n            pass\n{MAIN}    import uvicorn\n    uvicorn.run(app)\n"),
        ));
    }
    let differences = exempt(&rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A PEP 695 type parameter of a `type` alias, a `def` or a `class` spelled like the name is an
/// annotation scope of its own the write scan does not classify; the same declarations with
/// another parameter name, or an alias with no parameter list, keep the exemption.
#[test]
fn block_local_import_refuses_a_type_parameter_of_each_declaration_kind() {
    let call = format!("{MAIN}    import uvicorn\n    uvicorn.run(app)\n");
    let refused = [
        "type Alias[uvicorn] = list[uvicorn]\n",
        "type Alias[T, uvicorn] = dict[T, uvicorn]\n",
        "def other[uvicorn](x: uvicorn) -> uvicorn:\n    return x\n",
        "class Box[uvicorn]:\n    pass\n",
    ];
    let kept = [
        "type Alias[T] = list[T]\n",
        "type Plain = int\n",
        "def other[T](x: T) -> T:\n    return x\n",
        "class Box[T]:\n    pass\n",
    ];
    let refused_rows: Vec<(&str, String)> =
        refused.iter().map(|decl| (*decl, call.clone())).collect();
    let kept_rows: Vec<(&str, String)> = kept.iter().map(|decl| (*decl, call.clone())).collect();
    let differences = escapes(&refused_rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    let differences = exempt(&kept_rows);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
