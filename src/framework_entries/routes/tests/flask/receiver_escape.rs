//! Lane 12 option A' (DESIGN 12.9), Flask rows: a receiver's escape withholds that object's OWN
//! registrations and nothing else.
//!
//! Row names: `f1..f8` are NEW expectations (the child's or sibling's own registrations are
//! proved even though a parent, a holder or an unrelated owner escaped); they are RED on the
//! pre-A' product because the receiver is graded `receiver_unproven` through the parent-to-child
//! taint walk, the blanket child escape at an opaque mount or the component-wide route-API belt.
//! `c1..c4` are CONTROLS that must stay refused or unchanged before and after A'.
//!
//! Every NEW row first proves its own clean baseline (the same fixture without the escaping
//! use is proved), so a RED row can only come from the escape under test.
use super::*;
use crate::framework_entries::routes::python::flask::FlaskMount;

fn listing(sources: &[(&str, &str)]) -> RouteTable {
    routes(
        &parsed(sources),
        &CallGraph::empty(),
        &ManifestSnapshot::default(),
        None,
    )
    .unwrap()
}

/// The registration of `file` whose written path is `literal`.
#[track_caller]
fn row<'t>(table: &'t RouteTable, file: &str, literal: &str) -> &'t Route {
    let found: Vec<_> = table
        .routes()
        .iter()
        .filter(|row| {
            row.site.file == file
                && row
                    .declaration
                    .as_ref()
                    .and_then(|d| d.path.literal.as_deref())
                    == Some(literal)
        })
        .collect();
    let [row] = found.as_slice() else {
        panic!(
            "expected exactly one registration {literal} in {file}, got {} of {} rows",
            found.len(),
            table.routes().len()
        );
    };
    row
}

fn callbacks_resolved(row: &Route) -> bool {
    !row.callbacks.is_empty()
        && row
            .callbacks
            .iter()
            .all(|c| matches!(c.status, CallbackStatus::Resolved { .. }))
}

/// A proved Blueprint (or app) receiver with a resolved callback.
#[track_caller]
fn assert_proved(row: &Route, file: &str, binding: &str, why: &str) {
    assert!(
        matches!(&row.receiver, Receiver::Router { identity, .. }
            if identity.file == file && identity.binding == binding),
        "{why}: expected a proved {binding} from {file}, got {:?} (reason {:?})",
        row.receiver,
        row.reason
    );
    assert_ne!(row.candidate, Some(true), "{why}");
    assert_eq!(row.reason, None, "{why}");
    assert!(callbacks_resolved(row), "{why}: {:?}", row.callbacks);
}

#[track_caller]
fn assert_unproven(row: &Route, why: &str) {
    assert_eq!(
        row.receiver,
        Receiver::Unproven {
            reason: Reason::ReceiverUnproven
        },
        "{why}"
    );
    assert_eq!(row.candidate, Some(true), "{why}");
    assert!(row.paths.is_empty(), "{why}");
}

const VIEWS: &str =
    "from flask import Blueprint\nbp = Blueprint('bp', __name__)\n@bp.route('/x')\ndef f(): pass\n";

/// Factory whose app receives `before` ahead of the mount and `after` behind it.
fn factory(before: &str, after: &str) -> String {
    format!(
        "from flask import Flask\nfrom ext import Ext, serve\nfrom views import bp\ndef create_app():\n    app = Flask(__name__)\n{before}    app.register_blueprint(bp)\n{after}    return app\n"
    )
}

/// Run `setup` (an escaping use of the app, or a non-escaping control) and require the child's own
/// registration proved, after checking the clean baseline of the same fixture.
#[track_caller]
fn child_proved_with(before: &str, after: &str, why: &str) {
    let clean = listing(&[("app.py", &factory("", "")), ("views.py", VIEWS)]);
    assert_proved(row(&clean, "views.py", "/x"), "views.py", "bp", "baseline");
    let table = listing(&[("app.py", &factory(before, after)), ("views.py", VIEWS)]);
    assert_proved(row(&table, "views.py", "/x"), "views.py", "bp", why);
}

