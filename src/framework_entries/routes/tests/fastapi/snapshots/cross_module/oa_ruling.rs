//! FastAPI cp2b O-A successor ruling, items 2 and 3 (DIAG-OA-2 H2; #1059 owner A'). Written
//! RED on 4cc1b62e3: the positive rows fail there, the controls pass there and after.
use super::*;

const INCLUDE_V1: &str = "app.include_router(router, prefix=\"/v1\")";
const SETUP: (&str, &str) = ("setup", "setup_order_unproven");

// ---- item 2: namespace qualification ----------------------------------------------------------

/// Entry under `backend/pkg/api/`, importing a module below the namespace directory
/// `backend/pkg/infra/obs/` (no initializer in `obs/` or `infra/`). The sibling initializer
/// `infra/postgres/__init__.py` makes `backend/pkg/infra` a package base, so the file is found with
/// the importer's base (`backend`) but qualified from the nearer base as `obs.audit`.
fn namespace_files<'a>(
    with_sibling_init: bool,
    app: &'a str,
    audit: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut files = vec![
        ("backend/pkg/__init__.py", ""),
        ("backend/pkg/api/__init__.py", ""),
        ("backend/pkg/api/main.py", app),
        ("backend/pkg/infra/obs/audit.py", audit),
    ];
    if with_sibling_init {
        files.push(("backend/pkg/infra/postgres/__init__.py", ""));
    }
    files
}

const NS_IMPORT: &str = "from pkg.infra.obs.audit import router\n";

/// Census: Yuxi, 42 mounts (36 at module level), DIAG-OA-2 H2: the file is found with the
/// importer's base but qualified as `obs.audit`, so the replay is refused for a name mismatch.
/// RED today: the qualified name, the copy and the absence of a stop.
#[test]
fn namespace_directory_below_a_sibling_initializer_is_qualified_from_the_base() {
    let app = format!("{HDR}{NS_IMPORT}{APP_NEW}{INCLUDE_V1}\n");
    let files = namespace_files(true, &app, CHILD);
    let parsed_files = parsed(&files);
    let bindings = index_python_view(&parsed_files, true);
    assert_eq!(
        bindings
            .qualified_module(&parsed_files["backend/pkg/infra/obs/audit.py"])
            .as_deref(),
        Some("pkg.infra.obs.audit"),
        "qualified name of the namespace module"
    );
    let entry = "backend/pkg/api/main.py";
    let child = "backend/pkg/infra/obs/audit.py";
    let snap = run_snapshots(&files);
    assert_eq!(snap.stops.len(), 0, "no stop: {:?}", snap.stops);
    assert_eq!(snap.rejections.len(), 0, "no rejection");
    let line = line_of(&files, entry, INCLUDE_V1);
    assert_copied(
        "namespace import",
        &files,
        &snap,
        (entry, INCLUDE_V1),
        (app_in(&files, entry), child_in(&files, child)),
        Prefix::Literal("/v1".into()),
        &[copy("/v1/x", child, GET_X, format!("{line}.0"))],
    );
}

/// The same with a router prefix of its own: the composed prefix is copied.
/// Census: Yuxi, 36 module-level mounts. RED today.
#[test]
fn namespace_module_include_copies_with_the_composed_prefix() {
    let audit = "from fastapi import APIRouter\nrouter = APIRouter(prefix=\"/c\")\n\
                 @router.get(\"/x\")\ndef x(): pass\n";
    let app = format!("{HDR}{NS_IMPORT}{APP_NEW}{INCLUDE_V1}\n");
    let files = namespace_files(true, &app, audit);
    let entry = "backend/pkg/api/main.py";
    let child = "backend/pkg/infra/obs/audit.py";
    let snap = run_snapshots(&files);
    let line = line_of(&files, entry, INCLUDE_V1);
    let router = owner_in(&files, child, "router", "APIRouter(prefix=\"/c\")", 0);
    assert_copied(
        "composed prefix",
        &files,
        &snap,
        (entry, INCLUDE_V1),
        (app_in(&files, entry), router),
        Prefix::Literal("/v1".into()),
        &[copy("/v1/c/x", child, GET_X, format!("{line}.0"))],
    );
    assert_eq!(
        paths(&snap, &app_in(&files, entry)),
        strs(&["/v1/c/x"]),
        "the app's ordered sequence"
    );
}

/// Control (GREEN today and after): the same layout without the sibling initializer.
#[test]
fn namespace_control_without_the_sibling_initializer() {
    let app = format!("{HDR}{NS_IMPORT}{APP_NEW}{INCLUDE_V1}\n");
    let files = namespace_files(false, &app, CHILD);
    let entry = "backend/pkg/api/main.py";
    let child = "backend/pkg/infra/obs/audit.py";
    let snap = run_snapshots(&files);
    let line = line_of(&files, entry, INCLUDE_V1);
    assert_copied(
        "no sibling initializer",
        &files,
        &snap,
        (entry, INCLUDE_V1),
        (app_in(&files, entry), child_in(&files, child)),
        Prefix::Literal("/v1".into()),
        &[copy("/v1/x", child, GET_X, format!("{line}.0"))],
    );
}

