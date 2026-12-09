//! The import spellings O-A admits (PLAN-OA "Forms"; YIELD 1a, non-test mounts: 62 imported-name
//! children, 216 module-attribute children, 2 initializer forwards, 274 direct cross-module).
//! All RED on main (a child in another module is `setup_order_unproven`, no copy).
use super::*;

fn entry(imports: &str, include: &str) -> String {
    format!("{HDR}{imports}{APP_NEW}{include}\n")
}

/// YIELD 1a: 62 imported-name children (`from x import router`).
#[test]
fn from_import_name() {
    let app = entry(
        "from owner import router\n",
        "app.include_router(router, prefix=\"/v1\")",
    );
    assert_one_copy(
        "from owner import router",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        "app.include_router(router, prefix=\"/v1\")",
        "owner.py",
    );
}

/// YIELD 1a: 62 imported-name children (the aliased spelling is not counted apart).
#[test]
fn from_import_name_as_alias() {
    let app = entry(
        "from owner import router as r\n",
        "app.include_router(r, prefix=\"/v1\")",
    );
    assert_one_copy(
        "from owner import router as r",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        "app.include_router(r, prefix=\"/v1\")",
        "owner.py",
    );
}

/// YIELD 1a: 216 module-attribute children (`import x as m` and `import x` are not counted apart).
#[test]
fn import_module_as_alias_attribute() {
    let app = entry(
        "import owner as m\n",
        "app.include_router(m.router, prefix=\"/v1\")",
    );
    assert_one_copy(
        "import owner as m; m.router",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        "app.include_router(m.router, prefix=\"/v1\")",
        "owner.py",
    );
}

/// YIELD 1a: 216 module-attribute children.
#[test]
fn import_module_attribute() {
    let app = entry(
        "import owner\n",
        "app.include_router(owner.router, prefix=\"/v1\")",
    );
    assert_one_copy(
        "import owner; owner.router",
        &[("owner.py", CHILD), ("app.py", &app)],
        "app.py",
        "app.include_router(owner.router, prefix=\"/v1\")",
        "owner.py",
    );
}

/// YIELD 1a: 216 module-attribute children (`from pkg import mod` is not counted apart).
#[test]
fn from_package_import_module() {
    for (spelling, read) in [
        ("from pkg import mod\n", "mod.router"),
        ("from pkg import mod as m\n", "m.router"),
    ] {
        let include = format!("app.include_router({read}, prefix=\"/v1\")");
        let app = entry(spelling, &include);
        assert_one_copy(
            spelling,
            &[
                ("pkg/__init__.py", ""),
                ("pkg/mod.py", CHILD),
                ("app.py", &app),
            ],
            "app.py",
            &include,
            "pkg/mod.py",
        );
    }
}

/// Dotted reads: PLAN-OA lists them among the scan items; YIELD does not count them apart from
/// the 216 module-attribute children.
#[test]
fn dotted_module_read() {
    let app = entry(
        "import pkg.mod\n",
        "app.include_router(pkg.mod.router, prefix=\"/v1\")",
    );
    assert_one_copy(
        "import pkg.mod; pkg.mod.router",
        &[
            ("pkg/__init__.py", ""),
            ("pkg/mod.py", CHILD),
            ("app.py", &app),
        ],
        "app.py",
        "app.include_router(pkg.mod.router, prefix=\"/v1\")",
        "pkg/mod.py",
    );
}

/// One observed initializer hop (`pkg/__init__.py` re-exports the child): YIELD 1a, 2 forwards
/// (`child-reexport`).
#[test]
fn initializer_forward_one_hop() {
    let app = entry(
        "from pkg import router\n",
        "app.include_router(router, prefix=\"/v1\")",
    );
    assert_one_copy(
        "initializer forward",
        &[
            ("pkg/__init__.py", "from .mod import router\n"),
            ("pkg/mod.py", CHILD),
            ("app.py", &app),
        ],
        "app.py",
        "app.include_router(router, prefix=\"/v1\")",
        "pkg/mod.py",
    );
}

