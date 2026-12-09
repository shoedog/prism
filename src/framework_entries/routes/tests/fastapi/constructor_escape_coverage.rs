use super::{
    constructor_rules::{
        app_id, full, incomplete, mount_at, query, receiver, record, row, row_result, site, suffix,
        CHILD, IMPORTS, INCLUDE,
    },
    *,
};
use serde_json::json;

const FILE: &str = "app.py";
const DIRECT: &str = "@app.get('/direct')\ndef direct(): pass\n";

fn assert_constructor_copy(args: &str, admitted: bool) {
    let source = format!("{IMPORTS}app = FastAPI({args})\n{CHILD}{INCLUDE}\n");
    let sources = [(FILE, source.as_str())];
    let table = query(&sources, None).unwrap();
    let root = app_id(FILE, &source, "app");
    let child = receiver(&router_id(&sources, (FILE, "r", ("APIRouter(", 0))));
    let at = site(FILE, &source, INCLUDE, INCLUDE);
    let mount = mount_at(&table, &at);
    assert_eq!(
        (&mount.parent, &mount.child.receiver),
        (&receiver(&root), &child),
        "{args}"
    );
    let route = row(&table, "/x");
    assert_eq!(route.receiver, child, "{args}");
    let expected = if admitted {
        json!([
            null,
            null,
            [full(&root, "/api/child/x"), suffix("/child/x")]
        ])
    } else {
        json!([null, null, [suffix("/child/x")]])
    };
    assert_eq!(row_result(route), expected, "{args}");
    let diagnostics: Vec<_> = (!admitted)
        .then_some(Diagnostic {
            site: at,
            reason: Reason::UnsupportedRegistration,
        })
        .into_iter()
        .collect();
    assert_eq!(table.summary().diagnostics, diagnostics, "{args}");
    assert_eq!(incomplete(&table), None, "{args}");
}

#[test]
fn constructor_text_checks_signed_zero_and_nonzero_metadata() {
    for (zero, nonzero) in [
        ("0", "10"),
        ("-0b0_0", "-0b0_1"),
        ("+0O_0", "+0O_1"),
        ("-(0X0_0)", "-(0X0_A)"),
        ("0J", "1J"),
        ("-0_0.0_0e+3", "-0_0.1_0e+3"),
        ("+0.0J", "+0.5J"),
    ] {
        assert_constructor_copy(&format!("title={zero}"), false);
        assert_constructor_copy(&format!("title={nonzero}"), true);
    }
    assert_constructor_copy("version=+1", true);
    assert_constructor_copy("version=~1", false);
    assert_constructor_copy("version=-value", false);
}

#[test]
fn constructor_text_checks_all_concatenated_parts_and_reachable_arms() {
    for (args, admitted) in [
        ("title='' r\"\"", false),
        ("title='' r\"name\"", true),
        ("version=('' '' if flag else -0.0)", false),
        ("version=('' '' if flag else +1.0)", true),
        ("title=('name' if False else '' '')", false),
        ("title=('name' if True else '' '')", true),
    ] {
        assert_constructor_copy(args, admitted);
    }
}

fn assert_lifespan_certificate(formal: &str, body: &str, certified: bool) {
    let source = format!(
        "{IMPORTS}async def life({formal}):\n{body}\napp = FastAPI(lifespan=life)\n{CHILD}{INCLUDE}\n"
    );
    let table = query(&[(FILE, &source)], None).unwrap();
    let root = app_id(FILE, &source, "app");
    let label = format!("{formal}:\n{body}");
    assert_eq!(
        row_result(row(&table, "/x")),
        json!([
            null,
            null,
            [full(&root, "/api/child/x"), suffix("/child/x")]
        ]),
        "{label}"
    );
    let expected = (!certified).then(|| {
        json!([record(
            &root,
            site(FILE, &source, "life)\n", "life"),
            "uncertified_lifespan"
        )])
    });
    assert_eq!(incomplete(&table), expected, "{label}");
    assert_eq!(table.summary().diagnostics, [], "{label}");
}

#[test]
fn lifespan_annotation_requires_a_named_first_parameter_and_state_only_use() {
    assert_lifespan_certificate("app: FastAPI", "    yield app.state", true);
    assert_lifespan_certificate("app: FastAPI", "    yield app", false);
    assert_lifespan_certificate("*app: FastAPI", "    yield", false);
}

