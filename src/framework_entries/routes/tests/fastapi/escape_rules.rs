use super::constructor_rules::{
    app_id, full, incomplete, mount_at, query, receiver, record, row, row_result, site, suffix,
    CHILD, IMPORTS, INCLUDE,
};
use super::*;
use serde_json::json;

const ESCAPED: &str = "escaped_application";
const UNCERTIFIED: &str = "uncertified_lifespan";
const UNSUPPORTED: Reason = Reason::UnsupportedRegistration;
const DIRECT: &str = "@app.get('/direct')\ndef direct(): pass\n";

fn unproven(reason: Reason) -> Receiver {
    Receiver::Unproven { reason }
}

fn escape_case(
    file: &str,
    prelude: &str,
    use_app: &str,
    use_site: Option<(&str, &str)>,
    other_files: &[(&str, &str)],
) -> Option<String> {
    let source = format!("{IMPORTS}{prelude}app = FastAPI()\n{CHILD}{use_app}{INCLUDE}\n{DIRECT}");
    let mut sources = vec![(file, source.as_str())];
    sources.extend_from_slice(other_files);
    let table = query(&sources, None).unwrap();
    let app = app_id(file, &source, "app");
    let child = receiver(&router_id(&sources, (file, "r", ("APIRouter(", 0))));
    let mount_site = site(file, &source, INCLUDE, INCLUDE);
    let mount = mount_at(&table, &mount_site);
    let child_row = row(&table, "/x");
    let direct_row = row(&table, "/direct");

    let want_incomplete = use_site
        .map(|(anchor, span)| json!([record(&app, site(file, &source, anchor, span), ESCAPED)]));
    let want_child = json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]]);
    let (want_direct, want_receiver) = if use_site.is_some() {
        (
            json!([true, "receiver_unproven", []]),
            unproven(Reason::ReceiverUnproven),
        )
    } else {
        (json!([null, null, [full(&app, "/direct")]]), receiver(&app))
    };
    let actual_incomplete = incomplete(&table);
    let actual_child = row_result(child_row);
    let actual_direct = row_result(direct_row);
    (mount.parent != receiver(&app)
        || mount.child.receiver != child
        || mount.prefix != (MountPrefix::Literal { value: "/api".into() })
        || child_row.receiver != child
        || actual_child != want_child
        || direct_row.receiver != want_receiver
        || actual_direct != want_direct
        || actual_incomplete != want_incomplete
        || table.summary().diagnostics.iter().any(|d| d.site == mount_site)
        || !table.summary().failed_roots.is_empty())
        .then(|| format!(
            "{file}: {prelude}{use_app}expected a proved mount and released full path {want_child}, direct {want_receiver:?} {want_direct}, incomplete records {want_incomplete:?}; got {mount:?}, child {actual_child}, direct {:?} {actual_direct}, incomplete {actual_incomplete:?}, diagnostics {:?}",
            direct_row.receiver, table.summary().diagnostics
        ))
}