// ---- F1 ---------------------------------------------------------------------------------------

/// F1 (Flask): a blueprint mounted on an app that is handed to an extension, `Ext(app)`, with the
/// app built in a factory. The child's own registration is proved.
#[test]
fn f1_flask_extension_call_on_the_factory_app() {
    child_proved_with("    Ext(app)\n", "", "Ext(app) before the mount");
}

/// F1 (Flask): the same with `ext.init_app(app)`.
#[test]
fn f1_flask_extension_init_app_on_the_factory_app() {
    child_proved_with(
        "    ext = Ext()\n    ext.init_app(app)\n",
        "",
        "ext.init_app(app) before the mount",
    );
}

/// F1 (Flask): the handoff behind the mount (the escape is flow-insensitive).
#[test]
fn f1_flask_extension_handoff_after_the_mount() {
    child_proved_with("", "    Ext(app)\n", "Ext(app) after the mount");
}

/// F1 (Flask): blueprint declared in the factory's own file, extension on a module-level app.
#[test]
fn f1_flask_same_file_blueprint_on_an_app_handed_to_an_extension() {
    let source = |handoff: &str| {
        format!(
            "from flask import Flask, Blueprint\nfrom ext import Ext\napp = Flask(__name__)\nbp = Blueprint('bp', __name__)\n@bp.route('/x')\ndef f(): pass\n{handoff}app.register_blueprint(bp)\n"
        )
    };
    let clean = listing(&[("app.py", &source(""))]);
    assert_proved(row(&clean, "app.py", "/x"), "app.py", "bp", "baseline");
    let table = listing(&[("app.py", &source("Ext(app)\n"))]);
    assert_proved(row(&table, "app.py", "/x"), "app.py", "bp", "same-file bp");
}

// ---- F2 ---------------------------------------------------------------------------------------

/// F2 (Flask): the app handed to a test client built from the app, `Client(app)`.
#[test]
fn f2_flask_test_client_wrapper_on_the_factory_app() {
    child_proved_with(
        "    client = Client(app)\n",
        "",
        "werkzeug Client(app) before the mount",
    );
}

/// F2 (Flask): the app handed to a server launcher, `serve(app)` / `run_simple(.., app)`.
#[test]
fn f2_flask_server_launcher_on_the_factory_app() {
    child_proved_with("    serve(app)\n", "", "serve(app)");
    child_proved_with(
        "    run_simple('0.0.0.0', 5000, app)\n",
        "",
        "run_simple(.., app)",
    );
}

/// F2 (Flask) CONTROL-LIKE: `app.test_client()` and `app.run()` use the app only as a method
/// receiver, which is not an escape under either rule set: GREEN today and after.
#[test]
fn f2_flask_method_calls_on_the_app_are_not_an_escape() {
    child_proved_with("    client = app.test_client()\n", "", "app.test_client()");
    child_proved_with("", "    app.run()\n", "app.run()");
}

// ---- F3 ---------------------------------------------------------------------------------------

/// F3 (Flask): the app handed to an in-repo helper `setup(app)` (empty body, then a body that
/// only reads the app). Today even a no-effect local callee is an ordinary escape.
#[test]
fn f3_flask_in_repo_helper_receives_the_app() {
    for helper in [
        "def setup(app): pass\n",
        "def setup(app):\n    app.config['X'] = 1\n",
    ] {
        let app = "from flask import Flask\nfrom helpers import setup\nfrom views import bp\ndef create_app():\n    app = Flask(__name__)\n    setup(app)\n    app.register_blueprint(bp)\n    return app\n";
        let table = listing(&[("app.py", app), ("helpers.py", helper), ("views.py", VIEWS)]);
        assert_proved(
            row(&table, "views.py", "/x"),
            "views.py",
            "bp",
            "setup(app)",
        );
    }
}

