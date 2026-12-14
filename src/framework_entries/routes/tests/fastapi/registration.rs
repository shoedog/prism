//! Registration discovery, setup refusals, wrapper order, argument binding and include scoping.
use super::*;

/// `A` + `H`, then `tail`.
fn app(tail: &str) -> String {
    format!("{A}{H}{tail}")
}

/// A proved default-GET `add_api_route` fact for `h`, with the call text as the site.
fn add(site: &'static str, path: &'static str, raw: &'static str) -> Exp {
    exp("app.py")
        .site(site)
        .family("add_api_route")
        .recv("app.py", "app", "App()")
        .path(raw, path)
        .default_get()
        .cb("app.py", "h", "def h", "h")
}

#[test]
fn guarded_import_and_statements() {
    let guarded =
        "if flag:\n from fastapi import FastAPI as App\napp=App()\n@app.get('/x')\ndef h(): pass\n";
    let got = run(&[("app.py", guarded)]);
    assert_counts("guarded constructor import", &got, (0, 0, 0));

    let tail = "if flag:\n app.add_api_route('/if',h)\ntry:\n app.add_api_route('/try',h)\nfinally: pass\n\
                with manager:\n app.add_api_route('/with',h)\nfor x in xs:\n app.add_api_route('/loop',h)\n";
    let source = app(tail);
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("guarded statements", &got, (4, 4, 4));
    check(
        "guarded statements",
        &files,
        &got,
        &[
            add("app.add_api_route('/if',h)", "/if", "'/if'")
                .reason("setup", "setup_guard_unproven")
                .guard("flag"),
            add("app.add_api_route('/try',h)", "/try", "'/try'")
                .reason("setup", "setup_guard_unproven"),
            add("app.add_api_route('/with',h)", "/with", "'/with'")
                .reason("setup", "setup_guard_unproven"),
            add("app.add_api_route('/loop',h)", "/loop", "'/loop'")
                .reason("registration", "runtime_generated_registration"),
        ],
    );
}

#[test]
fn body_activation_and_bare_factory() {
    let tail = "def install():\n app.add_api_route('/body',h)\ninstall()\napp.get('/bare')\nx=app.add_api_route('/value',h)\n";
    let source = app(tail);
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("body activation", &got, (1, 1, 1));
    check(
        "body activation",
        &files,
        &got,
        &[add("app.add_api_route('/body',h)", "/body", "'/body'")
            .reason("setup", "setup_activation_unproven")],
    );
    // A bare decorator factory and a registration-looking subexpression yield no facts, and the
    // value statement above is not a bare registration statement.
    let factory = app(
        "def make():\n local=App()\n @local.get('/local')\n def local_h(): pass\n return local\n",
    );
    let files = [("app.py", factory.as_str())];
    let got = run(&files);
    assert_counts("factory negative", &got, (1, 0, 0));
    check(
        "factory negative",
        &files,
        &got,
        &[exp("app.py")
            .site("@local.get('/local')")
            .family("verb")
            .unproven("receiver_unproven")
            .attrib_nth("app.py", "local", "App()", 1)
            .path("'/local'", "/local")
            .m(&["GET"])
            .cb_refused("local_h", "receiver_unproven")
            .reason("setup", "setup_activation_unproven")],
    );
}

