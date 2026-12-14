use super::constructor_rules::{
    app_id, full, incomplete, query, record, row, row_result, site, suffix, CHILD, IMPORTS, INCLUDE,
};
use serde_json::json;

#[test]
fn lifespan_checks_grouped_registrations_and_route_class_writes_at_the_value_span() {
    for (body, certified) in [
        ("observe((arg).state.value)", true),
        ("(registry.get('/hook'))(handler)", false),
        ("registry.router.route_class = CustomRoute", false),
        ("[item for item in arg]", false),
    ] {
        let source = format!(
            "{IMPORTS}def life(arg):\n    {body}\napp = FastAPI(lifespan=life)\n{CHILD}{INCLUDE}\n"
        );
        let table = query(&[("app.py", &source)], None).unwrap();
        let app = app_id("app.py", &source, "app");
        let expected = (!certified).then(|| {
            json!([record(
                &app,
                site("app.py", &source, "=life)", "life"),
                "uncertified_lifespan",
            )])
        });
        assert_eq!(incomplete(&table), expected, "{body}");
        assert_eq!(
            row_result(row(&table, "/x")),
            json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]]),
            "{body}"
        );
    }
}

#[test]
fn only_a_direct_application_slot_on_a_single_binding_chain_is_exempt() {
    for (rebind, arg, certified) in [
        ("", "app", true),
        ("launcher = replacement\n", "app", false),
        ("", "app for _ in ()", false),
    ] {
        let source = format!("{IMPORTS}from uvicorn import run\nlauncher = run\nlaunch = launcher\n{rebind}app = FastAPI()\n{CHILD}launch({arg})\n{INCLUDE}\n");
        let table = query(&[("app.py", &source)], None).unwrap();
        let app = app_id("app.py", &source, "app");
        let expected = (!certified).then(|| {
            json!([record(
                &app,
                site("app.py", &source, "launch(app", "app"),
                "escaped_application",
            )])
        });
        assert_eq!(incomplete(&table), expected, "{rebind}{arg}");
        assert_eq!(
            row_result(row(&table, "/x")),
            json!([null, null, [full(&app, "/api/child/x"), suffix("/child/x")]]),
            "{rebind}{arg}"
        );
    }
}

#[test]
fn an_empty_router_lifespan_follows_only_includes_after_it_was_merged() {
    let source = format!("{IMPORTS}early = FastAPI()\nlate = FastAPI()\nparent = APIRouter()\nleaf = APIRouter(lifespan=missing)\nearly.include_router(parent)\nparent.include_router(leaf)\nlate.include_router(parent)\n");
    let table = query(&[("app.py", &source)], None).unwrap();
    assert_eq!(table.routes(), []);
    assert_eq!(table.mounts().len(), 3);
    assert_eq!(
        incomplete(&table),
        Some(json!([record(
            &app_id("app.py", &source, "late"),
            site("app.py", &source, "lifespan=missing", "missing"),
            "uncertified_lifespan"
        )]))
    );
    assert!(table.summary().diagnostics.is_empty());
}