// ---- F4 ---------------------------------------------------------------------------------------

/// F4 (Flask): the child is the argument of `P.register_blueprint(child)` and `P` is a formal
/// parameter (an unproved parent). The child's own registrations are proved.
#[test]
fn f4_flask_mount_on_a_formal_parameter() {
    let alone = listing(&[("views.py", VIEWS)]);
    assert_proved(row(&alone, "views.py", "/x"), "views.py", "bp", "baseline");
    let imported =
        "from views import bp\ndef register(parent):\n    parent.register_blueprint(bp)\n";
    let table = listing(&[("reg.py", imported), ("views.py", VIEWS)]);
    assert_proved(row(&table, "views.py", "/x"), "views.py", "bp", "imported");
    let local = format!("{VIEWS}def register(parent):\n    parent.register_blueprint(bp)\n");
    let table = listing(&[("views.py", &local)]);
    assert_proved(row(&table, "views.py", "/x"), "views.py", "bp", "local");
}

/// F4 (Flask): `P` is `self.x`.
#[test]
fn f4_flask_mount_on_a_self_attribute() {
    let setup = "from views import bp\nclass Setup:\n    def __init__(self, app):\n        self.app = app\n    def go(self):\n        self.app.register_blueprint(bp)\n";
    let table = listing(&[("setup.py", setup), ("views.py", VIEWS)]);
    assert_proved(row(&table, "views.py", "/x"), "views.py", "bp", "self.app");
}

// ---- F5 ---------------------------------------------------------------------------------------

/// F5 (Flask): an attribute store on the app (`holder.app = app`) with a blueprint mounted on it:
/// the blueprint's registrations are proved (the app's own stay refused, see C1).
#[test]
fn f5_flask_attribute_store_of_the_app() {
    let source = |store: &str| {
        format!(
            "from flask import Flask\nfrom reg import holder\nfrom views import bp\napp = Flask(__name__)\n{store}app.register_blueprint(bp)\n"
        )
    };
    let clean = listing(&[("app.py", &source("")), ("views.py", VIEWS)]);
    assert_proved(row(&clean, "views.py", "/x"), "views.py", "bp", "baseline");
    let table = listing(&[
        ("app.py", &source("holder.app = app\n")),
        ("views.py", VIEWS),
    ]);
    assert_proved(
        row(&table, "views.py", "/x"),
        "views.py",
        "bp",
        "holder.app = app",
    );
}

// ---- F6 ---------------------------------------------------------------------------------------

/// F6 (Flask): a belt-only store, `x.get = replacement`, on an unrelated unresolved object in an
/// import-connected file. The certified blueprint and app registrations elsewhere stay proved.
#[test]
fn f6_flask_route_api_store_on_an_unresolved_owner_in_the_component() {
    let app = "from flask import Flask\nfrom views import bp\napp = Flask(__name__)\napp.register_blueprint(bp)\n@app.route('/y')\ndef g(): pass\n";
    let other = |body: &str| format!("from thing import x\nfrom views import f\n{body}");
    let clean = listing(&[
        ("app.py", app),
        ("views.py", VIEWS),
        ("other.py", &other("pass\n")),
    ]);
    assert_proved(
        row(&clean, "views.py", "/x"),
        "views.py",
        "bp",
        "baseline bp",
    );
    assert_proved(row(&clean, "app.py", "/y"), "app.py", "app", "baseline app");
    for store in [
        "x.get = f\n",
        "x.register_blueprint = f\n",
        "setattr(x, 'route', f)\n",
    ] {
        let table = listing(&[
            ("app.py", app),
            ("views.py", VIEWS),
            ("other.py", &other(store)),
        ]);
        assert_proved(row(&table, "views.py", "/x"), "views.py", "bp", store);
        assert_proved(row(&table, "app.py", "/y"), "app.py", "app", store);
    }
}

// ---- F7 ---------------------------------------------------------------------------------------

