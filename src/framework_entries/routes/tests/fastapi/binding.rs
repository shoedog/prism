//! Constructor, import, spoof, shadow and competing-write binding of FastAPI receivers.
use super::*;

const GET_H: &str = "@app.get('/x')\ndef h(): pass\n";

fn app_get(prefix: &str) -> String {
    format!("{prefix}{GET_H}")
}

fn one_get(label: &str, files: &[(&str, &str)], want: Exp) {
    let got = run(files);
    assert_counts(label, &got, (1, 1, 1));
    check(label, files, &got, &[want]);
}

#[test]
fn constructors_and_nfkc() {
    let cases: [(&str, String, &str, &str, bool); 4] = [
        ("alias", app_get(A), "App()", "app", false),
        (
            "module",
            app_get("import fastapi\napp=fastapi.FastAPI()\n"),
            "fastapi.FastAPI()",
            "app",
            false,
        ),
        (
            "module alias",
            app_get("import fastapi as fa\napp=fa.FastAPI()\n"),
            "fa.FastAPI()",
            "app",
            false,
        ),
        (
            "nfkc router",
            app_get("from fastapi import APIRouter as R\n\u{ff41}\u{ff50}\u{ff50}=R()\n"),
            "R()",
            "app",
            true,
        ),
    ];
    for (label, source, ctor, binding, router) in &cases {
        let files = [("app.py", source.as_str())];
        let mut want = exp("app.py")
            .family("verb")
            .recv("app.py", *binding, *ctor)
            .path("'/x'", "/x")
            .m(&["GET"])
            .cb("app.py", "h", "@app.get('/x')", "h");
        if *router {
            want = want.router();
        }
        one_get(label, &files, want);
    }
}

#[test]
fn imported_receiver_and_endpoint() {
    let view = H;
    let decorated =
        |import: &str, receiver: &str| format!("{import}@{receiver}.get('/i')\ndef h(): pass\n");
    for (label, import, receiver) in [
        ("from import", "from owner import router\n", "router"),
        ("from import alias", "from owner import router as r\n", "r"),
        ("module alias chain", "import owner as m\n", "m.router"),
    ] {
        let app = decorated(import, receiver);
        let files = [
            ("owner.py", OWNER),
            ("view.py", view),
            ("app.py", app.as_str()),
        ];
        let got = run(&files);
        assert_counts(label, &got, (1, 1, 1));
        check(
            label,
            &files,
            &got,
            &[exp("app.py")
                .router()
                .family("verb")
                .recv("owner.py", "router", "R()")
                .path("'/i'", "/i")
                .m(&["GET"])
                .cb("app.py", "h", "@", "h")],
        );
    }
    let app = "from owner import router as r\nfrom view import h as f\nr.add_api_route(path='/i',endpoint=f,methods=('put','get','PUT'))\n";
    let files = [("owner.py", OWNER), ("view.py", view), ("app.py", app)];
    let got = run(&files);
    assert_counts("endpoint through import", &got, (1, 1, 1));
    check(
        "endpoint through import",
        &files,
        &got,
        &[exp("app.py")
            .router()
            .family("add_api_route")
            .recv("owner.py", "router", "R()")
            .path("'/i'", "/i")
            .mw(&["GET", "PUT"], "('put','get','PUT')")
            .cb("view.py", "h", "def h", "f")],
    );
}

#[test]
fn terminal_forward() {
    let app = "from pkg import r\n@r.get('/i')\ndef h(): pass\n";
    let files = [
        ("owner.py", OWNER),
        ("pkg/__init__.py", "from owner import router as r\n"),
        ("app.py", app),
    ];
    let got = run(&files);
    assert_counts("terminal forward", &got, (1, 0, 0));
    check(
        "terminal forward",
        &files,
        &got,
        &[exp("app.py")
            .family("verb")
            .unproven("terminal_reexport")
            .path("'/i'", "/i")
            .m(&["GET"])
            .cb_refused("h", "terminal_reexport")],
    );
}

#[test]
fn spoof_shadow_and_early_reads() {
    let fake = app_get("class FakeRouter: pass\napp=FakeRouter()\n");
    let spoof = app_get(A);
    let early_const = format!("app=App()\nfrom fastapi import FastAPI as App\n{GET_H}");
    let early_import = "@r.get('/x')\ndef h(): pass\nfrom owner import router as r\n";
    let shadows = [
        ("fastapi.py", "class FastAPI: pass\n"),
        ("fastapi/__init__.py", "class FastAPI: pass\n"),
        ("fastapi/sub.py", "class FastAPI: pass\n"),
    ];
    let mut variants: Vec<(String, Vec<(&str, &str)>)> = vec![
        ("fake class".into(), vec![("app.py", fake.as_str())]),
        (
            "early constructor".into(),
            vec![("app.py", early_const.as_str())],
        ),
        (
            "early import".into(),
            vec![("owner.py", OWNER), ("app.py", early_import)],
        ),
    ];
    for (path, text) in shadows {
        variants.push((
            format!("shadow {path}"),
            vec![("app.py", spoof.as_str()), (path, text)],
        ));
    }
    for (label, files) in &variants {
        let parsed = parsed(files);
        let got = collect(&parsed);
        assert_counts(label, &got, (0, 0, 0));
        assert!(got.facts.is_empty(), "{label}: no native attribution");
        let file = "app.py";
        let anchor = if label == "early import" {
            "@r.get"
        } else {
            "@app.get"
        };
        let source = files.iter().find(|f| f.0 == file).unwrap().1;
        assert!(
            !fastapi_yields_router(&parsed, file, anchor),
            "{label}: the read must not yield a native constructor or router"
        );
        assert!(
            !flask_yields_router(&parsed, file, source, anchor),
            "{label}: Flask view must not yield one either"
        );
    }
    // Proving companion: the same shape with the real constructor is attributed.
    let files = [("app.py", spoof.as_str())];
    let got = run(&files);
    assert_counts("control", &got, (1, 1, 1));
    assert!(fastapi_yields_router(&parsed(&files), "app.py", "@app.get"));
}