/// Relative imports resolve from the executing package. Census: not counted apart in YIELD 1a;
/// the nested applications (`backend/`, `src/`, `packages/core/`) use package layouts.
#[test]
fn relative_imports_from_the_executing_package() {
    let cases: [(&str, &str, &str); 3] = [
        ("from .routes import router\n", "router", "pkg/main.py"),
        ("from . import routes\n", "routes.router", "pkg/main.py"),
        ("from ..routes import router\n", "router", "pkg/sub/main.py"),
    ];
    for (import, read, entry_file) in cases {
        let include = format!("app.include_router({read}, prefix=\"/v1\")");
        let app = entry(import, &include);
        let files = [
            ("pkg/__init__.py", ""),
            ("pkg/routes.py", CHILD),
            ("pkg/sub/__init__.py", ""),
            (entry_file, app.as_str()),
        ];
        assert_one_copy(import, &files, entry_file, &include, "pkg/routes.py");
    }
}

/// A package below the repository root proves its own base (`backend/`, `src/`): five nested
/// applications per PLAN-OA #1059. The import `app.routes` is absolute from the base.
#[test]
fn package_below_the_repository_root_proves_the_base() {
    for base in ["backend", "src"] {
        let app = entry(
            "from app.routes import router\n",
            "app.include_router(router, prefix=\"/v1\")",
        );
        let init = format!("{base}/app/__init__.py");
        let routes = format!("{base}/app/routes.py");
        let main = format!("{base}/app/main.py");
        let files = [
            (init.as_str(), ""),
            (routes.as_str(), CHILD),
            (main.as_str(), app.as_str()),
        ];
        assert_one_copy(
            base,
            &files,
            &main,
            "app.include_router(router, prefix=\"/v1\")",
            &routes,
        );
    }
}