/// Control (GREEN today and after): a second owner of the qualified name keeps the refusal. A
/// repository-root `pkg/infra/obs/audit.py` competes with the based file for `pkg.infra.obs.audit`.
#[test]
fn namespace_competing_owner_of_the_qualified_name_keeps_the_refusal() {
    let app = format!("{HDR}{NS_IMPORT}{APP_NEW}{INCLUDE_V1}\n");
    let mut files = namespace_files(true, &app, CHILD);
    files.push(("pkg/infra/obs/audit.py", CHILD));
    let entry = "backend/pkg/api/main.py";
    let snap = run_snapshots(&files);
    let mount = mount_of(&snap, &files, entry, INCLUDE_V1);
    assert_eq!(mount_copies(&snap, mount).len(), 0, "no copy");
    assert!(!mount.reasons.is_empty(), "refused: {:?}", mount.reasons);
    assert_eq!(snap.copies().len(), 0, "no copy anywhere");
}

// ---- item 3: seed separation ------------------------------------------------------------------

/// The child lives in a third module (a same-file child already copies without an entry); the
/// middle module mounts it on a router at module level.
const LEAF: &str = CHILD;
const NESTED: &str =
    "from fastapi import APIRouter\nfrom leaf import router\nparent = APIRouter()\n\
                      parent.include_router(router, prefix=\"/c\")\n";
const NESTED_MOUNT: &str = "parent.include_router(router, prefix=\"/c\")";
const APP_MOUNT: &str = "app.include_router(nested.parent, prefix=\"/v1\")";

fn escaped_entry(escape: &str) -> String {
    format!("{HDR}import nested\n{APP_NEW}{escape}\n{APP_MOUNT}\n")
}

fn seed_sources<'a>(main: &'a str) -> [(&'a str, &'a str); 3] {
    [("leaf.py", LEAF), ("nested.py", NESTED), ("main.py", main)]
}

/// Census: 4 apps x 80 mounts have an escaped application parent (RVG 6, workbuddy 24, tick 43,
/// FileCodeBox 7); full-stack: 4 router-to-router mounts (22 copied slots) become resolvable.
/// A module-level application allocation makes the module body run as an entry, escaped or not.
/// RED today: the router-to-router mount in `nested.py` is `setup_order_unproven`.
#[test]
fn escaped_module_app_still_seeds_router_to_router_mounts() {
    for escape in ["client = TestClient(app)", "uvicorn.run(app)"] {
        let main = escaped_entry(escape);
        let sources = seed_sources(&main);
        let snap = run_snapshots(&sources);
        let line = line_of(&sources, "nested.py", NESTED_MOUNT);
        assert_copied(
            escape,
            &sources,
            &snap,
            ("nested.py", NESTED_MOUNT),
            (
                owner_in(&sources, "nested.py", "parent", "APIRouter()", 0),
                child_in(&sources, "leaf.py"),
            ),
            Prefix::Literal("/c".into()),
            &[copy("/c/x", "leaf.py", GET_X, format!("{line}.0"))],
        );
        // The mount onto the escaped application itself stays refused and copies nothing.
        let on_app = mount_of(&snap, &sources, "main.py", APP_MOUNT);
        assert_eq!(
            mount_copies(&snap, on_app).len(),
            0,
            "{escape}: app mount copies nothing"
        );
        assert!(
            on_app.reasons.iter().any(|(_, w)| w == "receiver_unproven"),
            "{escape}: the app mount keeps ReceiverUnproven: {:?}",
            on_app.reasons
        );
        // No application sequence is claimed for the escaped app.
        let app_id = app_in(&sources, "main.py");
        assert_eq!(
            paths(&snap, &app_id),
            Vec::<String>::new(),
            "{escape}: no app sequence"
        );
        assert!(
            !snap.sequences.contains_key(&app_id),
            "{escape}: the app's sequence is not exposed"
        );
    }
}

/// Control (ii), GREEN today and after: the application is built in a function, so no
/// module-level allocation seeds an entry; the mount stays setup-order unproven.
#[test]
fn no_module_level_app_keeps_the_entry_requirement() {
    let main = format!(
        "{HDR}import nested\ndef create():\n    app = FastAPI()\n    client = TestClient(app)\n    \
         app.include_router(nested.parent, prefix=\"/v1\")\n    return app\n"
    );
    let sources = seed_sources(&main);
    let snap = run_snapshots(&sources);
    assert_refused(
        "factory app",
        &sources,
        &snap,
        ("nested.py", NESTED_MOUNT),
        Some(child_in(&sources, "leaf.py")),
        &[SETUP],
    );
    assert_eq!(snap.copies().len(), 0, "nothing resolves");
}

/// Control (iii), GREEN today and after: an application that is not escaped behaves as before:
/// the nested mount and the mount onto the app both copy.
#[test]
fn unescaped_module_app_behaves_as_before() {
    let main = escaped_entry("");
    let sources = seed_sources(&main);
    let snap = run_snapshots(&sources);
    let line = line_of(&sources, "nested.py", NESTED_MOUNT);
    let parent = owner_in(&sources, "nested.py", "parent", "APIRouter()", 0);
    assert_copied(
        "nested mount",
        &sources,
        &snap,
        ("nested.py", NESTED_MOUNT),
        (parent.clone(), child_in(&sources, "leaf.py")),
        Prefix::Literal("/c".into()),
        &[copy("/c/x", "leaf.py", GET_X, format!("{line}.0"))],
    );
    let l2 = line_of(&sources, "main.py", APP_MOUNT);
    assert_copied(
        "app mount",
        &sources,
        &snap,
        ("main.py", APP_MOUNT),
        (app_in(&sources, "main.py"), parent),
        Prefix::Literal("/v1".into()),
        &[copy(
            "/v1/c/x",
            "leaf.py",
            GET_X,
            format!("{line}.0->{l2}.0"),
        )],
    );
}