#[test]
fn competing_writes_and_member_replacement() {
    let rebound = format!("{}{GET_H}\u{ff41}\u{ff50}\u{ff50}=object()\n", A);
    let replaced = app_get(&format!("{A}app.get=other\n"));
    let imported = "from owner import router as r\nr.get=other\n@r.get('/x')\ndef h(): pass\n";
    let refused =
        |label: &str,
         files: &[(&str, &str)],
         router: bool,
         attributed: Option<(&'static str, &'static str, &'static str)>| {
            let got = run(files);
            assert_counts(label, &got, (1, 0, 0));
            let mut want = exp("app.py")
                .family("verb")
                .unproven("receiver_unproven")
                .path("'/x'", "/x")
                .m(&["GET"])
                .cb_refused("h", "receiver_unproven");
            if router {
                want = want.router();
            }
            if let Some((file, binding, ctor)) = attributed {
                want = want.attrib(file, binding, ctor);
            }
            check(label, files, &got, &[want]);
        };
    refused(
        "later rebinding",
        &[("app.py", &rebound)],
        false,
        Some(("app.py", "app", "App()")),
    );
    refused(
        "member replacement",
        &[("app.py", &replaced)],
        false,
        Some(("app.py", "app", "App()")),
    );
    refused(
        "imported member replacement",
        &[("owner.py", OWNER), ("app.py", imported)],
        true,
        Some(("owner.py", "router", "R()")),
    );
    // Clean pair: the same registration without the write is proved.
    one_get(
        "clean pair",
        &[("app.py", &app_get(A))],
        exp("app.py")
            .family("verb")
            .recv("app.py", "app", "App()")
            .path("'/x'", "/x")
            .m(&["GET"])
            .cb("app.py", "h", "@app.get('/x')", "h"),
    );
}

pub(super) fn mixed() -> String {
    format!(
        "{A}from flask import Flask\nfl=Flask(__name__)\n@fl.get('/flask')\ndef f(): pass\n\
         from owner import router as r\n@r.get('/held')\ndef h(): pass\nr=object()\n\
         @app.get('/fastapi')\ndef read(): pass\n"
    )
}

/// Control (passes on main and must keep passing): the Flask view of the mixed source is the
/// baseline the FastAPI view must leave untouched.
#[test]
fn flask_view_baseline_of_the_mixed_source() {
    let app = mixed();
    let files = [("owner.py", OWNER), ("app.py", app.as_str())];
    let parsed = parsed(&files);
    assert!(flask_yields_router(&parsed, "app.py", &app, "@fl.get"));
    assert!(!flask_yields_router(
        &parsed,
        "app.py",
        &app,
        "@app.get('/fastapi')"
    ));
    let before = flask_refusals(&parsed);
    let _ = collect(&parsed);
    assert_eq!(before, flask_refusals(&parsed), "Flask refusal multiset");
    let r_write = app.find("r=object()").unwrap();
    assert!(
        before
            .iter()
            .any(|(file, start, _, reason)| file == "app.py"
                && reason == "multi_write"
                && *start <= r_write + 2),
        "Flask multi_write at the shared r span: {before:?}"
    );
}

#[test]
fn views_keep_native_values_and_refusals_local() {
    let app = mixed();
    let files = [("owner.py", OWNER), ("app.py", app.as_str())];
    let parsed = parsed(&files);
    let first = collect(&parsed);
    assert_eq!(
        first.facts.len(),
        2,
        "one proved FastAPI row plus one FastAPI candidate for /held"
    );
    check(
        "mixed",
        &files,
        &first,
        &[
            exp("app.py")
                .family("verb")
                .unproven("imported_unproven")
                .attrib("owner.py", "router", "R()")
                .path("'/held'", "/held")
                .m(&["GET"])
                .cb_refused("h", "imported_unproven"),
            exp("app.py")
                .family("verb")
                .recv("app.py", "app", "App()")
                .path("'/fastapi'", "/fastapi")
                .m(&["GET"])
                .cb("app.py", "read", "@app.get('/fastapi')", "read"),
        ],
    );
    // Neither view captures the other's native values.
    assert!(fastapi_yields_router(
        &parsed,
        "app.py",
        "@app.get('/fastapi')"
    ));
    assert!(!fastapi_yields_router(&parsed, "app.py", "@fl.get"));
    // Running the FastAPI view first or second leaves Flask's refusal multiset unchanged.
    let before = flask_refusals(&parsed);
    let again = collect(&parsed);
    assert_eq!(before, flask_refusals(&parsed), "Flask refusal multiset");
    assert_eq!(
        first.refusals, again.refusals,
        "FastAPI refusals are stable"
    );
    // The shared `r` span: private FastAPI multi_write diagnostic beside Flask's.
    assert!(
        first
            .refusals
            .iter()
            .any(|r| r.kind == "import" && r.file == "app.py" && r.reason == "multi_write"),
        "FastAPI multi_write diagnostic at the shared r span: {:?}",
        first.refusals
    );
}