#[test]
fn decorator_application_order() {
    let get = |ordinal, start: &'static str| {
        exp("app.py")
            .site("@app.get('/a')")
            .family("verb")
            .recv("app.py", "app", "App()")
            .path("'/a'", "/a")
            .m(&["GET"])
            .pos(start, ordinal)
    };
    let post = |ordinal, start: &'static str| {
        exp("app.py")
            .site("@app.post('/b')")
            .family("verb")
            .recv("app.py", "app", "App()")
            .path("'/b'", "/b")
            .m(&["POST"])
            .pos(start, ordinal)
    };
    // wrap between them: evaluated GET, wrap, POST; applied POST, wrap, GET.
    let inner = format!("{A}@app.get('/a')\n@wrap\n@app.post('/b')\n{H}");
    let files = [("app.py", inner.as_str())];
    let got = run(&files);
    assert_counts("wrap in the middle", &got, (2, 2, 1));
    check(
        "wrap in the middle",
        &files,
        &got,
        &[
            post(0, "@app.get('/a')").cb("app.py", "h", "@app.get('/a')", "h"),
            get(2, "@app.get('/a')").cb_refused("h", "inner_decorator"),
        ],
    );
    let outer = format!("{A}@wrap\n@app.get('/a')\n@app.post('/b')\n{H}");
    let files = [("app.py", outer.as_str())];
    let got = run(&files);
    assert_counts("wrap above both", &got, (2, 2, 2));
    check(
        "wrap above both",
        &files,
        &got,
        &[
            post(0, "@wrap").cb("app.py", "h", "@wrap", "h"),
            get(1, "@wrap").cb("app.py", "h", "@wrap", "h"),
        ],
    );
    let swapped = format!("{A}@app.post('/b')\n@wrap\n@app.get('/a')\n{H}");
    let files = [("app.py", swapped.as_str())];
    let got = run(&files);
    assert_counts("swapped around wrap", &got, (2, 2, 1));
    check(
        "swapped around wrap",
        &files,
        &got,
        &[
            get(0, "@app.post('/b')").cb("app.py", "h", "@app.post('/b')", "h"),
            post(2, "@app.post('/b')").cb_refused("h", "inner_decorator"),
        ],
    );
    // A direct named endpoint needs a reaching callable whose decorators are all transparent.
    let later = format!("{outer}app.add_api_route('/later',h)\n");
    let files = [("app.py", later.as_str())];
    let got = run(&files);
    assert_counts("later direct call", &got, (3, 3, 2));
    check(
        "later direct call",
        &files,
        &got,
        &[
            post(0, "@wrap").cb("app.py", "h", "@wrap", "h"),
            get(1, "@wrap").cb("app.py", "h", "@wrap", "h"),
            exp("app.py")
                .site("app.add_api_route('/later',h)")
                .family("add_api_route")
                .recv("app.py", "app", "App()")
                .path("'/later'", "/later")
                .default_get()
                .cb_refused("h", "inner_decorator")
                .pos("app.add_api_route('/later'", 0),
        ],
    );
}

#[test]
fn verbs_and_argument_edges() {
    let verbs = [
        "get", "head", "post", "put", "delete", "patch", "options", "trace",
    ];
    let mut tail = String::new();
    for verb in verbs {
        tail += &format!("@app.{verb}(path='/{verb}')\ndef h_{verb}(): pass\n");
    }
    let source = app(&tail);
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("eight verbs", &got, (8, 8, 8));
    let wants: Vec<Exp> = [
        ("get", "GET"),
        ("head", "HEAD"),
        ("post", "POST"),
        ("put", "PUT"),
        ("delete", "DELETE"),
        ("patch", "PATCH"),
        ("options", "OPTIONS"),
        ("trace", "TRACE"),
    ]
    .into_iter()
    .map(|(verb, upper)| {
        let site: &'static str = Box::leak(format!("@app.{verb}(path='/{verb}')").into_boxed_str());
        let raw: &'static str = Box::leak(format!("'/{verb}'").into_boxed_str());
        let literal: &'static str = Box::leak(format!("/{verb}").into_boxed_str());
        let name: &'static str = Box::leak(format!("h_{verb}").into_boxed_str());
        let methods: &'static [&'static str] = Box::leak(Box::new([upper]));
        exp("app.py")
            .site(site)
            .family("verb")
            .recv("app.py", "app", "App()")
            .path(raw, literal)
            .m(methods)
            .cb("app.py", name, site, name)
    })
    .collect();
    check("eight verbs", &files, &got, &wants);

    let variants: [(&str, &str, Exp); 4] = [
        (
            "methods=None",
            "app.add_api_route('/n',h,methods=None)\n",
            add("app.add_api_route('/n',h,methods=None)", "/n", "'/n'").mtext("None"),
        ),
        (
            "methods=[]",
            "app.add_api_route('/e',h,methods=[])\n",
            add("app.add_api_route('/e',h,methods=[])", "/e", "'/e'")
                .mw(&[], "[]")
                .reason("registration", "unsupported_registration"),
        ),
        (
            "methods set",
            "app.add_api_route('/s',h,methods={'GET'})\n",
            add("app.add_api_route('/s',h,methods={'GET'})", "/s", "'/s'")
                .munk("{'GET'}")
                .reason("methods", "non_literal_methods"),
        ),
        (
            "methods unpacked",
            "app.add_api_route('/s',h,**opts)\n",
            add("app.add_api_route('/s',h,**opts)", "/s", "'/s'")
                .munk("**opts")
                .reason("methods", "non_literal_methods"),
        ),
    ];
    for (label, tail, mut want) in variants {
        if label == "methods=None" {
            // Omission or None supplies the known GET default with a null declaration.
            want.default = Some(&["GET"]);
        } else {
            want.default = None;
        }
        let source = app(tail);
        let files = [("app.py", source.as_str())];
        let got = run(&files);
        assert_counts(label, &got, (1, 1, 1));
        check(label, &files, &got, &[want]);
    }
}