#[test]
fn lifespan_import_components_are_labels_even_when_spelled_like_the_formal() {
    let imports =
        "    import service.app as service\n    from .app import registry\n    yield app.state";
    assert_lifespan_certificate("app", imports, true);
    assert_lifespan_certificate("app", &format!("    observe(app)\n{imports}"), false);
    assert_lifespan_certificate("app", "    import app.registry\n    yield", false);
}

enum Handoff {
    Exempt,
    Recorded(Site),
    Blocked,
}

fn assert_handoff(sources: &[(&str, &str)], handoff: Handoff, label: &str) {
    let source = sources[0].1;
    let table = query(sources, None).unwrap();
    let root = app_id(FILE, source, "app");
    let child = receiver(&router_id(sources, (FILE, "r", ("APIRouter(", 0))));
    let unproven = Receiver::Unproven {
        reason: Reason::ReceiverUnproven,
    };
    let mount_site = site(FILE, source, INCLUDE, INCLUDE);
    let mount = mount_at(&table, &mount_site);
    let child_row = row(&table, "/x");
    let direct = row(&table, "/direct");
    let blocked = matches!(handoff, Handoff::Blocked);
    assert_eq!(
        mount.parent,
        if blocked {
            unproven.clone()
        } else {
            receiver(&root)
        },
        "{label}"
    );
    assert_eq!(mount.child.receiver, child, "{label}");
    assert_eq!(
        mount.prefix,
        MountPrefix::Literal {
            value: "/api".into()
        },
        "{label}"
    );
    assert_eq!(child_row.receiver, child, "{label}");
    let expected_child = if blocked {
        json!([true, "unsupported_registration", [suffix("/child/x")]])
    } else {
        json!([
            null,
            null,
            [full(&root, "/api/child/x"), suffix("/child/x")]
        ])
    };
    assert_eq!(row_result(child_row), expected_child, "{label}");
    let (direct_receiver, expected_direct) = match handoff {
        Handoff::Exempt => (
            receiver(&root),
            json!([null, null, [full(&root, "/direct")]]),
        ),
        Handoff::Recorded(_) => (unproven.clone(), json!([true, "receiver_unproven", []])),
        Handoff::Blocked => (unproven, json!([true, "unsupported_registration", []])),
    };
    assert_eq!(direct.receiver, direct_receiver, "{label}");
    assert_eq!(row_result(direct), expected_direct, "{label}");
    let expected_records = match handoff {
        Handoff::Recorded(at) => Some(json!([record(&root, at, "escaped_application")])),
        _ => None,
    };
    assert_eq!(incomplete(&table), expected_records, "{label}");
    let mount_diagnostics: Vec<_> = table
        .summary()
        .diagnostics
        .iter()
        .filter(|d| d.site == mount_site)
        .map(|d| d.reason)
        .collect();
    assert_eq!(
        mount_diagnostics,
        if blocked {
            vec![Reason::ReceiverUnproven]
        } else {
            vec![]
        },
        "{label}"
    );
    assert_eq!(table.summary().failed_roots, [], "{label}");
}

fn local_handoff(before: &str, after: &str, at: Option<(&str, &str)>) {
    let source = format!("{IMPORTS}{before}app = FastAPI()\n{CHILD}{after}\n{INCLUDE}\n{DIRECT}");
    let handoff = at.map_or(Handoff::Exempt, |(anchor, span)| {
        Handoff::Recorded(site(FILE, &source, anchor, span))
    });
    assert_handoff(&[(FILE, &source)], handoff, &format!("{before}{after}"));
}

#[test]
fn terminal_requires_a_member_of_an_explicit_absolute_import() {
    local_handoff(
        "import starlette.testclient\n",
        "starlette.testclient.TestClient(app)",
        None,
    );
    local_handoff(
        "import starlette\n",
        "starlette.testclient.TestClient(app)",
        Some(("TestClient(app)", "app")),
    );
    local_handoff(
        "import uvicorn as launch\n",
        "launch(app)",
        Some(("launch(app)", "app")),
    );
    local_handoff("from uvicorn import run as launch\n", "launch(app)", None);
    local_handoff(
        "from uvicorn import run as __launch\n",
        "__launch(app)",
        Some(("__launch(app)", "app")),
    );
    local_handoff(
        "import uvicorn\n",
        "(select()).run(app)",
        Some(("run(app)", "app")),
    );

    let source = format!("{IMPORTS}app = FastAPI()\n{CHILD}{INCLUDE}\n{DIRECT}");
    let uses = "from . import run as launch\nfrom app import app\nlaunch(app)\n";
    let use_file = "uvicorn/serve.py";
    assert_handoff(
        &[(FILE, &source), (use_file, uses)],
        Handoff::Recorded(site(use_file, uses, "launch(app)", "app")),
        uses,
    );
}