#[test]
fn opaque_argument_stores_and_return_release_only_the_copy() {
    let differences: Vec<_> = [
        ("opaque(app)\n", "opaque(app)", "app"),
        ("values = {}\nvalues['app'] = app\n", "] = app", "app"),
        ("holder.app = app\n", "= app", "app"),
        ("def handoff():\n    return app\n", "return app", "app"),
    ]
    .into_iter()
    .filter_map(|(code, anchor, span)| escape_case("entry.py", "", code, Some((anchor, span)), &[]))
    .collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

const TERMINALS: &[(&str, &str)] = &[
    ("uvicorn", "run"),
    ("uvicorn", "Config"),
    ("fastapi.testclient", "TestClient"),
    ("starlette.testclient", "TestClient"),
    ("httpx", "ASGITransport"),
];

#[test]
fn each_native_terminal_exempts_qualified_and_aliased_direct_app_arguments() {
    let mut differences = Vec::new();
    for &(module, member) in TERMINALS {
        for arg in ["app", "app=app"] {
            for (import, invoke) in [
                (
                    format!("import {module}\n"),
                    format!("{module}.{member}({arg})\n"),
                ),
                (
                    format!("from {module} import {member} as launch\n"),
                    format!("launch({arg})\n"),
                ),
                (
                    format!("import {module} as launcher\n"),
                    format!("launcher.{member}({arg})\n"),
                ),
            ] {
                differences.extend(escape_case("entry.py", &import, &invoke, None, &[]));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn each_terminal_requires_reaching_provenance_and_one_direct_app_slot() {
    let mut differences = Vec::new();
    for &(module, member) in TERMINALS {
        let import = format!("from {module} import {member} as launch\n");
        let qualified = format!("import {module} as launcher\nlauncher = replacement\n");
        let shadow_call = format!("launcher.{member}(app)\n");
        let local = format!("def {member}(*args, **kwargs): pass\n");
        let local_call = format!("{member}(app)\n");
        let competing = format!("{import}launch = replacement\n");
        let before = format!("launch(app)\n{import}");
        for (prelude, use_app, anchor) in [
            (import.as_str(), "launch(other, app)\n", ", app)"),
            (&qualified, &shadow_call, "(app)"),
            (&local, &local_call, "(app)"),
            (&competing, "launch(app)\n", "(app)"),
            ("", &before, "(app)"),
            (&import, "launch(app, app=other)\n", "(app,"),
            (&import, "launch(*unpack, app=app)\n", "=app)"),
            (&import, "launch(**unpack, app=app)\n", "=app)"),
            (&import, "launch([app])\n", "[app]"),
        ] {
            differences.extend(escape_case(
                "entry.py",
                prelude,
                use_app,
                Some((anchor, "app")),
                &[],
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn repository_shadow_of_a_terminal_is_an_ordinary_handoff() {
    let mut differences = Vec::new();
    for &(module, member) in TERMINALS
        .iter()
        .filter(|&&(module, _)| module != "fastapi.testclient")
    {
        let import = format!("from {module} import {member} as launch\n");
        let shadow = format!("{}.py", module.replace('.', "/"));
        let body = format!("def {member}(*args, **kwargs): pass\n");
        differences.extend(escape_case(
            "entry.py",
            &import,
            "launch(app)\n",
            Some(("(app)", "app")),
            &[(&shadow, &body)],
        ));
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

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

#[test]
fn test_file_uses_are_exempt_at_the_use_site() {
    let mut differences = Vec::new();
    for (file, use_app, is_test) in [
        ("tests/util.py", "opaque(app)\n", true),
        ("tests/util.py", "holder.app = app\n", true),
        ("src/TeSt/util.py", "opaque(app)\n", true),
        ("src/__TESTS__/util.py", "opaque(app)\n", true),
        ("src/TESTDATA/util.py", "opaque(app)\n", true),
        ("src/Test_util.PY", "opaque(app)\n", true),
        ("src/util_Test.py", "opaque(app)\n", true),
        ("src/util.Test.case.py", "opaque(app)\n", true),
        ("src/util.Spec.case.py", "opaque(app)\n", true),
        ("src/tests_helpers/util.py", "opaque(app)\n", false),
        ("fixtures/util.py", "opaque(app)\n", false),
        ("spec/util.py", "opaque(app)\n", false),
        ("src/util.py", "def test_x():\n    opaque(app)\n", false),
    ] {
        differences.extend(escape_case(
            file,
            "",
            use_app,
            (!is_test).then_some(("(app)", "app")),
            &[],
        ));
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn an_imported_test_use_does_not_poison_the_production_application() {
    let source = format!("{IMPORTS}app = FastAPI()\n{CHILD}{DIRECT}{INCLUDE}\n");
    let uses = "from entry import app\nholder.app = app\n";
    let sources = [("entry.py", source.as_str()), ("tests/util.py", uses)];
    let table = query(&sources, None).unwrap();
    let app = app_id("entry.py", &source, "app");
    assert_eq!(
        row_result(row(&table, "/x")),
        json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]]),
        "test-file handoff must leave the production app's full copy installed"
    );
    assert_eq!(
        row_result(row(&table, "/direct")),
        json!([null, null, [full(&app, "/direct")]])
    );
    assert_eq!(incomplete(&table), None);
}

fn diagnostic(table: &RouteTable, at: Site, reason: Reason) {
    let expected = Diagnostic { site: at, reason };
    assert!(
        table.summary().diagnostics.contains(&expected),
        "expected diagnostic {expected:?}; got {:?}",
        table.summary().diagnostics
    );
}

#[test]
// CONTROL: hard writes and a replaced member cannot use the handoff exception.
fn control_hard_mutation_and_replaced_include_stay_refused() {
    for (file, write, child_unproven) in [
        ("app.py", "app.title = 'changed'", false),
        ("tests/util.py", "app.title = 'changed'", false),
        ("app.py", "app.include_router = replacement", true),
    ] {
        let source = format!("{IMPORTS}app = FastAPI()\n{CHILD}opaque(app)\n{write}\n{INCLUDE}\n");
        let sources = [(file, source.as_str())];
        let table = query(&sources, None).unwrap();
        let at = site(file, &source, INCLUDE, INCLUDE);
        let mount = mount_at(&table, &at);
        assert_eq!(mount.parent, unproven(Reason::ReceiverUnproven), "{write}");
        let child = row(&table, "/x");
        if child_unproven {
            assert_eq!(mount.child.receiver, unproven(Reason::MountChildUnproven));
            assert_eq!(child.receiver, unproven(Reason::ReceiverUnproven));
            assert_eq!(row_result(child), json!([true, "receiver_unproven", []]));
        } else {
            let router = receiver(&router_id(&sources, (file, "r", ("APIRouter(", 0))));
            assert_eq!(mount.child.receiver, router);
            assert_eq!(child.receiver, router);
            assert_eq!(
                row_result(child),
                json!([true, "unsupported_registration", [suffix("/child/x")]])
            );
        }
        diagnostic(&table, at, Reason::ReceiverUnproven);
    }
}

#[test]
// CONTROL: a mount through an imported or aliased parent, and a mount of an escaped child.
fn control_copy_does_not_extend_to_other_receiver_shapes() {
    let owner = "from fastapi import FastAPI\napp = FastAPI()\n";
    for (prelude, use_app, parent) in [
        ("from owner import app\n", "opaque(app)\n", "app"),
        ("app = FastAPI()\n", "alias = app\nopaque(alias)\n", "alias"),
        ("app = FastAPI()\n", "opaque(r)\n", "app"),
    ] {
        let call = format!("{parent}.include_router(r, prefix='/api')");
        let source = format!("{IMPORTS}{prelude}{CHILD}{use_app}{call}\n");
        let sources = [("entry.py", source.as_str()), ("owner.py", owner)];
        let table = query(&sources, None).unwrap();
        let at = site("entry.py", &source, &call, &call);
        let child = row(&table, "/x");
        if use_app == "opaque(r)\n" {
            let mount = mount_at(&table, &at);
            assert_eq!(mount.parent, receiver(&app_id("entry.py", &source, "app")));
            assert_eq!(mount.child.receiver, unproven(Reason::MountChildUnproven));
            assert_eq!(child.receiver, unproven(Reason::ReceiverUnproven));
            assert_eq!(row_result(child), json!([true, "receiver_unproven", []]));
            diagnostic(&table, at, Reason::MountChildUnproven);
        } else {
            let router = receiver(&router_id(&sources, ("entry.py", "r", ("APIRouter(", 0))));
            assert_eq!(child.receiver, router);
            assert_eq!(row_result(child), json!([null, null, [suffix("/child/x")]]));
            if parent == "alias" {
                assert_eq!(table.mounts(), []);
                assert_eq!(table.summary().diagnostics, []);
            } else {
                let mount = mount_at(&table, &at);
                assert_eq!(mount.parent, unproven(Reason::ReceiverUnproven));
                assert_eq!(mount.child.receiver, router);
                diagnostic(&table, at.clone(), Reason::ReceiverUnproven);
                diagnostic(&table, at, Reason::SetupOrderUnproven);
            }
        }
    }
}

#[test]
fn incomplete_escape_keeps_same_file_snapshot_cutoff_and_clean_sibling() {
    let source = format!(
        "{IMPORTS}app = FastAPI()\nother = FastAPI()\n{CHILD}opaque(app)\n{INCLUDE}\n\
         @r.get('/late')\ndef late(): pass\nother.include_router(r, prefix='/other')\n"
    );
    let table = query(&[("app.py", &source)], None).unwrap();
    let app = app_id("app.py", &source, "app");
    let other = app_id("app.py", &source, "other");
    assert_eq!(
        row_result(row(&table, "/late")),
        json!([
            null,
            null,
            [full(&other, "/other/child/late"), suffix("/child/late")]
        ])
    );
    assert_eq!(
        row_result(row(&table, "/x")),
        json!([
            null,
            null,
            [
                full(&app, "/api/child/x"),
                full(&other, "/other/child/x"),
                suffix("/child/x")
            ]
        ]),
        "escaped root releases its snapshot and the independent root keeps its full path"
    );
    assert_eq!(
        incomplete(&table),
        Some(json!([record(
            &app,
            site("app.py", &source, "opaque(app)", "app"),
            ESCAPED
        )]))
    );
}

#[test]
fn an_imported_child_and_two_causes_keep_one_installation() {
    let child = format!("from fastapi import APIRouter\n{CHILD}");
    let source = format!(
        "{IMPORTS}from child import r\napp = FastAPI(lifespan=missing)\nopaque(app)\n{INCLUDE}\n"
    );
    let sources = [("app.py", source.as_str()), ("child.py", child.as_str())];
    let table = query(&sources, None).unwrap();
    let app = app_id("app.py", &source, "app");
    let expected_paths = json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]]);
    let expected_records = json!([
        record(
            &app,
            site("app.py", &source, "lifespan=missing", "missing"),
            UNCERTIFIED
        ),
        record(&app, site("app.py", &source, "opaque(app)", "app"), ESCAPED),
    ]);
    assert_eq!(
        (row_result(row(&table, "/x")), incomplete(&table)),
        (expected_paths, Some(expected_records)),
        "the imported child needs a released full path and both incomplete records"
    );
    let mount = mount_at(&table, &site("app.py", &source, INCLUDE, INCLUDE));
    assert_eq!(mount.parent, receiver(&app));
    assert_eq!(
        mount.child.receiver,
        receiver(&router_id(&sources, ("child.py", "r", ("APIRouter(", 0))))
    );
    assert_eq!(table.summary().diagnostics, []);
}

#[test]
fn explicit_selection_filters_incomplete_records_and_keeps_zero_slot_roots() {
    let source = format!(
        "{IMPORTS}z = FastAPI(lifespan=bad_z)\napp = FastAPI(lifespan=bad_app)\n\
         empty = FastAPI(lifespan=bad_empty)\nclean = FastAPI()\n{CHILD}{INCLUDE}\n\
         @z.get('/z')\ndef show_z(): pass\n@clean.get('/clean')\ndef show_clean(): pass\n"
    );
    let sources = [("entry.py", source.as_str())];
    let expected = |binding: &str, value: &str| {
        record(
            &app_id("entry.py", &source, binding),
            site("entry.py", &source, &format!("lifespan={value}"), value),
            UNCERTIFIED,
        )
    };
    let app = app_id("entry.py", &source, "app");
    let all = query(&sources, None).unwrap();
    let selected = query(&sources, Some("entry:app")).unwrap();
    let id = serde_json::to_string(&app).unwrap();
    let selected_by_identity = query(&sources, Some(&id)).unwrap();
    let clean = query(&sources, Some("entry:clean")).unwrap();
    assert_eq!(
        clean
            .routes()
            .iter()
            .filter(|r| r.receiver == receiver(&app))
            .count(),
        0
    );
    assert_eq!(incomplete(&clean), None);
    assert_eq!(
        (
            incomplete(&all),
            incomplete(&selected),
            incomplete(&selected_by_identity)
        ),
        (
            Some(json!([
                expected("app", "bad_app"),
                expected("empty", "bad_empty"),
                expected("z", "bad_z")
            ])),
            Some(json!([expected("app", "bad_app")])),
            Some(json!([expected("app", "bad_app")])),
        ),
        "missing sorted incomplete records for all roots or filtered records for the selected root",
    );
    assert_eq!(
        row_result(row(&selected, "/x")),
        json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]])
    );
    assert!(selected
        .routes()
        .iter()
        .all(|r| r.framework == Framework::FastApi));
    assert_eq!(
        selected
            .mounts()
            .iter()
            .map(|m| &m.parent)
            .collect::<Vec<_>>(),
        [&receiver(&app)]
    );
}

#[test]
fn incomplete_records_survive_the_shared_flask_diagnostic_span() {
    let source = binding::mixed()
        .replace("app=App()", "app = FastAPI(lifespan=missing)")
        .replace("FastAPI as App", "FastAPI");
    let sources = [("app.py", source.as_str()), ("owner.py", OWNER)];
    let table = query(&sources, None).unwrap();
    let span = site("app.py", &source, "import router as r", "router");
    assert_eq!(
        table
            .summary()
            .diagnostics
            .iter()
            .filter(|d| d.site == span)
            .collect::<Vec<_>>(),
        [&Diagnostic {
            site: span.clone(),
            reason: Reason::MultiWrite
        }]
    );
    assert_eq!(
        row_result(row(&table, "/held")),
        json!([true, "imported_unproven", []])
    );
    assert_eq!(
        incomplete(&table),
        Some(json!([record(
            &app_id("app.py", &source, "app"),
            site("app.py", &source, "lifespan=missing", "missing"),
            UNCERTIFIED
        )])),
        "missing incomplete record alongside the shared Flask diagnostic"
    );
}

#[test]
fn incomplete_applications_keep_each_withholding_trigger_and_overlaps() {
    const SEED: &str = "StarRoute('/seed', endpoint)";
    const UNKNOWN: &str = "app.include_router(mystery)";
    const CLASS: &str = "app.router.route_class = object";
    const WRITE: &str = "app.router.routes.append(object())";
    let mut differences = Vec::new();
    for (seed, events) in [
        (false, &[UNKNOWN][..]),
        (true, &[][..]),
        (false, &[CLASS][..]),
        (false, &[WRITE][..]),
        (true, &[UNKNOWN, CLASS, WRITE][..]),
    ] {
        let seeds = if seed {
            format!(", routes=[{SEED}]")
        } else {
            String::new()
        };
        let source = format!(
            "{IMPORTS}from starlette.routing import Route as StarRoute\nfrom mystery import router as mystery\n\
             def endpoint(request): pass\napp = FastAPI(lifespan=missing{seeds})\nother = FastAPI()\n{CHILD}\
             @app.get('/affected')\ndef affected(): pass\n{INCLUDE}\nother.include_router(r, prefix='/other')\n{}\n",
            events.join("\n")
        );
        let table = query(&[("app.py", &source)], None).unwrap();
        let app = app_id("app.py", &source, "app");
        let other = app_id("app.py", &source, "other");
        let expected = Some(json!([record(
            &app,
            site("app.py", &source, "lifespan=missing", "missing"),
            UNCERTIFIED
        )]));
        let got = incomplete(&table);
        if got != expected {
            differences.push(format!("seed={seed}, {events:?}: missing incomplete summary record; expected {expected:?}, got {got:?}"));
        }
        assert_eq!(
            row_result(row(&table, "/affected")),
            json!([true, "unsupported_registration", []]),
            "seed={seed} {events:?}"
        );
        assert_eq!(
            row_result(row(&table, "/x")),
            json!([
                true,
                "unsupported_registration",
                [full(&other, "/other/child/x"), suffix("/child/x")]
            ]),
            "seed={seed} {events:?}"
        );
        for event in events.iter().copied().chain(seed.then_some(SEED)) {
            diagnostic(
                &table,
                site("app.py", &source, event, event),
                if event == UNKNOWN {
                    Reason::MountChildUnproven
                } else {
                    UNSUPPORTED
                },
            );
        }
        assert_eq!(table.summary().failed_roots, []);
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
// CONTROL: the unresolved-mount trigger also belongs to a proved standalone router.
fn control_proved_router_with_unknown_child_keeps_its_trigger() {
    let call = "r.include_router(mystery)";
    let source = format!("{IMPORTS}from missing import router as mystery\n{CHILD}{call}\n");
    let sources = [("app.py", source.as_str())];
    let table = query(&sources, None).unwrap();
    let router = receiver(&router_id(&sources, ("app.py", "r", ("APIRouter(", 0))));
    let row = row(&table, "/x");
    assert_eq!(row.receiver, router);
    assert_eq!(
        row_result(row),
        json!([true, "unsupported_registration", []])
    );
    let at = site("app.py", &source, call, call);
    let mount = mount_at(&table, &at);
    assert_eq!(mount.parent, router);
    assert_eq!(mount.child.receiver, unproven(Reason::MountChildUnproven));
    diagnostic(&table, at, Reason::MountChildUnproven);
    assert_eq!(incomplete(&table), None);
}

#[test]
fn escaped_application_cannot_copy_after_a_refused_write() {
    let refused = "app.include_router(r, prefix=prefix)";
    let source = format!(
        "{IMPORTS}app = FastAPI()\n{CHILD}opaque(app)\n\
         prefix = '/first'\n{refused}\n{INCLUDE}\n{DIRECT}"
    );
    let sources = [("app.py", source.as_str())];
    let table = query(&sources, None).unwrap();
    let app = app_id("app.py", &source, "app");
    let at = site("app.py", &source, INCLUDE, INCLUDE);
    let mount = mount_at(&table, &at);
    let expected = Some(json!([record(
        &app,
        site("app.py", &source, "opaque(app)", "app"),
        ESCAPED
    )]));
    assert_eq!(
        (mount.parent.clone(), incomplete(&table)),
        (receiver(&app), expected),
        "missing mount-specific parent proof or incomplete record after an opaque handoff"
    );
    diagnostic(
        &table,
        site("app.py", &source, refused, refused),
        Reason::VariablePrefix,
    );
    diagnostic(&table, at, Reason::SetupOrderUnproven);
    assert_eq!(
        row_result(row(&table, "/x")),
        json!([true, "unsupported_registration", [suffix("/child/x")]])
    );
    let direct = row(&table, "/direct");
    assert_eq!(direct.receiver, unproven(Reason::ReceiverUnproven));
    assert_eq!(
        row_result(direct),
        json!([true, "unsupported_registration", []])
    );
}

#[test]
// CONTROL: the genuine refused import activates; each reaching local definition displaces it.
fn control_reaching_local_class_and_def_win_over_a_refused_native_import() {
    let import = "try:\n    from fastapi import FastAPI\nexcept ImportError:\n    raise RuntimeError('missing')\n";
    let tail = "app = FastAPI()\n@app.get('/x')\ndef x(): pass\n";
    let native = format!("{import}{tail}");
    let native_table = query(&[("app.py", &native)], None).unwrap();
    assert_eq!(
        native_table.summary().enabled_adapters,
        [Framework::FastApi, Framework::Flask].into()
    );
    diagnostic(
        &native_table,
        site("app.py", &native, "import FastAPI", "FastAPI"),
        Reason::NestedSingle,
    );
    assert_eq!(
        row_result(row(&native_table, "/x")),
        json!([true, "receiver_unproven", []])
    );
    for definition in [
        "class FastAPI:\n    def get(self, path): return lambda f: f\n",
        "def FastAPI(): return FakeApplication()\n",
    ] {
        let source = format!("{import}{definition}{tail}");
        let table = query(&[("app.py", &source)], None).unwrap();
        assert_eq!(
            table.summary().enabled_adapters,
            [Framework::Flask].into(),
            "{definition}"
        );
        assert_eq!(table.routes(), [], "{definition}");
        assert_eq!(table.mounts(), [], "{definition}");
        assert_eq!(table.summary().diagnostics, [], "{definition}");
        assert_eq!(incomplete(&table), None, "{definition}");
    }
}