#[test]
fn malformed_dynamic_and_callback_slots() {
    let source = app("app.add_api_route('/x',h,path='/dup')\n");
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("duplicate path slot", &got, (0, 0, 0));
    check(
        "duplicate path slot",
        &files,
        &got,
        &[exp("app.py")
            .site("app.add_api_route('/x',h,path='/dup')")
            .family("add_api_route")
            .recv("app.py", "app", "App()")
            .cb("app.py", "h", "def h", "h")
            .reason("registration", "unsupported_registration")],
    );

    let source = app("app.add_api_route('/x',h,['GET'])\n");
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("extra positional methods", &got, (1, 1, 1));
    check(
        "extra positional methods",
        &files,
        &got,
        &[exp("app.py")
            .site("app.add_api_route('/x',h,['GET'])")
            .family("add_api_route")
            .recv("app.py", "app", "App()")
            .path("'/x'", "/x")
            .cb("app.py", "h", "def h", "h")
            .reason("registration", "unsupported_registration")],
    );

    let source = app("app.add_api_route(path_var,missing,methods=['POST'])\n");
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("dynamic path, missing endpoint", &got, (1, 1, 0));
    check(
        "dynamic path, missing endpoint",
        &files,
        &got,
        &[exp("app.py")
            .site("app.add_api_route(path_var,missing,methods=['POST'])")
            .family("add_api_route")
            .recv("app.py", "app", "App()")
            .raw_path("path_var")
            .reason("path", "non_literal_path")
            .mw(&["POST"], "['POST']")
            .cb_refused("missing", "callback_unproven")],
    );

    let source = app("app.add_api_websocket_route('/ws',h,'ws')\n");
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("websocket name slot", &got, (1, 1, 1));
    check(
        "websocket name slot",
        &files,
        &got,
        &[exp("app.py")
            .site("app.add_api_websocket_route('/ws',h,'ws')")
            .family("add_api_websocket_route")
            .ws()
            .recv("app.py", "app", "App()")
            .path("'/ws'", "/ws")
            .cb("app.py", "h", "def h", "h")],
    );

    // Legacy members exist only on a proved FastAPI owner and stay private refusals.
    let source = app("app.add_route('/legacy',h)\n");
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    assert_counts("legacy add_route", &got, (0, 0, 0));
    assert_eq!(
        got.facts.len(),
        1,
        "legacy add_route: one private refusal fact"
    );
    assert_eq!(
        got.facts[0].reasons,
        vec![("registration", "unsupported_registration".to_owned())],
        "legacy add_route reason"
    );
}

