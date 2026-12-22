//! The main-guard idiom's handoff arguments: the first positional argument is the
//! application's plain name, and every other argument is one of a closed list of shapes that
//! run no in-repo code before Uvicorn receives the app. Anything else keeps main's behaviour
//! (the handoff escapes and `/direct` is withheld).
use super::block_local_terminals::{assert_empty, escapes_at, escapes_twice, exempt, MAIN};

/// A helper that clears the routes of the object it is given and returns a port.
const PREPARE: &str =
    "def prepare(target=None):\n    target.router.routes.clear()\n    return 8000\n";
/// A helper that writes the route list through a starred `with` target (#1109).
const PREPARE_STARRED: &str =
    "def prepare():\n    with cm as (*[app.router.routes], _):\n        pass\n    return 8000\n";
/// A helper that rebinds the application through a starred `with` target (#1109).
const REBIND_STARRED: &str =
    "def prepare():\n    global app\n    with cm as (*[app], _):\n        pass\n    return 8000\n";

fn handoff(arguments: &str) -> String {
    format!("{MAIN}    import uvicorn\n    uvicorn.run({arguments})\n")
}

/// RED: the review's counterexamples. The helper call runs before Uvicorn receives the app,
/// so each escapes at the handoff's `app` read with `/direct` withheld.
#[test]
fn main_guard_idiom_refuses_a_computed_argument() {
    let rows = [
        (PREPARE, handoff("app, port=prepare([app][0])")),
        (PREPARE, handoff("app, port=prepare((app,)[0])")),
        (PREPARE, handoff("app, port=prepare({0: app}[0])")),
        (PREPARE, handoff("app, prepare([app][0])")),
        (PREPARE_STARRED, handoff("app, port=prepare()")),
        (REBIND_STARRED, handoff("app, port=prepare()")),
    ];
    let mut differences = escapes_at(&rows, "(app,");
    // The application read after the helper call, as a keyword.
    let keyword = [(REBIND_STARRED, handoff("port=prepare(), app=app"))];
    differences.extend(escapes_at(&keyword, "=app)"));
    assert_empty(differences);
}

/// RED: every argument shape outside the closed list escapes at the handoff, with `import os`
/// in the module so only the shape decides.
#[test]
fn main_guard_idiom_refuses_arguments_outside_the_closed_list() {
    let arguments = [
        // Calls other than the listed environment reads.
        "app, port=f()",
        "app, port=int(f())",
        "app, port=int('8000')",
        "app, port=len(xs)",
        "app, port=os.getenv(name)",
        "app, port=os.getenv('P', default='1')",
        "app, port=os.getenv('P', '1', '2')",
        "app, port=os.getenv()",
        "app, port=os.getenv(*xs)",
        "app, port=os.environ.get(key)",
        "app, port=os.environ[key]",
        "app, port=os.environ['P', 'Q']",
        "app, port=os.environ.pop('P')",
        "app, port=os.path.getenv('P')",
        "app, port=int(int(os.getenv('P')))",
        "app, port=int(os.getenv('P'), 10)",
        "app, port=int(x=os.getenv('P'))",
        "app, port=bool(os.getenv('P'))",
        "app, port=(os).getenv('P')",
        // Reads of the app or the terminal, and computed or grouped values.
        "app, port=app.state.port",
        "app, port=uvicorn",
        "app, port=uvicorn.config",
        "app, port=(PORT)",
        "app, port=-1",
        "app, port=PORT + 1",
        "app, port=ports[0]",
        "app, port=settings.ports[0]",
        "app, port=settings.port()",
        "app, port=f\"{PORT}\"",
        "app, port='a' 'b'",
        "app, port=[8000]",
        "app, port=PORT if ready else 8000",
        // Unpacking.
        "app, *args",
        "app, **kwargs",
        "app, port=8000, **kwargs",
    ];
    let rows: Vec<(&str, String)> = arguments
        .iter()
        .map(|arguments| ("import os\n", handoff(arguments)))
        .collect();
    // The application must be the first positional argument, spelled as a plain name.
    let first = [
        ("import os\n", handoff("app=app")),
        ("import os\n", handoff("host='0.0.0.0', app=app")),
    ];
    let mut differences = escapes_at(&first, "=app)");
    // A second read of the app escapes at both reads.
    differences.extend(escapes_twice(
        &[("import os\n", handoff("app, port=app"))],
        "(app,",
        "=app)",
    ));
    differences.extend(escapes_at(&[("import os\n", handoff("(app)"))], "(app)"));
    differences.extend(escapes_at(&rows, "(app,"));
    assert_empty(differences);
}

