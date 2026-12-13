//! Fold 1 of S1b (lane 6 port, Refs #845): site ranks before the listing join, the frozen
//! receiver check as a positive certificate, and the declared refusals where the reader cannot
//! represent what the script admits. Every expectation is the frozen oracle's row set for the same
//! source (GATE all-on); where the reader is stricter the test says so and pins that no later site
//! is ranked first. A row is `(method, line, order)`.
use super::module::ModuleCensus;
use super::receiver::{receiver, Allocation};
use super::registration::Admission;
use super::registration_tests::produce;
use super::template::Verdict;
use super::Registration;
use crate::ast::ParsedFile;
use crate::languages::Language;

const FA: &str = "from fastapi import APIRouter\n";
const H: &str = "def f(q: str):\n    return q\n";

fn rows(registrations: &[Registration]) -> Vec<(&str, usize, usize)> {
    registrations
        .iter()
        .map(|r| (r.method.as_str(), r.line, r.order))
        .collect()
}

fn one(source: &str) -> Vec<Registration> {
    produce(&[("x.py", source.as_bytes())])
}

fn src(parts: &[&str]) -> String {
    parts.concat()
}

// ---- D1: a site keeps its script rank whether or not the listing admits it

/// The script ranks `/first` 0 and `/second` 1; the listing cannot prove `a` (it escapes into a
/// helper call), so `/first` has no row and `/second` keeps rank 1: a consumer selecting rank 0
/// finds nothing, as the script's selection of `/first` then fails admission.
#[test]
fn an_unproved_receiver_in_a_stack_keeps_its_rank() {
    let source = src(&[
        FA,
        "a = APIRouter()\nb = APIRouter()\ndef helper(router):\n    return router\nhelper(a)\n",
        "@a.get('/first')\n@b.get('/second')\n",
        H,
    ]);
    let produced = one(&source);
    assert_eq!(rows(&produced), [("get", 8, 1)]);
    assert_eq!(produced[0].admission, Admission::Admitted);
}

#[test]
fn an_unproved_receiver_of_an_install_keeps_its_rank() {
    let source = src(&[
        FA,
        "a = APIRouter()\nb = APIRouter()\ndef helper(router):\n    return router\nhelper(a)\n",
        H,
        "a.add_api_route('/first', f)\nb.add_api_route('/second', f)\n",
    ]);
    assert_eq!(rows(&one(&source)), [("add_api_route", 10, 1)]);
}