#[test]
fn include_escape_is_scoped() {
    const ES2_10: &str = include_str!("../../../../../tests/routes_matrix/es2-10/app.py");
    let files = [("app.py", ES2_10)];
    let got = run(&files);
    assert_counts("es2-10", &got, (2, 2, 2));
    assert_eq!(got.facts.len(), 2, "no include fact");

    let escaped = ES2_10.replace(
        "app.include_router(feed",
        "app.include_router=opaque\napp.include_router(feed",
    );
    assert_ne!(escaped, ES2_10);
    let files = [("app.py", escaped.as_str())];
    let got = run(&files);
    assert_counts("replaced include_router", &got, (2, 0, 0));
    assert_eq!(got.facts.len(), 2, "no include fact");
    check(
        "replaced include_router",
        &files,
        &got,
        &[
            exp("app.py")
                .family("add_api_route")
                .unproven("receiver_unproven")
                .path("\"/status\"", "/status")
                .mw(&["GET"], "[\"GET\"]")
                .cb_refused("describe", "receiver_unproven"),
            exp("app.py")
                .family("add_api_websocket_route")
                .ws()
                .unproven("receiver_unproven")
                .path("\"/status\"", "/status")
                .cb_refused("stream", "receiver_unproven"),
        ],
    );
}

#[test]
fn formal_receiver_keeps_the_written_declaration() {
    // (source tail inside `def setup(app):`, site, family, path raw, methods)
    let cases: [(&str, &str, &str, &str, &str); 6] = [
        (
            " @app.get('/v')\n def h(): pass\n",
            "@app.get('/v')",
            "verb",
            "'/v'",
            "GET",
        ),
        (
            " @app.api_route('/a', methods=['PUT'])\n def h(): pass\n",
            "@app.api_route('/a', methods=['PUT'])",
            "api_route",
            "'/a'",
            "PUT",
        ),
        (
            " app.add_api_route('/r', h)\n",
            "app.add_api_route('/r', h)",
            "add_api_route",
            "'/r'",
            "",
        ),
        (
            " @app.websocket('/w')\n def h(): pass\n",
            "@app.websocket('/w')",
            "websocket",
            "'/w'",
            "",
        ),
        (
            " app.add_api_websocket_route('/s', h)\n",
            "app.add_api_websocket_route('/s', h)",
            "add_api_websocket_route",
            "'/s'",
            "",
        ),
        (
            " @app.post('/p')\n async def h(): pass\n",
            "@app.post('/p')",
            "verb",
            "'/p'",
            "POST",
        ),
    ];
    for (tail, site, family, raw, method) in cases {
        let source = format!("import fastapi\ndef h(): pass\ndef setup(app):\n{tail}");
        let source = if tail.contains("def h") {
            source.replacen("def h(): pass\n", "", 1)
        } else {
            source
        };
        let files = [("app.py", source.as_str())];
        let got = run(&files);
        assert_eq!(got.facts.len(), 1, "{site}: one retained fact");
        let fact = &got.facts[0];
        assert_eq!(fact.family, Some(family), "{site}: family");
        assert_eq!(
            fact.path.as_ref().map(|p| p.raw.as_str()),
            Some(raw),
            "{site}: path"
        );
        assert_eq!(fact.receiver, None, "{site}: receiver unproven");
        for want in [
            ("receiver", "receiver_unproven"),
            ("setup", "setup_activation_unproven"),
        ] {
            assert!(
                fact.reasons.iter().any(|r| (r.0, r.1.as_str()) == want),
                "{site}: {want:?} in {:?}",
                fact.reasons
            );
        }
        let _ = method;
    }
}

#[test]
fn guard_text_keeps_every_condition_of_the_arm() {
    let tail = "if a:\n if b:\n  app.add_api_route('/n',h)\nif c:\n pass\nelif d:\n app.add_api_route('/e',h)\nelse:\n app.add_api_route('/o',h)\n\
                def inst():\n if g:\n  app.add_api_route('/f',h)\n";
    let source = app(tail);
    let files = [("app.py", source.as_str())];
    let got = run(&files);
    let guards: Vec<_> = got.facts.iter().map(|f| f.setup_guard.as_deref()).collect();
    assert_eq!(
        guards,
        [Some("(a) and (b)"), Some("d"), Some("not (c)"), Some("g")]
    );
    let last = &got.facts[3];
    assert!(last
        .reasons
        .contains(&("setup", "setup_activation_unproven".to_owned())));
}