/// Several routes copy in child order, each with its own ordinal, origin and chain; the app's
/// own registrations keep their positions around the copies.
#[test]
fn copies_keep_child_order_and_surround_the_apps_own_slots() {
    let child = "from fastapi import APIRouter\nrouter = APIRouter()\n\
                 @router.get(\"/a\")\ndef a(): pass\n@router.post(\"/b\")\ndef b(): pass\n\
                 @router.get(\"/c\")\ndef c(): pass\n";
    let app = format!(
        "{HDR}{APP_NEW}@app.get(\"/own\")\ndef own(): pass\nfrom owner import router\n\
         app.include_router(router, prefix=\"/v1\")\n@app.get(\"/tail\")\ndef tail(): pass\n"
    );
    let sources = [("owner.py", child), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    let include = "app.include_router(router, prefix=\"/v1\")";
    let line = line_of(&sources, "app.py", include);
    assert_copied(
        "three routes",
        &sources,
        &snap,
        ("app.py", include),
        (app_in(&sources, "app.py"), child_in(&sources, "owner.py")),
        Prefix::Literal("/v1".into()),
        &[
            copy(
                "/v1/a",
                "owner.py",
                "@router.get(\"/a\")",
                format!("{line}.0"),
            ),
            copy(
                "/v1/b",
                "owner.py",
                "@router.post(\"/b\")",
                format!("{line}.1"),
            ),
            copy(
                "/v1/c",
                "owner.py",
                "@router.get(\"/c\")",
                format!("{line}.2"),
            ),
        ],
    );
    assert_eq!(
        paths(&snap, &app_in(&sources, "app.py")),
        strs(&["/own", "/v1/a", "/v1/b", "/v1/c", "/tail"]),
        "the app's ordered sequence"
    );
}

/// Composed prefix: parent constructor prefix + include prefix + the child's stored path (its own
/// constructor prefix + route path), through two levels. YIELD 1a: depth d2 in 3 applications.
#[test]
fn prefix_composes_parent_include_and_stored_child_path() {
    let child = "from fastapi import APIRouter\nrouter = APIRouter(prefix=\"/c\")\n\
                 @router.get(\"/x\")\ndef x(): pass\n";
    let app = format!(
        "{HDR}{APP_NEW}from owner import router\nparent = APIRouter(prefix=\"/p\")\n\
         parent.include_router(router, prefix=\"/i\")\n\
         app.include_router(parent, prefix=\"/a\")\n"
    );
    let sources = [("owner.py", child), ("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    let parent = owner_in(&sources, "app.py", "parent", "APIRouter(prefix=\"/p\")", 0);
    let router = owner_in(
        &sources,
        "owner.py",
        "router",
        "APIRouter(prefix=\"/c\")",
        0,
    );
    let (inner, outer) = (
        "parent.include_router(router, prefix=\"/i\")",
        "app.include_router(parent, prefix=\"/a\")",
    );
    let (l1, l2) = (
        line_of(&sources, "app.py", inner),
        line_of(&sources, "app.py", outer),
    );
    assert_copied(
        "inner",
        &sources,
        &snap,
        ("app.py", inner),
        (parent.clone(), router),
        Prefix::Literal("/i".into()),
        &[copy("/p/i/c/x", "owner.py", GET_X, format!("{l1}.0"))],
    );
    assert_copied(
        "outer",
        &sources,
        &snap,
        ("app.py", outer),
        (app_in(&sources, "app.py"), parent),
        Prefix::Literal("/a".into()),
        &[copy(
            "/a/p/i/c/x",
            "owner.py",
            GET_X,
            format!("{l1}.0->{l2}.0"),
        )],
    );
}

/// Self-check of the assertion helpers (GREEN-ON-MAIN): the same shapes as the rows above, but
/// with the child allocated in the SAME file, which main already copies. A wrong expectation in
/// `assert_copied` (version length, chain, position, composed prefix) fails here, not only RED.
#[test]
fn helper_self_check_same_file_equivalents() {
    let app = format!(
        "{HDR}{APP_NEW}parent = APIRouter(prefix=\"/p\")\nrouter = APIRouter(prefix=\"/c\")\n\
         @app.get(\"/own\")\ndef own(): pass\n\
         @router.get(\"/x\")\ndef x(): pass\n@router.post(\"/y\")\ndef y(): pass\n\
         parent.include_router(router, prefix=\"/i\")\napp.include_router(parent, prefix=\"/a\")\n\
         @app.get(\"/tail\")\ndef tail(): pass\n"
    );
    let sources = [("app.py", app.as_str())];
    let snap = run_snapshots(&sources);
    let parent = owner_in(&sources, "app.py", "parent", "APIRouter(prefix=\"/p\")", 0);
    let router = owner_in(&sources, "app.py", "router", "APIRouter(prefix=\"/c\")", 0);
    let (inner, outer) = (
        "parent.include_router(router, prefix=\"/i\")",
        "app.include_router(parent, prefix=\"/a\")",
    );
    let (l1, l2) = (
        line_of(&sources, "app.py", inner),
        line_of(&sources, "app.py", outer),
    );
    assert_copied(
        "inner",
        &sources,
        &snap,
        ("app.py", inner),
        (parent.clone(), router),
        Prefix::Literal("/i".into()),
        &[
            copy(
                "/p/i/c/x",
                "app.py",
                "@router.get(\"/x\")",
                format!("{l1}.0"),
            ),
            copy(
                "/p/i/c/y",
                "app.py",
                "@router.post(\"/y\")",
                format!("{l1}.1"),
            ),
        ],
    );
    assert_copied(
        "outer",
        &sources,
        &snap,
        ("app.py", outer),
        (app_in(&sources, "app.py"), parent),
        Prefix::Literal("/a".into()),
        &[
            copy(
                "/a/p/i/c/x",
                "app.py",
                "@router.get(\"/x\")",
                format!("{l1}.0->{l2}.0"),
            ),
            copy(
                "/a/p/i/c/y",
                "app.py",
                "@router.post(\"/y\")",
                format!("{l1}.1->{l2}.1"),
            ),
        ],
    );
    assert_eq!(
        paths(&snap, &app_in(&sources, "app.py")),
        strs(&["/own", "/a/p/i/c/x", "/a/p/i/c/y", "/tail"]),
    );
}