/// F7 (Flask), parent-to-child: a refused parent with a child mounted on it, and a grandchild
/// mounted on the child. Each receiver is graded at its own reads: the child's and the
/// grandchild's registrations are proved while the parent's stay refused.
#[test]
fn f7_flask_refused_parent_does_not_taint_its_mounted_children() {
    let source = "from flask import Blueprint\nfrom ext import Ext\nouter = Blueprint('outer', __name__)\nmid = Blueprint('mid', __name__)\nleaf = Blueprint('leaf', __name__)\nExt(outer)\nouter.register_blueprint(mid)\nmid.register_blueprint(leaf)\n@outer.route('/o')\ndef o(): pass\n@mid.route('/m')\ndef m(): pass\n@leaf.route('/l')\ndef l(): pass\n";
    let clean = listing(&[("bps.py", &source.replace("Ext(outer)\n", ""))]);
    assert_proved(row(&clean, "bps.py", "/m"), "bps.py", "mid", "baseline");
    let table = listing(&[("bps.py", source)]);
    assert_unproven(row(&table, "bps.py", "/o"), "the escaped parent itself");
    assert_proved(row(&table, "bps.py", "/m"), "bps.py", "mid", "child");
    assert_proved(row(&table, "bps.py", "/l"), "bps.py", "leaf", "grandchild");
}

// ---- F8 ---------------------------------------------------------------------------------------

const ESCAPED_APP: &str = "from flask import Flask\nfrom pkg.owner import bp\nfrom ext import Ext\ndef make():\n    app = Flask(__name__)\n    Ext(app)\n    app.register_blueprint(bp, url_prefix='/api')\n    return app\n";
const OWNER: &str =
    "from flask import Blueprint\nbp = Blueprint('bp', __name__)\n@bp.route('/x')\ndef f(): pass\n";

/// F8 (Flask), public listing: the mount-by-position rule on an unproven parent. The child's own
/// row is proved, but the mount supplies no installed path and no installation site, so the row
/// stays at its written leaf path with `paths = []` and no `install_site`.
#[test]
fn f8_flask_mount_by_position_gives_the_child_no_prefix_or_application() {
    // Baseline: an uninstalled proved Blueprint has no installed path and no installation site.
    let alone = listing(&[("pkg/__init__.py", ""), ("pkg/owner.py", OWNER)]);
    let bare = row(&alone, "pkg/owner.py", "/x");
    assert_proved(bare, "pkg/owner.py", "bp", "baseline");
    assert!(bare.paths.is_empty() && bare.install_site.is_none());
    let table = listing(&[
        ("app.py", ESCAPED_APP),
        ("pkg/__init__.py", ""),
        ("pkg/owner.py", OWNER),
    ]);
    let child = row(&table, "pkg/owner.py", "/x");
    assert_proved(child, "pkg/owner.py", "bp", "child of an escaped parent");
    assert_eq!(
        child.declaration.as_ref().unwrap().path.literal.as_deref(),
        Some("/x"),
        "the leaf path stays as written, without the mount's /api"
    );
    assert!(
        child.paths.is_empty(),
        "no installed path: {:?}",
        child.paths
    );
    assert_eq!(child.install_site, None, "no installation site");
}

/// F8 (Flask), the same through a formal parameter parent (`init_app(app)`).
#[test]
fn f8_flask_formal_parent_mount_gives_the_child_no_prefix_or_application() {
    let app = "from pkg.owner import bp\ndef init_app(app):\n    app.register_blueprint(bp, url_prefix='/api')\n";
    let table = listing(&[
        ("app.py", app),
        ("pkg/__init__.py", ""),
        ("pkg/owner.py", OWNER),
    ]);
    let child = row(&table, "pkg/owner.py", "/x");
    assert_proved(child, "pkg/owner.py", "bp", "child of a formal parent");
    assert!(child.paths.is_empty(), "{:?}", child.paths);
    assert_eq!(child.install_site, None);
}