/// A parenthesized decorator is a script site the listing does not list.
#[test]
fn an_unlisted_first_decorator_keeps_its_rank() {
    let source = src(&[
        FA,
        "r = APIRouter()\n@(r.get('/first'))\n@r.get('/second')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), [("get", 4, 1)]);
}

// ---- D2: the frozen receiver check (`_hp_receiver`, GATE), RECEIVER-TABLE.md rows

fn app(tail: &str) -> String {
    src(&[
        "from fastapi import FastAPI\nfrom fastapi.routing import APIRoute\napp = FastAPI()\n",
        "@app.get('/x')\n",
        H,
        tail,
    ])
}

#[test]
fn a_receiver_table_mutation_refuses_the_receiver() {
    // R3 (`mod.changed(name)` through `_record_member_operation`).
    assert_eq!(rows(&one(&app("app.router.routes.reverse()\n"))), []);
    assert_eq!(rows(&one(&app(""))), [("get", 4, 0)]);
}

#[test]
fn a_receiver_member_write_refuses_the_receiver() {
    // R3 (`mod.changed(name)`, a member store below the receiver).
    assert_eq!(rows(&one(&app("app.router.route_class = APIRoute\n"))), []);
    let tags = src(&[FA, "r = APIRouter()\n@r.get('/x')\n", H, "r.tags = []\n"]);
    assert_eq!(rows(&one(&tags)), []);
}

#[test]
fn a_wildcard_import_refuses_the_receiver() {
    // R1 (`mod.binding`: a star import anywhere answers no binding).
    let source = src(&[
        FA,
        "from elsewhere import *\nr = APIRouter()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_nested_walrus_poisons_the_receiver_name() {
    // R1 (`mod.binding`: a walrus target anywhere is poison).
    let source = src(&[
        FA,
        "r = APIRouter()\n@r.get('/x')\n",
        H,
        "def g(v):\n    if (r := v):\n        return r\n",
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_rebound_receiver_refuses() {
    // R1 (more than one binding).
    let source = src(&[FA, "r = APIRouter()\n@r.get('/x')\n", H, "r = None\n"]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_local_constructor_alias_refuses() {
    // R4b (`single_import` of the callee root: `Ctor` is bound by an assignment).
    let source = src(&[FA, "Ctor = APIRouter\nr = Ctor()\n@r.get('/x')\n", H]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_constructor_shadow_under_a_marked_root_refuses() {
    // R4d (K1-R rule 4 of `external`): `p` is marked and holds `fastapi.py`.
    let app = src(&[FA, "r = APIRouter()\n@r.get('/x')\n", H]);
    let shadow = b"class APIRouter:\n    pass\n" as &[u8];
    let marked = produce(&[
        ("p/pyproject.toml", b"[project]\nname = 'p'\n"),
        ("p/fastapi.py", shadow),
        ("p/x.py", app.as_bytes()),
    ]);
    assert_eq!(rows(&marked), []);
    // `src` takes its parent's marker (rule 2).
    let src_root = produce(&[
        ("pyproject.toml", b"[project]\n"),
        ("src/fastapi.py", shadow),
        ("src/x.py", app.as_bytes()),
    ]);
    assert_eq!(rows(&src_root), []);
    // Unmarked, the sibling module is no shadow of the absolute import.
    let unmarked = produce(&[("p/fastapi.py", shadow), ("p/x.py", app.as_bytes())]);
    assert_eq!(rows(&unmarked), [("get", 3, 0)]);
}

#[test]
fn a_chained_allocation_refuses() {
    // R2 (`_hp_assignment`: two targets).
    let source = src(&[FA, "r = s = APIRouter()\n@r.get('/x')\n", H]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_conditional_allocation_refuses() {
    // R2 (the binding statement is an `if`).
    let source = src(&[FA, "if True:\n    r = APIRouter()\n@r.get('/x')\n", H]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn two_imports_of_the_constructor_refuse() {
    // R4b (`single_import`: two bindings, not all unaliased `import a`).
    let source = src(&[
        FA,
        "from fastapi.routing import APIRouter\nr = APIRouter()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_constructor_member_write_refuses() {
    // R4e (`mod.changed(path, terminal)`).
    let ctor = src(&[FA, "APIRouter.flag = 1\nr = APIRouter()\n@r.get('/x')\n", H]);
    assert_eq!(rows(&one(&ctor)), []);
    let module = src(&[
        "import fastapi\nfastapi.APIRouter = object\nr = fastapi.APIRouter()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&module)), []);
}

#[test]
fn a_subclass_or_a_re_export_is_no_constructor() {
    // R4b and R5: `R` is a class of the file; `m.APIRouter` is not in `_HP_CONSTRUCTORS`.
    let subclass = src(&[
        FA,
        "class R(APIRouter):\n    pass\nr = R()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&subclass)), []);
    let consumer = src(&[
        "from m import APIRouter\nr = APIRouter()\n@r.get('/x')\n",
        H,
    ]);
    let reexport = produce(&[("m.py", FA.as_bytes()), ("x.py", consumer.as_bytes())]);
    assert_eq!(rows(&reexport), []);
    let depends = src(&[
        "from fastapi import Depends\nr = Depends()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&depends)), []);
}

#[test]
fn a_constructor_from_a_call_refuses() {
    // R4a (`dotted(call.func)` is no Name or attribute chain).
    let source = src(&[
        "def mk():\n    from fastapi import APIRouter\n    return APIRouter\n",
        "r = mk()()\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn the_constructor_spellings_the_script_resolves_certify() {
    // R4c (`member`): an aliased module; R2: an annotated allocation (a from-import is in every
    // other fixture).
    for (source, line) in [
        (
            "import fastapi as fa\nr = fa.APIRouter()\n@r.get('/x')\n",
            3,
        ),
        (
            "from fastapi import APIRouter\nr: APIRouter = APIRouter()\n@r.get('/x')\n",
            3,
        ),
    ] {
        assert_eq!(
            rows(&one(&src(&[source, H]))),
            [("get", line, 0)],
            "{source}"
        );
    }
    // A dotted module, a from-imported submodule and a later `import a.b` beside `import a` (R4b:
    // the first binding is before the call) the script resolves and the listing does not prove:
    // the script's only site (rank 0) has no row (stricter).
    for source in [
        "import fastapi\nr = fastapi.APIRouter()\nimport fastapi.routing\n@r.get('/x')\n",
        "import fastapi.routing\nr = fastapi.routing.APIRouter()\n@r.get('/x')\n",
        "from fastapi import routing\nr = routing.APIRouter()\n@r.get('/x')\n",
    ] {
        assert_eq!(rows(&one(&src(&[source, H]))), [], "{source}");
        assert!(matches!(port(source), Verdict::Certified(_)), "{source}");
    }
}

/// The frozen check alone, for the receiver `r` of the site on the last line of `source`.
fn port(source: &str) -> Verdict<Allocation> {
    let site = source.trim_end().rfind('\n').unwrap() + 1;
    let file = ParsedFile::parse("x.py", &src(&[source, H]), Language::Python).unwrap();
    let census = ModuleCensus::build(&file).unwrap();
    receiver(&file, &census, "r", site)
}

#[test]
fn the_port_resolves_members_as_the_script_does() {
    let certified = |source: &str| matches!(port(source), Verdict::Certified(_));
    assert!(certified(
        "import fastapi.applications\nr = fastapi.applications.FastAPI()\n@r.get('/x')\n"
    ));
    assert!(certified(
        "import fastapi.routing as fr\nr = fr.APIRouter()\n@r.get('/x')\n"
    ));
    assert!(certified(
        "from fastapi import FastAPI as F\nr = F()\n@r.get('/x')\n"
    ));
    assert!(certified(
        "from fastapi import APIRouter\nr = (APIRouter())\n@r.get('/x')\n"
    ));
    // `import a.b` binds `a`; `a.c.T` reads module `a.c` whichever submodule was imported.
    assert!(certified(
        "import fastapi.x\nr = fastapi.routing.APIRouter()\n@r.get('/x')\n"
    ));
    // A relative or root-less from-import proves no member; an import after the constructor call
    // is no proof; a non-constructor member is refused; the value is no call, or the statement
    // has two targets.
    for source in [
        "from .fastapi import APIRouter\nr = APIRouter()\n@r.get('/x')\n",
        "from . import fastapi\nr = fastapi.APIRouter()\n@r.get('/x')\n",
        "r = APIRouter()\nfrom fastapi import APIRouter\n@r.get('/x')\n",
        "import fastapi\nr = fastapi.Request()\n@r.get('/x')\n",
        "import fastapi as fa\nr = fa()\n@r.get('/x')\n",
        "from fastapi import APIRouter\nr = APIRouter\n@r.get('/x')\n",
        "from fastapi import APIRouter\nr = s = APIRouter()\n@r.get('/x')\n",
    ] {
        assert_eq!(port(source), Verdict::Refused, "{source}");
    }
    // The binding must come before the site.
    let late = src(&[FA, "@r.get('/x')\n", H, "r = APIRouter()\n"]);
    let file = ParsedFile::parse("x.py", &late, Language::Python).unwrap();
    let census = ModuleCensus::build(&file).unwrap();
    assert_eq!(receiver(&file, &census, "r", 30), Verdict::Refused);
    // Prefix: a template not ending in `/`, else refused; undecodable is unknown.
    let prefix = |p: &str| {
        port(&format!(
            "from fastapi import APIRouter\nr = APIRouter(prefix={p})\n@r.get('/x')\n"
        ))
    };
    assert!(
        matches!(prefix("'/v/{org}'"), Verdict::Certified(a) if a.prefix == "/v/{org}" && a.literal)
    );
    assert!(matches!(prefix("'/v' + '/w'"), Verdict::Certified(a) if !a.literal));
    assert_eq!(prefix("'/v/'"), Verdict::Refused);
    assert_eq!(prefix("'/{a}{a}'"), Verdict::Refused);
    assert_eq!(prefix("'v'"), Verdict::Refused);
    assert_eq!(prefix("x"), Verdict::Refused);
    assert_eq!(prefix("'\\N{SOLIDUS}v'"), Verdict::Unknown);
    assert_eq!(prefix("'\\N{SOLIDUS}v' + 1"), Verdict::Refused);
    // Constructor arguments: no positional, no unpacking.
    for arguments in ["'/v'", "*a", "**k"] {
        let source =
            format!("from fastapi import APIRouter\nr = APIRouter({arguments})\n@r.get('/x')\n");
        assert_eq!(port(&source), Verdict::Refused, "{source}");
    }
}

// ---- D3: declared refusals (ruling R5). The reader cannot carry the value the script decodes,
// so the site is refused; the script's rank of every later site depends on the refused site's
// verdict (0 when the script refuses it, more when it admits it), so no later site of the handler
// gets a row: none is ranked first, and none carries a rank the script may not have.

#[test]
fn a_named_escape_in_a_path_ranks_no_later_site() {
    // The script registers `/x` (rank 0) and `/second` (rank 1).
    let above = src(&[
        FA,
        "r = APIRouter()\n@r.get('/\\N{LATIN SMALL LETTER X}')\n@r.get('/second')\n",
        H,
    ]);
    assert_eq!(rows(&one(&above)), []);
    let below = src(&[
        FA,
        "r = APIRouter()\n@r.get('/first')\n@r.get('/\\N{LATIN SMALL LETTER X}')\n",
        H,
    ]);
    assert_eq!(rows(&one(&below)), []);
    let installs = src(&[
        FA,
        "r = APIRouter()\n",
        H,
        "r.add_api_route('/\\N{LATIN SMALL LETTER X}', f)\nr.add_api_route('/second', f)\n",
    ]);
    assert_eq!(rows(&one(&installs)), []);
}

#[test]
fn a_lone_surrogate_in_a_path_ranks_no_later_site() {
    let source = src(&[
        FA,
        "r = APIRouter()\n@r.get('/\\ud800')\n@r.get('/second')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_named_escape_in_a_prefix_ranks_no_site() {
    // The script registers `/a/x` (rank 0).
    let source = src(&[
        FA,
        "r = APIRouter(prefix='\\N{SOLIDUS}a')\n@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn a_named_escape_in_a_method_list_ranks_no_later_site() {
    let source = src(&[
        FA,
        "r = APIRouter()\n@r.api_route('/a', methods=['\\N{LATIN CAPITAL LETTER G}ET'])\n",
        "@r.get('/b')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

/// Finding 4: the reader closes decorator aliases in any order and finds the member write the
/// script's walk order misses; the whole handler is refused, so no site of it has a row.
#[test]
fn a_decorator_alias_closure_refuses_the_whole_handler() {
    // The script registers `/x` (rank 0) and `/y` (rank 1).
    let source = src(&[
        FA,
        "r = APIRouter()\ndef mark(fn):\n    if True:\n        a = fn\n    b = a\n    b.tag = True\n",
        "    return fn\n@mark\n@r.get('/x')\n@r.get('/y')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

#[test]
fn an_unlistable_directory_may_hold_a_marker() {
    use std::os::unix::fs::PermissionsExt;
    let repo = tempfile::tempdir().unwrap();
    let hidden = repo.path().join("p");
    std::fs::create_dir(&hidden).unwrap();
    std::fs::write(hidden.join("q.txt"), "").unwrap();
    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
    let inventory = super::Inventory::load(repo.path()).unwrap();
    let (maybe, sure) = (
        inventory.maybe_on_disk("p/pyproject.toml"),
        inventory.on_disk("p/pyproject.toml"),
    );
    std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(maybe && !sure);
    assert!(!inventory.maybe_on_disk("absent/pyproject.toml"));
    assert!(inventory.maybe_on_disk("p/q.txt"));
}

// ---- Checker gaps of RECEIVER-TABLE.md (fold 1). Expectations: `oracle_cases_gaps.txt` (the
// frozen `_hp_registrations`, GATE all-on, over the same sources).

fn receiver_source(tail: &str) -> String {
    src(&[FA, "r = APIRouter()\n@r.get('/x')\n", H, tail])
}

/// `name = constructor(arguments)` and one site (no handler: `port` appends it, `with_h` too).
fn allocation(constructor: &str, name: &str, arguments: &str) -> String {
    format!("from fastapi import {constructor}\n{name} = {constructor}({arguments})\n@{name}.get('/x')\n")
}

fn with_h(source: &str) -> Vec<Registration> {
    one(&src(&[source, H]))
}

/// The frozen check alone for the receiver `name` of the first decorator of a whole source.
fn port_whole(source: &str, name: &str) -> Verdict<Allocation> {
    let site = source.find(&format!("\n@{name}.")).unwrap() + 2;
    let file = ParsedFile::parse("x.py", source, Language::Python).unwrap();
    let census = ModuleCensus::build(&file).unwrap();
    receiver(&file, &census, name, site)
}

#[test]
fn a_repeated_constructor_keyword_refuses() {
    // Row 16 (`_hp_bind_call`: `name in slots`; `ast.parse` admits the repeat, only the
    // compiler rejects it).
    let source = allocation("APIRouter", "r", "prefix='/a', prefix='/b'");
    assert_eq!(rows(&with_h(&source)), []);
    assert_eq!(port(&source), Verdict::Refused);
}

#[test]
fn an_in_repository_fastapi_refuses_every_receiver() {
    // Row 13 (`external`): the root resolves `fastapi` (a package; a module beside a package,
    // which the script's first probe answers None for and its second probe catches), or the file
    // is the library itself.
    let app = receiver_source("");
    let shadow = b"class APIRouter:\n    pass\n" as &[u8];
    let package = produce(&[("fastapi/__init__.py", shadow), ("x.py", app.as_bytes())]);
    assert_eq!(rows(&package), []);
    let both = produce(&[
        ("fastapi.py", shadow),
        ("fastapi/__init__.py", shadow),
        ("x.py", app.as_bytes()),
    ]);
    assert_eq!(rows(&both), []);
    assert_eq!(rows(&produce(&[("fastapi.py", app.as_bytes())])), []);
    let under = produce(&[("fastapi/x.py", app.as_bytes())]);
    assert_eq!(rows(&under), []);
    let under_package = produce(&[
        ("fastapi/__init__.py", b""),
        ("fastapi/x.py", app.as_bytes()),
    ]);
    assert_eq!(rows(&under_package), []);
}

#[test]
fn a_namespace_fastapi_directory_refuses_stricter_than_the_script() {
    // Row 13: the script's dict inventory answers None for both probes of a namespace portion and
    // registers `/x` (rank 0); the reader withholds a native root that is a directory without
    // `__init__.py` (`Withheld::NativeNamespace`), so the site has no row (stricter).
    let app = receiver_source("");
    let namespace = produce(&[
        ("fastapi/routing.py", b"class APIRouter:\n    pass\n"),
        ("x.py", app.as_bytes()),
    ]);
    assert_eq!(rows(&namespace), []);
    // The file gate is what refuses it: `fastapi` is withheld, not absent.
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join("fastapi")).unwrap();
    std::fs::write(repo.path().join("fastapi/routing.py"), "").unwrap();
    std::fs::write(repo.path().join("x.py"), &app).unwrap();
    let inventory = super::Inventory::load(repo.path()).unwrap();
    assert!(matches!(
        inventory.resolve("fastapi", 0, "x.py"),
        super::ModuleLookup::Unavailable(super::Withheld::NativeNamespace { .. })
    ));
}

#[test]
fn a_flask_constructor_never_certifies_a_fastapi_verb() {
    // Row 23 (`_hp_route`: `(method == 'route') != (library == 'flask')`).
    let source = src(&[
        "from flask import Flask\napp = Flask(__name__)\n@app.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
    assert_eq!(
        port("from flask import Flask\nr = Flask(__name__)\n@r.get('/x')\n"),
        Verdict::Refused
    );
}

#[test]
fn an_application_prefix_is_checked_as_a_router_prefix() {
    // Rows 18-19 for `FastAPI(..)`: the lenient bind admits `prefix` for an app too.
    for prefix in ["'/v/'", "None"] {
        let source = allocation("FastAPI", "app", &format!("prefix={prefix}"));
        assert_eq!(rows(&with_h(&source)), [], "{prefix}");
    }
    // The script registers `/x` (rank 0) under `FastAPI(prefix='/v')`.
    let control = allocation("FastAPI", "app", "prefix='/v'");
    assert_eq!(rows(&with_h(&control)), [("get", 3, 0)]);
    let unit = |prefix: &str| port(&allocation("FastAPI", "r", &format!("prefix={prefix}")));
    assert_eq!(unit("'/v/'"), Verdict::Refused);
    assert_eq!(unit("None"), Verdict::Refused);
    assert!(matches!(unit("'/v'"), Verdict::Certified(a) if a.prefix == "/v"));
}

#[test]
fn a_prefix_that_is_no_str_refuses() {
    // Row 18 (`_hp_string`: `_hp_constant(node, {str})`).
    for prefix in ["None", "b'/v'"] {
        let source = allocation("APIRouter", "r", &format!("prefix={prefix}"));
        assert_eq!(rows(&with_h(&source)), [], "{prefix}");
        assert_eq!(port(&source), Verdict::Refused, "{prefix}");
    }
}

#[test]
fn a_nested_constructor_import_refuses() {
    // Row 9 (`single_import`: an import inside a compound statement binds with no alias).
    for prelude in [
        "try:\n    from fastapi import APIRouter\nexcept ImportError:\n    raise\n",
        "if True:\n    from fastapi import APIRouter\n",
    ] {
        let source = src(&[prelude, "r = APIRouter()\n@r.get('/x')\n"]);
        assert_eq!(rows(&with_h(&source)), [], "{prelude}");
        assert_eq!(port(&source), Verdict::Refused, "{prelude}");
    }
}

#[test]
fn a_reflective_receiver_write_refuses() {
    // Row 7 (`_record_member_operation`): `setattr`/`delattr`/`object.__setattr__` on the
    // receiver or below it (a computed name writes the root), and a `__setattr__` call on it.
    for tail in [
        "setattr(app.router, 'route_class', APIRoute)\n",
        "name = 'x'\nsetattr(app, name, 1)\n",
        "object.__setattr__(app, 'x', 1)\n",
        "app.router.__setattr__('x', 1)\n",
    ] {
        assert_eq!(rows(&one(&app(tail))), [], "{tail}");
        assert_eq!(port_whole(&app(tail), "app"), Verdict::Refused, "{tail}");
    }
    assert!(matches!(port_whole(&app(""), "app"), Verdict::Certified(_)));
    let delattr = receiver_source("delattr(r, 'tags')\n");
    assert_eq!(rows(&one(&delattr)), []);
    assert_eq!(port_whole(&delattr, "r"), Verdict::Refused);
}

#[test]
fn a_poisoned_or_rebound_receiver_name_refuses() {
    // Row 2 (`global`/`nonlocal`/`del` anywhere poison the name) and row 3 (a module-level `for`
    // or `with` target is a second binding).
    for tail in [
        "def g():\n    global r\n    r = None\n",
        "def g():\n    r = 1\n    def h():\n        nonlocal r\n        r = 2\n",
        "def g():\n    del r\n",
        "for r in []:\n    pass\n",
        "with open('f') as r:\n    pass\n",
    ] {
        assert_eq!(rows(&one(&receiver_source(tail))), [], "{tail}");
        assert_eq!(
            port_whole(&receiver_source(tail), "r"),
            Verdict::Refused,
            "{tail}"
        );
    }
    // A loop target local to a function is no binding of the module name: `/x` (rank 0).
    let local = receiver_source("def g():\n    for r in []:\n        pass\n");
    assert_eq!(rows(&one(&local)), [("get", 3, 0)]);
    assert!(matches!(port_whole(&local, "r"), Verdict::Certified(_)));
}