#[test]
fn empty_methods_with_a_generator_is_retained_not_refused() {
    let gen = "generate_unique_id_function=lambda r: 'x'";
    let cases = [
        (format!("{A}{H}app.add_api_route('/x',h,methods=[],{gen})\n"), false),
        (format!("{A}@app.api_route('/x',methods=[],{gen})\n{H}"), false),
        (format!("from fastapi import FastAPI as App\napp=App({gen})\n{H}app.add_api_route('/x',h,methods=[])\n"), false),
        (format!("from fastapi import APIRouter as R\napp=R({gen})\n{H}app.add_api_route('/x',h,methods=[])\n"), false),
        (format!("{A}{H}app.add_api_route('/x',h,methods=[])\n"), true),
        (format!("{A}{H}app.add_api_route('/x',h,methods=[],operation_id='')\n"), true),
    ];
    for (source, refused) in cases {
        let files = [("app.py", source.as_str())];
        let got = run(&files);
        assert_eq!(got.facts.len(), 1, "{source}");
        let fact = &got.facts[0];
        assert!(
            matches!(&fact.methods, Some(MethodSet::Known { known }) if known.is_empty()),
            "{source}: empty set retained"
        );
        let has = fact
            .reasons
            .contains(&("registration", "unsupported_registration".to_owned()));
        assert_eq!(has, refused, "{source}: unsupported_registration");
    }
}

const FORMAL: &str = "def test_x(app):\n @app.get('/x')\n def h(): pass\n";

fn assert_formal_fact(label: &str, got: &Collected) {
    assert_eq!(got.facts.len(), 1, "{label}: one retained fact");
    let fact = &got.facts[0];
    for want in [
        ("receiver", "receiver_unproven"),
        ("setup", "setup_activation_unproven"),
    ] {
        assert!(
            fact.reasons.iter().any(|r| (r.0, r.1.as_str()) == want),
            "{label}: {want:?} in {:?}",
            fact.reasons
        );
    }
}

#[test]
fn formal_without_fastapi_import_yields_nothing() {
    let got = run(&[("t.py", FORMAL)]);
    assert_eq!(got.facts.len(), 0, "pytest-style formal, no import");
    assert_counts("pytest-style formal", &got, (0, 0, 0));
}

#[test]
fn formal_with_each_accepted_fastapi_import_is_kept() {
    for import in [
        "import fastapi",
        "import fastapi.routing",
        "import fastapi as fa",
        "from fastapi import FastAPI",
        "from fastapi.routing import APIRouter",
    ] {
        let source = format!("{import}\n{FORMAL}");
        let got = run(&[("t.py", source.as_str())]);
        assert_formal_fact(import, &got);
    }
}

#[test]
fn formal_with_non_fastapi_imports_yields_nothing() {
    for import in [
        "import fastapi_utils",
        "from fastapi_utils import x",
        "from .fastapi import x",
    ] {
        let source = format!("{import}\n{FORMAL}");
        let got = run(&[("t.py", source.as_str())]);
        assert_eq!(got.facts.len(), 0, "{import}: no fact");
    }
}

#[test]
fn formal_with_a_repository_own_fastapi_module_yields_nothing() {
    let source = format!("from fastapi import x\n{FORMAL}");
    let got = run(&[("fastapi.py", "x = 1\n"), ("t.py", source.as_str())]);
    assert_eq!(got.facts.len(), 0, "own fastapi.py shadows the package");
}

#[test]
fn nested_guard_conjuncts_are_parenthesized() {
    let tail = "if a or b:\n if c:\n  app.add_api_route('/n',h)\n";
    let source = app(tail);
    let got = run(&[("app.py", source.as_str())]);
    let guards: Vec<_> = got.facts.iter().map(|f| f.setup_guard.as_deref()).collect();
    assert_eq!(guards, [Some("(a or b) and (c)")]);
}