#[test]
fn terminal_alias_depth_and_module_binding_order_are_bounded() {
    let mut aliases = "from uvicorn import run as launch_0\n".to_owned();
    for index in 1..=23 {
        aliases.push_str(&format!("launch_{index} = launch_{}\n", index - 1));
    }
    local_handoff(&aliases, "launch_23(app)", None);
    aliases.push_str("launch_24 = launch_23\n");
    local_handoff(&aliases, "launch_24(app)", Some(("launch_24(app)", "app")));

    let use_app = "def serve():\n    launch(app)\n";
    let import = "from uvicorn import run as launch\n";
    local_handoff(import, use_app, None);
    local_handoff(
        "",
        &format!("{use_app}{import}"),
        Some(("launch(app)", "app")),
    );
}

#[test]
fn terminal_app_slot_refuses_duplicate_keywords_and_positional_after_keyword() {
    let import = "from uvicorn import run as launch\n";
    local_handoff(import, "launch(app, host='localhost')", None);
    local_handoff(import, "launch(host='localhost', app=app)", None);
    // Tree-sitter recognizes these argument lists even though Python rejects them.
    local_handoff(
        import,
        "launch(app, host='localhost', host='localhost')",
        Some(("launch(app,", "app")),
    );
    local_handoff(
        import,
        "launch(host='localhost', app)",
        Some((", app)", "app")),
    );
}

#[test]
fn imported_qualified_application_is_attributed_to_its_allocation() {
    let source = format!("{IMPORTS}app = FastAPI()\n{CHILD}{INCLUDE}\n{DIRECT}");
    let file = "consumer.py";
    let uses = "import app as owner\nfrom uvicorn import run\nrun(owner.app)\n";
    assert_handoff(&[(FILE, &source), (file, uses)], Handoff::Exempt, uses);
    let uses = "import app as owner\nopaque(owner.app)\n";
    assert_handoff(
        &[(FILE, &source), (file, uses)],
        Handoff::Recorded(site(file, uses, "opaque(owner.app)", "owner.app")),
        uses,
    );
}

#[test]
fn competing_application_aliases_block_the_handoff_mount_exception() {
    local_handoff(
        "",
        "def expose():\n    alias = app\n    opaque(alias)",
        Some(("opaque(alias)", "alias")),
    );
    for use_app in [
        "alias = app\nalias = None\nopaque(alias)",
        "def expose():\n    alias = app\n    alias = app\n    opaque(alias)",
    ] {
        let source =
            format!("{IMPORTS}app = FastAPI()\n{CHILD}opaque(app)\n{use_app}\n{INCLUDE}\n{DIRECT}");
        assert_handoff(&[(FILE, &source)], Handoff::Blocked, use_app);
    }
}

#[test]
fn return_and_store_expression_lists_record_the_application_member() {
    for (source, anchor) in [
        ("def expose():\n    return 0, app", "return 0, app"),
        ("holder.payload = 0, app", "= 0, app"),
    ] {
        local_handoff("", source, Some((anchor, "app")));
    }
    local_handoff(
        "",
        "def expose():\n    return 0, app.state\nholder.payload = 0, app.state",
        None,
    );
}

#[test]
fn hard_application_writes_cancel_a_proved_handoff_copy() {
    local_handoff(
        "",
        "opaque(app)\napp.state.ready = True\nlen(app.routes)",
        Some(("opaque(app)", "app")),
    );
    for write in [
        "app.title = 'changed'",
        "app.routes[0] = replacement",
        "app.router.routes.reverse()",
    ] {
        let source =
            format!("{IMPORTS}app = FastAPI()\n{CHILD}opaque(app)\n{write}\n{INCLUDE}\n{DIRECT}");
        assert_handoff(&[(FILE, &source)], Handoff::Blocked, write);
    }
}