fn mount_of<R>(
    files: &BTreeMap<String, ParsedFile>,
    entry: &str,
    context: &SetupContext<'_>,
    inspect: impl FnOnce(&FlaskMount<'_>) -> R,
) -> R {
    let bindings = index_python(files);
    let events = flask_facts(&bindings, entry, context);
    let [FlaskEvent::Mount(mount)] = events.as_slice() else {
        panic!("expected one Mount event, got {} events", events.len());
    };
    inspect(mount)
}

/// F8 (Flask), private mount outcome of the escaped factory: the parent stays `receiver_unproven`,
/// the certified child identifies `pkg/owner.py:bp` (no `mount_child_unproven`), and the written
/// prefix is kept as written (`/api`, never an effective or completed one).
#[test]
fn f8_flask_private_mount_outcome_identifies_the_child_without_a_parent() {
    let files = parsed(&[
        ("app.py", ESCAPED_APP),
        ("pkg/__init__.py", ""),
        ("pkg/owner.py", OWNER),
    ]);
    let file = &files["app.py"];
    let context = SetupContext {
        factory: Some(PythonMember {
            file,
            node: file.tree.root_node().named_child(3).unwrap(),
        }),
        frames: vec![Invocation::Entry {
            entry: "app:make()".into(),
        }],
    };
    mount_of(&files, "app.py", &context, |mount| {
        assert_eq!(
            mount.parent,
            Receiver::Unproven {
                reason: Reason::ReceiverUnproven
            }
        );
        assert!(
            matches!(&mount.child, Receiver::Router { identity, .. }
                if identity.file == "pkg/owner.py" && identity.binding == "bp"),
            "child: {:?}",
            mount.child
        );
        assert_eq!(
            mount.prefix,
            MountPrefix::Literal {
                value: "/api".into()
            }
        );
    });
}

/// F8 (Flask), omitted prefix: the written slot is `MountPrefix::Absent` and the child is
/// identified, the parent stays unproven.
#[test]
fn f8_flask_private_mount_with_an_omitted_prefix_is_absent() {
    let files = parsed(&[
        ("app.py", &ESCAPED_APP.replace(", url_prefix='/api'", "")),
        ("pkg/__init__.py", ""),
        ("pkg/owner.py", OWNER),
    ]);
    let file = &files["app.py"];
    let context = SetupContext {
        factory: Some(PythonMember {
            file,
            node: file.tree.root_node().named_child(3).unwrap(),
        }),
        frames: vec![Invocation::Entry {
            entry: "app:make()".into(),
        }],
    };
    mount_of(&files, "app.py", &context, |mount| {
        assert!(matches!(mount.parent, Receiver::Unproven { .. }));
        assert!(
            matches!(&mount.child, Receiver::Router { identity, .. }
                if identity.file == "pkg/owner.py"),
            "child: {:?}",
            mount.child
        );
        assert_eq!(mount.prefix, MountPrefix::Absent);
    });
}

// ---- controls -----------------------------------------------------------------------------------

/// C1 (Flask) CONTROL: registrations made directly on the object that escaped stay
/// `receiver_unproven`, whether the handoff precedes or follows them.
#[test]
fn c1_flask_direct_registrations_on_the_escaped_app_stay_unproven() {
    for source in [
        "from flask import Flask\nfrom ext import Ext\napp = Flask(__name__)\nExt(app)\n@app.route('/y')\ndef g(): pass\n",
        "from flask import Flask\nfrom ext import Ext\napp = Flask(__name__)\n@app.route('/y')\ndef g(): pass\nExt(app)\n",
        "from flask import Flask\nfrom reg import holder\napp = Flask(__name__)\nholder.app = app\n@app.route('/y')\ndef g(): pass\n",
    ] {
        let table = listing(&[("app.py", source)]);
        assert_unproven(row(&table, "app.py", "/y"), source);
    }
}

/// C1 (Flask) CONTROL, factory form at the private fact level.
#[test]
fn c1_flask_factory_app_registration_after_a_handoff_stays_unproven() {
    let source = "from flask import Flask\nfrom ext import Ext\ndef make():\n    app = Flask(__name__)\n    Ext(app)\n    @app.route('/y')\n    def g(): pass\n    return app\n";
    let files = parsed(&[("app.py", source)]);
    let file = &files["app.py"];
    let context = SetupContext {
        factory: Some(PythonMember {
            file,
            node: file.tree.root_node().named_child(2).unwrap(),
        }),
        frames: vec![Invocation::Entry {
            entry: "app:make()".into(),
        }],
    };
    let events = flask_facts(&index_python(&files), "app.py", &context);
    let [FlaskEvent::Rule(rule)] = events.as_slice() else {
        panic!("expected one rule");
    };
    assert_eq!(
        rule.route.receiver,
        Receiver::Unproven {
            reason: Reason::ReceiverUnproven
        }
    );
}

/// C2 (Flask) CONTROL: a route-API attribute assigned on the receiver itself refuses that
/// receiver: `bp.get = f`, a literal `setattr(bp, 'route', f)`, `app.add_url_rule = f`.
#[test]
fn c2_flask_route_api_assigned_on_the_receiver_itself_refuses_it() {
    let bp = |write: &str| format!("{VIEWS}def replacement(): pass\n{write}");
    for write in [
        "bp.get = replacement\n",
        "setattr(bp, 'route', replacement)\n",
    ] {
        let source = bp(write);
        let table = listing(&[("views.py", &source)]);
        assert_unproven(row(&table, "views.py", "/x"), write);
    }
    let app = "from flask import Flask\napp = Flask(__name__)\ndef replacement(): pass\napp.add_url_rule = replacement\n@app.route('/y')\ndef g(): pass\n";
    let table = listing(&[("app.py", app)]);
    assert_unproven(
        row(&table, "app.py", "/y"),
        "app.add_url_rule = replacement",
    );
}

/// C2 (Flask) CONTROL: a child handed directly to an explicitly replaced `register_blueprint`
/// stays refused (the replacement receives it), as does the parent.
#[test]
fn c2_flask_replaced_mount_member_hands_the_child_to_the_replacement() {
    let source = "from flask import Flask\nfrom views import bp\napp = Flask(__name__)\ndef custom(b): pass\napp.register_blueprint = custom\napp.register_blueprint(bp)\n";
    let table = listing(&[("app.py", source), ("views.py", VIEWS)]);
    assert_unproven(row(&table, "views.py", "/x"), "child of a replaced mount");
}

/// C4 (Flask) CONTROL: an object's escape changes no other object's grade. Two sibling
/// blueprints, one handed to a call, the other proved, with and without a shared parent.
#[test]
fn c4_flask_sibling_blueprints_are_graded_independently() {
    let source = "from flask import Blueprint\nfrom ext import Api\nescaped = Blueprint('escaped', __name__)\nkept = Blueprint('kept', __name__)\nApi(escaped)\n@escaped.route('/e')\ndef e(): pass\n@kept.route('/k')\ndef k(): pass\n";
    let table = listing(&[("bps.py", source)]);
    assert_unproven(row(&table, "bps.py", "/e"), "the escaped sibling");
    assert_proved(
        row(&table, "bps.py", "/k"),
        "bps.py",
        "kept",
        "the other sibling",
    );

    let mounted = format!(
        "from flask import Flask\napp = Flask(__name__)\n{source}app.register_blueprint(escaped)\napp.register_blueprint(kept)\n"
    );
    let table = listing(&[("bps.py", &mounted)]);
    assert_unproven(row(&table, "bps.py", "/e"), "escaped sibling, mounted");
    assert_proved(
        row(&table, "bps.py", "/k"),
        "bps.py",
        "kept",
        "kept sibling, mounted",
    );
}