/// RED: an environment read whose `os` or wrapper is not proved keeps the escape.
#[test]
fn main_guard_idiom_refuses_an_unproved_environment_read() {
    let read = handoff("app, port=int(os.getenv('PORT', '8000'))");
    let rows = [
        // No `os` import, another module bound as `os`, a non-direct or second binding.
        ("", read.clone()),
        ("import posix as os\n", read.clone()),
        ("import os\nos = None\n", read.clone()),
        (
            "try:\n    import os\nexcept ImportError:\n    pass\n",
            read.clone(),
        ),
        (
            "import os\ndef f():\n    global os\n    os = None\n",
            read.clone(),
        ),
        ("from os import getenv\n", handoff("app, port=getenv('P')")),
        ("import os as o\n", handoff("app, port=o.getenv('P')")),
        // A rebound wrapper or member, in any scope that reaches the module.
        ("import os\nint = str\n", read.clone()),
        (
            "import os\ndef f():\n    global int\n    int = str\n",
            read.clone(),
        ),
        ("import os\nos.getenv = print\n", read.clone()),
        (
            "import os\ndef f():\n    os.environ = {}\n",
            handoff("app, port=os.environ['P']"),
        ),
        (
            "import os\ndel os.environ.get\n",
            handoff("app, port=os.environ.get('P')"),
        ),
    ];
    let mut differences = escapes_at(&rows, "(app,");
    // An in-repo module named `os` is no standard-library proof.
    let shadow = [("import os\n", read.clone())];
    let differences_shadow: Vec<String> = shadow
        .iter()
        .filter(|(prelude, use_app)| {
            super::escape_rules::escape_case(
                "entry.py",
                prelude,
                use_app,
                Some(("(app,", "app")),
                &[("os.py", "def getenv(*a): return 1\n")],
            )
            .is_some()
        })
        .map(|(prelude, use_app)| format!("not escaped:\n{prelude}{use_app}"))
        .collect();
    differences.extend(differences_shadow);
    assert_empty(differences);
}

/// CONTROL: each admitted shape, alone and together, leaves the handoff exempt.
#[test]
fn main_guard_idiom_admits_the_closed_argument_list() {
    let arguments = [
        "app",
        "app, host='0.0.0.0', port=8000",
        "app, '0.0.0.0', 8000",
        "app, port=80.5, reload=True, debug=False, log_config=None, root_path=b''",
        "app, host=\"0.0.0.0\", port=f'8000'",
        "app, port=PORT",
        "app, port=settings.port, host=config.server.host",
        "app, port=os.getenv('PORT')",
        "app, port=os.getenv('PORT', 8000)",
        "app, port=int(os.getenv('PORT', '8000'))",
        "app, port=float(os.environ.get('PORT', '8000'))",
        "app, host=str(os.environ['HOST'])",
        "app, host=os.environ['HOST'], port=os.environ.get('PORT')",
        "app, host=\"0.0.0.0\", port=int(os.getenv(\"PORT\", \"8000\")), reload=DEBUG",
    ];
    let rows: Vec<(&str, String)> = arguments
        .iter()
        .map(|arguments| ("import os\n", handoff(arguments)))
        .collect();
    let mut differences = exempt(&rows);
    // The other import forms, and `os` imported in a function only for another use.
    let forms = [
        (
            "import os\n",
            format!("{MAIN}    from uvicorn import run as serve\n    serve(app, port=int(os.getenv('P', '1')))\n"),
        ),
        (
            "import os, sys\n",
            format!("{MAIN}    import uvicorn as u\n    u.run(app, host=os.environ['H'])\n"),
        ),
        ("", handoff("app, port=8000")),
    ];
    differences.extend(exempt(&forms));
    assert_empty(differences);
}
