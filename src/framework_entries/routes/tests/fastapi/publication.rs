//! FastAPI 3c-lite publication projection tests (private; RED on the stub seam).
//!
//! `project` / `project_loaded` return, per staged origin, exactly what the 3c-lite listing will
//! publish: receiver grade, disposition, the four application-wide triggers per affected
//! application identity, the final candidate flag and reason, and retained or withheld
//! exposures (`shadowed: null`, `binding_blocked: "any"`). Nothing calls it from `routes()`.
//!
//! Reading choices where the contract is ambiguous (also listed in the commit report):
//! * an origin with an exposure through, or a registration on, an affected application is a
//!   candidate even when another application still holds a retained exposure for it;
//! * `reason` is the final route reason (`unsupported_registration` for a trigger, a slashless
//!   install or an invalid docs URL; the receiver's refusal for an unproved receiver) and
//!   `ordinary_reason` only the receiver-based one;
//! * an orphan (router-only) exposure is `root: None`, `Suffix { reason: no_known_mount }`;
//! * a refused include publishes a `Mount` record at its site and a diagnostic with the
//!   staged mount reason (`setup_order_unproven`, `expansion_truncated`);
//! * `Counts::exclusive` is keyed by the trigger-bit mask, 0 meaning ordinary-only candidates.
use super::super::super::python::fastapi::publication::*;
use super::snapshots::{collect_snapshots, collect_snapshots_limited};
use super::*;
use crate::repo_loader::{load_repo, SkipReason};

const HD: &str = "from fastapi import APIRouter, FastAPI\n";
const NEW: &str = "FastAPI(docs_url=None, redoc_url=None, openapi_url=None)";
const CTOR: &str = "FastAPI(docs_url";
const NO_MAX: usize = usize::MAX;

fn publish_limited(sources: &[(&str, &str)], limit: usize) -> Publication {
    let files = parsed(sources);
    let bindings = index_python_view(&files, true);
    project("repo", &bindings, limit)
}

fn publish(sources: &[(&str, &str)]) -> Publication {
    publish_limited(sources, NO_MAX)
}

fn app_n(sources: &[(&str, &str)], file: &str, binding: &str, nth: usize) -> RouterId {
    router_id(sources, (file, binding, (CTOR, nth)))
}

fn router_n(sources: &[(&str, &str)], file: &str, binding: &str, nth: usize) -> RouterId {
    router_id(sources, (file, binding, ("APIRouter(", nth)))
}

fn site_text(sources: &[(&str, &str)], file: &str, text: &str) -> Site {
    let start = byte_of(sources, file, (text, 0));
    Site {
        file: file.into(),
        start_byte: start,
        end_byte: start + text.len(),
        line: line_at(sources, file, start),
    }
}

/// The record of the origin that starts at the first occurrence of `text` (the `@` of a
/// decorator or the first byte of a registration call).
fn rec<'p>(
    p: &'p Publication,
    sources: &[(&str, &str)],
    file: &str,
    text: &str,
) -> &'p OriginRecord {
    let start = byte_of(sources, file, (text, 0));
    p.origins
        .iter()
        .find(|(origin, _)| origin.file == file && origin.start_byte == start)
        .unwrap_or_else(|| {
            panic!(
                "no origin at {file}:{start} ({text:?}); origins: {:?}",
                p.origins
                    .keys()
                    .map(|o| (&o.file, o.start_byte))
                    .collect::<Vec<_>>()
            )
        })
        .1
}

fn rooted_full(list: &[PathEvidence]) -> Vec<(&RouterId, &str)> {
    let mut found: Vec<_> = list
        .iter()
        .filter_map(
            |evidence| match (&evidence.exposure.root, &evidence.exposure.status) {
                (Some(root), ExposureStatus::Full { value }) => Some((root, value.as_str())),
                _ => None,
            },
        )
        .collect();
    found.sort();
    found
}

fn owned_by<'a>(list: &'a [PathEvidence], owner: &RouterId) -> Vec<&'a PathEvidence> {
    list.iter()
        .filter(|evidence| &evidence.owner == owner)
        .collect()
}

fn assert_dispatch_unknown(label: &str, evidence: &PathEvidence) {
    assert_eq!(
        evidence.exposure.shadowed,
        Some(None),
        "{label}: shadowed is an explicit null"
    );
    assert_eq!(
        evidence.exposure.binding_blocked,
        Some(MethodSet::ANY),
        "{label}: binding_blocked is any"
    );
}

fn assert_quiet(label: &str, record: &OriginRecord) {
    assert!(!record.candidate, "{label}: not a candidate");
    assert_eq!(record.reason, None, "{label}: no reason");
    assert!(record.triggers.is_empty(), "{label}: no trigger evidence");
}

// ---- the four application-wide triggers -------------------------------------------------------

struct TriggerCase {
    kind: Trigger,
    source: String,
    /// The text whose line is the evidence site.
    evidence: &'static str,
    /// Whether the staged replay gave the affected app slots to withhold.
    withheld: bool,
    /// Whether the trigger is a refused write into the application, so that the direct
    /// registration after it (`/b`) takes the `setup_order_unproven` stop and has no slot
    /// (the merged fold of #1064, which moved this pin).
    stops_after: bool,
}

/// An application `app` with `/a` before and `/b` after the trigger, an untouched `other`
/// application with `/o`, and lookalikes that must not trigger anything.
fn trigger_source(imports: &str, prelude: &str, trigger: &str, lookalike: &str) -> String {
    format!(
        "{HD}{imports}class Registry:\n    routes = []\n    router = None\n    def include_router(self, r): pass\n\
         def ep(request): pass\n{prelude}\
         @app.get(\"/a\")\ndef a(): pass\n{trigger}\n@app.get(\"/b\")\ndef b(): pass\n\
         other = {NEW}\n@other.get(\"/o\")\ndef o(): pass\n\
         registry = Registry()\nregistry.router = Registry()\n{lookalike}"
    )
}

fn trigger_cases() -> Vec<TriggerCase> {
    let app = format!("app = {NEW}\n");
    vec![
        TriggerCase {
            kind: Trigger::UnresolvedMount,
            evidence: "app.include_router(mystery)",
            source: trigger_source(
                "from mystery import child as mystery\n",
                &app,
                "app.include_router(mystery)",
                "registry.include_router(mystery)\n",
            ),
            withheld: true,
            stops_after: true,
        },
        TriggerCase {
            kind: Trigger::RouteObject,
            evidence: "StarRoute(\"/x\", ep)",
            source: trigger_source(
                "from starlette.routing import Route as StarRoute\n",
                "app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None, routes=[StarRoute(\"/x\", ep)])\n",
                "",
                "decoy = StarRoute(\"/z\", ep)\nunused = [StarRoute(\"/y\", ep)]\n",
            ),
            withheld: false,
            stops_after: false,
        },
        TriggerCase {
            kind: Trigger::RouteClass,
            evidence: "app.router.route_class = object",
            source: trigger_source(
                "",
                &app,
                "app.router.route_class = object",
                "registry.router.route_class = object\n",
            ),
            withheld: true,
            stops_after: false,
        },
        TriggerCase {
            kind: Trigger::RouteListWrite,
            evidence: "app.router.routes.append(object())",
            source: trigger_source(
                "",
                &app,
                "app.router.routes.append(object())",
                "registry.routes.append(object())\nregistry.router.routes.append(object())\n",
            ),
            withheld: true,
            stops_after: true,
        },
    ]
}

fn check_trigger(case: &TriggerCase) {
    let label = format!("{:?}", case.kind);
    let sources = [("app.py", case.source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let other = app_n(&sources, "app.py", "other", 1);
    let evidence = &p.application_triggers.get(&app).unwrap_or_else(|| {
        panic!(
            "{label}: no application evidence: {:?}",
            p.application_triggers
        )
    });
    assert_eq!(
        evidence.len(),
        1,
        "{label}: one evidence site: {evidence:?}"
    );
    assert_eq!(evidence[0].kind, case.kind, "{label}: typed bit");
    assert_eq!(evidence[0].site.file, "app.py");
    assert_eq!(
        evidence[0].site.line,
        line_at(
            &sources,
            "app.py",
            byte_of(&sources, "app.py", (case.evidence, 0))
        ),
        "{label}: evidence site line"
    );
    assert!(
        p.application_triggers
            .get(&other)
            .is_none_or(|e| e.is_empty()),
        "{label}: the unrelated application and the lookalikes carry no evidence: {:?}",
        p.application_triggers
    );
    for text in ["@app.get(\"/a\")", "@app.get(\"/b\")"] {
        let record = rec(&p, &sources, "app.py", text);
        let at = format!("{label} {text}");
        assert!(matches!(&record.receiver, Receiver::Router { identity, .. } if *identity == app));
        assert!(record.candidate, "{at}: application-specific candidate");
        assert_eq!(record.reason, Some(Reason::UnsupportedRegistration), "{at}");
        assert_eq!(record.ordinary_reason, None, "{at}: the receiver is proved");
        assert_eq!(
            record.triggers,
            BTreeMap::from([(app.clone(), (*evidence).clone())]),
            "{at}: trigger evidence keyed by the affected application"
        );
        assert!(
            owned_by(&record.retained, &app).is_empty(),
            "{at}: no exposure through the affected application survives: {:?}",
            record.retained
        );
        let has_slot = !(case.stops_after && text.contains("/b"));
        if case.withheld && has_slot {
            let withheld = owned_by(&record.withheld, &app);
            assert_eq!(withheld.len(), 1, "{at}: the app exposure is withheld");
            assert_eq!(
                withheld[0].withheld_reason,
                Some(Reason::UnsupportedRegistration)
            );
        } else if !has_slot {
            assert!(
                owned_by(&record.withheld, &app).is_empty(),
                "{at}: stopped by setup_order_unproven, no slot to withhold"
            );
        }
    }
    let record = rec(&p, &sources, "app.py", "@other.get(\"/o\")");
    assert_quiet(&format!("{label} other"), record);
    assert_eq!(
        rooted_full(&record.retained),
        [(&other, "/o")],
        "{label}: other keeps its path"
    );
    assert!(record.withheld.is_empty());
    assert_dispatch_unknown(&label, &record.retained[0]);
    let withheld = match (case.withheld, case.stops_after) {
        (false, _) => 0,
        (true, false) => 2,
        (true, true) => 1,
    };
    assert_eq!(
        (
            p.counts.public,
            p.counts.proven,
            p.counts.unproven,
            p.counts.candidates
        ),
        (3, 3, 0, 2),
        "{label}: three public origins, two candidates"
    );
    assert_eq!(
        p.counts.by_trigger,
        BTreeMap::from([(case.kind, 2)]),
        "{label}"
    );
    assert_eq!(
        p.counts.exclusive,
        BTreeMap::from([(case.kind.bit(), 2)]),
        "{label}"
    );
    assert_eq!(
        p.counts.rooted_full, 1,
        "{label}: only other's origin has a rooted full"
    );
    assert_eq!(
        (p.counts.retained_exposures, p.counts.withheld_exposures),
        (1, withheld),
        "{label}: exposure totals"
    );
}

#[test]
fn unresolved_mount_trigger() {
    check_trigger(&trigger_cases().remove(0));
}

#[test]
fn route_object_trigger() {
    check_trigger(&trigger_cases().remove(1));
}

#[test]
fn route_class_trigger() {
    check_trigger(&trigger_cases().remove(2));
}

#[test]
fn route_list_write_trigger() {
    let case = trigger_cases().remove(3);
    check_trigger(&case);
    // Evidence is kept per application even with zero affected origins (Yuxi `main.py:117`:
    // a route-list write on an application with no slots).
    let source = format!(
        "{HD}app = {NEW}\napp.routes.append(object())\nrouter = APIRouter()\n\
         empty = {NEW}\nempty.router.routes.extend([])\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let empty = app_n(&sources, "app.py", "empty", 1);
    assert!(p.origins.is_empty(), "no registration at all");
    for (owner, text) in [
        (&app, "app.routes.append(object())"),
        (&empty, "empty.router.routes.extend([])"),
    ] {
        let found = p
            .application_triggers
            .get(owner)
            .unwrap_or_else(|| panic!("no evidence for {owner:?}: {:?}", p.application_triggers));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, Trigger::RouteListWrite);
        assert_eq!(found[0].site.file, "app.py");
        assert_eq!(
            found[0].site.line,
            site_text(&sources, "app.py", text).line,
            "{text}"
        );
    }
}

#[test]
fn yuxi_guarded_route_list_write() {
    let source = r#"from fastapi import APIRouter, FastAPI
from yuxi.config import knowledge_enabled

def lifespan(app): pass
router = APIRouter()
@router.get("/before")
def before(): pass

def dormant_setup():
    @router.get("/dormant")
    def dormant(): pass

app = FastAPI(
    lifespan=lifespan,
    openapi_tags=[{"name": "agents-public-v1", "description": "Public API"}],
)
app.include_router(router, prefix="/api")
if knowledge_enabled():
    from yuxi.api.routers.public_v1.knowledge_mcp import create_knowledge_mcp

    app.state.knowledge_mcp = create_knowledge_mcp()
    app.router.routes.append(app.state.knowledge_mcp.route)

@router.get("/after")
def after(): pass
"#;
    let file = "main.py";
    let sources = [(file, source)];
    let p = publish(&sources);
    let app = router_id(&sources, (file, "app", ("FastAPI(", 0)));
    let expected = TriggerEvidence {
        kind: Trigger::RouteListWrite,
        site: site_text(
            &sources,
            file,
            "app.router.routes.append(app.state.knowledge_mcp.route)",
        ),
    };
    let evidence = p.application_triggers.get(&app).unwrap();
    assert!(evidence.contains(&expected));
    let before = rec(&p, &sources, file, "@router.get(\"/before\")");
    assert_eq!(before.triggers.get(&app), Some(evidence));
    assert_eq!(before.reason, Some(Reason::UnsupportedRegistration));
    assert!(rooted_full(&before.retained).is_empty());
    assert_eq!(rooted_full(&before.withheld), [(&app, "/api/before")]);
    assert_quiet(
        "registered after the include",
        rec(&p, &sources, file, "@router.get(\"/after\")"),
    );
    assert_quiet(
        "dormant helper",
        rec(&p, &sources, file, "@router.get(\"/dormant\")"),
    );
}

#[test]
fn module_guarded_route_list_mutators_keep_their_sites() {
    let source = format!(
        "{HD}app = {NEW}\nother = {NEW}\n\
         class Handlers:\n    routes = []\n\
         handlers = Handlers()\n\
         if enabled():\n    app.routes.append(entry.route)\n    handlers.routes.append(entry.route)\n\
         try:\n    app.router.routes.extend(entries.routes)\n\
         except LookupError:\n    app.router.routes.insert(0, entry.route)\n\
         other.state.routes.append(entry.route)\n"
    );
    let file = "main.py";
    let sources = [(file, source.as_str())];
    let p = publish(&sources);
    let evidence = [
        "app.routes.append(entry.route)",
        "app.router.routes.extend(entries.routes)",
        "app.router.routes.insert(0, entry.route)",
    ]
    .map(|text| TriggerEvidence {
        kind: Trigger::RouteListWrite,
        site: site_text(&sources, file, text),
    });
    assert_eq!(
        p.application_triggers,
        BTreeMap::from([(app_n(&sources, file, "app", 0), evidence.to_vec())])
    );
}

#[test]
fn mounted_constructor_route_class_flags_only_its_application() {
    let leaf = r#"from fastapi import APIRouter
from fastapi.routing import APIRoute

class WebToolRoute(APIRoute): pass
web_tools = APIRouter(prefix="/tools", route_class=WebToolRoute)
@web_tools.get("/search")
def search(): pass

unused = APIRouter(route_class=WebToolRoute)
"#;
    let group = "from fastapi import APIRouter\nfrom leaf import web_tools\n\
                 router = APIRouter()\nrouter.include_router(web_tools)\n";
    let main = format!(
        "{HD}from group import router\n\
         app = {NEW}\n@app.get('/own')\ndef own(): pass\napp.include_router(router, prefix='/api')\n\
         other = {NEW}\n@other.get('/ok')\ndef ok(): pass\n"
    );
    let file = "main.py";
    let sources = [
        (file, main.as_str()),
        ("group.py", group),
        ("leaf.py", leaf),
    ];
    let p = publish(&sources);
    let app = app_n(&sources, file, "app", 0);
    let other = app_n(&sources, file, "other", 1);
    let expected = TriggerEvidence {
        kind: Trigger::RouteClass,
        site: site_text(&sources, "leaf.py", "route_class=WebToolRoute"),
    };
    let evidence = p.application_triggers.get(&app).unwrap();
    assert_eq!(
        evidence
            .iter()
            .filter(|event| event.kind == Trigger::RouteClass)
            .collect::<Vec<_>>(),
        [&expected]
    );
    for (file, text) in [(file, "@app.get('/own')"), ("leaf.py", "@web_tools.get")] {
        let row = rec(&p, &sources, file, text);
        assert_eq!(row.triggers.get(&app), Some(evidence));
        assert_eq!(row.reason, Some(Reason::UnsupportedRegistration));
        assert!(rooted_full(&row.retained).is_empty());
    }
    let own = rec(&p, &sources, file, "@app.get('/own')");
    assert_eq!(rooted_full(&own.withheld), [(&app, "/own")]);
    let unaffected = rec(&p, &sources, file, "@other.get");
    assert_quiet("other", unaffected);
    assert_eq!(rooted_full(&unaffected.retained), [(&other, "/ok")]);
}

#[test]
fn four_triggers_overlap_count_once() {
    let source = format!(
        "{HD}from mystery import child as mystery\nfrom starlette.routing import Route as StarRoute\n\
         def ep(request): pass\n\
         app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None, routes=[StarRoute(\"/x\", ep)])\n\
         @app.get(\"/a\")\ndef a(): pass\n\
         app.include_router(mystery)\napp.router.route_class = object\n\
         app.router.routes.append(object())\n\
         def register(router):\n    @router.get(\"/f\")\n    def f(): pass\n\
         other = {NEW}\n@other.get(\"/o\")\ndef o(): pass\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let record = rec(&p, &sources, "app.py", "@app.get(\"/a\")");
    assert!(record.candidate);
    assert_eq!(record.reason, Some(Reason::UnsupportedRegistration));
    let kinds: Vec<_> = record.triggers[&app].iter().map(|e| e.kind).collect();
    let mut sorted = kinds.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        sorted,
        [
            Trigger::UnresolvedMount,
            Trigger::RouteObject,
            Trigger::RouteClass,
            Trigger::RouteListWrite
        ],
        "four independent bits on one origin: {kinds:?}"
    );
    assert_eq!(kinds.len(), 4, "one evidence site per trigger");
    assert_eq!(p.application_triggers[&app].len(), 4);
    // The formal receiver is an ordinary candidate with no trigger bit.
    let formal = rec(&p, &sources, "app.py", "@router.get(\"/f\")");
    assert!(formal.candidate && formal.triggers.is_empty());
    assert!(formal.ordinary_reason.is_some());
    assert_eq!(
        (
            p.counts.candidates,
            p.counts.public,
            p.counts.proven,
            p.counts.unproven
        ),
        (2, 3, 2, 1),
        "the overlapping origin is one candidate"
    );
    assert_eq!(
        p.counts.by_trigger,
        BTreeMap::from([
            (Trigger::UnresolvedMount, 1),
            (Trigger::RouteObject, 1),
            (Trigger::RouteClass, 1),
            (Trigger::RouteListWrite, 1),
        ]),
        "inclusive per-trigger counts"
    );
    assert_eq!(
        p.counts.exclusive,
        BTreeMap::from([(15, 1), (0, 1)]),
        "one all-trigger mask and one ordinary-only candidate"
    );
}

#[test]
fn shared_origin_keeps_unaffected_root() {
    let source = format!(
        "{HD}from mystery import child as mystery\napp1 = {NEW}\napp2 = {NEW}\nr = APIRouter()\n\
         @r.get(\"/x\")\ndef x(): pass\n@app2.get(\"/only2\")\ndef y(): pass\n\
         app1.include_router(r, prefix=\"/v1\")\napp2.include_router(r, prefix=\"/v2\")\n\
         app1.include_router(mystery)\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let (app1, app2) = (
        app_n(&sources, "app.py", "app1", 0),
        app_n(&sources, "app.py", "app2", 1),
    );
    let record = rec(&p, &sources, "app.py", "@r.get(\"/x\")");
    assert!(record.candidate, "the shared origin is app1's source route");
    assert_eq!(record.reason, Some(Reason::UnsupportedRegistration));
    assert_eq!(
        record.triggers.keys().collect::<Vec<_>>(),
        [&app1],
        "only app1 is affected"
    );
    assert_eq!(record.triggers[&app1].len(), 1);
    assert_eq!(record.triggers[&app1][0].kind, Trigger::UnresolvedMount);
    assert_eq!(
        rooted_full(&record.retained),
        [(&app2, "/v2/x")],
        "the unaffected root keeps its copy"
    );
    let kept = owned_by(&record.retained, &app2);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].chain.len(), 1);
    assert_eq!(
        kept[0].chain[0].site,
        site_text(&sources, "app.py", "app2.include_router(r, prefix=\"/v2\")")
    );
    assert_dispatch_unknown("kept copy", kept[0]);
    assert!(owned_by(&record.retained, &app1).is_empty());
    let withheld = owned_by(&record.withheld, &app1);
    assert_eq!(
        withheld.len(),
        1,
        "only the affected app's copy is withheld: {:?}",
        record.withheld
    );
    assert_eq!(
        withheld[0].withheld_reason,
        Some(Reason::UnsupportedRegistration)
    );
    assert_eq!(
        withheld[0].exposure.status,
        ExposureStatus::Full {
            value: "/v1/x".into()
        }
    );
    assert_eq!(record.withheld.len(), 1);
    let only = rec(&p, &sources, "app.py", "@app2.get(\"/only2\")");
    assert_quiet("app2's own origin", only);
    assert_eq!(
        p.counts.rooted_full, 2,
        "both origins keep a rooted full on app2"
    );
}

// ---- receiver grade, orphan and rooted paths --------------------------------------------------

#[test]
fn unproved_receiver_has_no_paths() {
    let source = format!(
        "{HD}app = {NEW}\ndef register(router):\n    @router.get(\"/a\")\n    def a(): pass\n\
         @app.get(\"/ok\")\ndef ok(): pass\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let record = rec(&p, &sources, "app.py", "@router.get(\"/a\")");
    // Controls on the staged producer: the refusal and the empty paths.
    assert_eq!(
        record.receiver,
        Receiver::Unproven {
            reason: Reason::ReceiverUnproven
        }
    );
    assert!(
        record.retained.is_empty() && record.withheld.is_empty(),
        "no paths"
    );
    assert!(matches!(
        record.callbacks.first().map(|cb| &cb.status),
        Some(CallbackStatus::Unresolved {
            reason: Reason::ReceiverUnproven,
            ..
        })
    ));
    // The projection: a public candidate carrying the receiver's reason.
    assert_eq!(record.disposition, Disposition::Public);
    assert!(record.candidate, "an unproved receiver is a candidate");
    assert_eq!(record.reason, Some(Reason::ReceiverUnproven));
    assert_eq!(record.ordinary_reason, Some(Reason::ReceiverUnproven));
    assert!(
        record.triggers.is_empty(),
        "ordinary candidacy is not a trigger"
    );
    assert_quiet(
        "proved neighbour",
        rec(&p, &sources, "app.py", "@app.get(\"/ok\")"),
    );
    assert_eq!(
        (
            p.counts.public,
            p.counts.proven,
            p.counts.unproven,
            p.counts.candidates
        ),
        (2, 1, 1, 1)
    );
    assert_eq!(
        p.counts.exclusive,
        BTreeMap::from([(0, 1)]),
        "ordinary-only mask"
    );
    assert!(p.counts.by_trigger.is_empty());
}

#[test]
fn orphan_suffix_and_rooted_full() {
    let source = format!(
        "{HD}app = {NEW}\norphan = APIRouter(prefix=\"/o\")\n@orphan.get(\"/x\")\ndef x(): pass\n\
         rooted = APIRouter()\n@rooted.get(\"/y\")\ndef y(): pass\n\
         app.include_router(rooted, prefix=\"/v1\")\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let orphan = router_n(&sources, "app.py", "orphan", 0);
    let rooted = router_n(&sources, "app.py", "rooted", 1);

    let x = rec(&p, &sources, "app.py", "@orphan.get(\"/x\")");
    assert_quiet("orphan origin", x);
    assert_eq!(x.retained.len(), 1);
    let suffix = &x.retained[0];
    assert_eq!(suffix.owner, orphan);
    assert_eq!(suffix.exposure.root, None, "an orphan has no root");
    assert_eq!(
        suffix.exposure.status,
        ExposureStatus::Suffix {
            value: "/o/x".into(),
            reason: Reason::NoKnownMount
        }
    );
    assert!(suffix.chain.is_empty());
    assert_dispatch_unknown("orphan suffix", suffix);
    assert_eq!(suffix.exposure.method_guard, MethodSet::known(["GET"]));

    let y = rec(&p, &sources, "app.py", "@rooted.get(\"/y\")");
    assert_quiet("rooted origin", y);
    assert_eq!(rooted_full(&y.retained), [(&app, "/v1/y")]);
    let copy = owned_by(&y.retained, &app)[0];
    assert_eq!(copy.chain.len(), 1);
    assert_eq!(
        copy.chain[0].site,
        site_text(
            &sources,
            "app.py",
            "app.include_router(rooted, prefix=\"/v1\")"
        )
    );
    assert_eq!(
        copy.chain[0].prefix,
        MountPrefix::Literal {
            value: "/v1".into()
        }
    );
    assert_eq!(copy.chain[0].child_ordinal, 0);
    assert_dispatch_unknown("rooted full", copy);
    let own = owned_by(&y.retained, &rooted)[0];
    assert_eq!(own.exposure.root, None);
    assert_eq!(
        own.exposure.status,
        ExposureStatus::Suffix {
            value: "/y".into(),
            reason: Reason::NoKnownMount
        }
    );
    assert_dispatch_unknown("the child's own suffix", own);
    assert_eq!(
        p.counts.rooted_full, 1,
        "only the included router's origin is rooted"
    );
    assert_eq!(p.counts.retained_exposures, 3);
}

#[test]
fn slashless_final_install_is_candidate() {
    let unsupported = Some(Reason::UnsupportedRegistration);
    // The direct form: no application slot is installed (a control on the staged producer).
    let direct = format!("{HD}app = {NEW}\n@app.get(\"x\")\ndef a(): pass\n");
    let sources = [("app.py", direct.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let record = rec(&p, &sources, "app.py", "@app.get(\"x\")");
    assert!(owned_by(&record.retained, &app).is_empty(), "no slot");
    assert!(record.candidate, "direct slashless install");
    assert_eq!(record.reason, unsupported);
    assert!(record.triggers.is_empty(), "not one of the four triggers");
    assert!(rooted_full(&record.retained).is_empty());
    assert_eq!(p.counts.candidates, 1);

    // The copied form: an empty-prefix include composes the leaf `bare` without a slash.
    let copied = format!(
        "{HD}app = {NEW}\nbad = APIRouter()\n@bad.get(\"bare\")\ndef b(): pass\napp.include_router(bad)\n"
    );
    let sources = [("app.py", copied.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let record = rec(&p, &sources, "app.py", "@bad.get(\"bare\")");
    assert!(
        owned_by(&record.retained, &app).is_empty(),
        "no copy through the app"
    );
    assert!(rooted_full(&record.retained).is_empty());
    assert!(record.candidate, "copied slashless install");
    assert_eq!(record.reason, unsupported);

    // A child leaf made valid by a prefix is a rooted full path and no candidate.
    let valid = format!(
        "{HD}app = {NEW}\nok = APIRouter()\n@ok.get(\"y\")\ndef c(): pass\napp.include_router(ok, prefix=\"/p\")\n"
    );
    let sources = [("app.py", valid.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let record = rec(&p, &sources, "app.py", "@ok.get(\"y\")");
    assert_quiet("leaf valid by a prefix", record);
    assert_eq!(rooted_full(&record.retained), [(&app, "/py")]);
}

// ---- docs URLs --------------------------------------------------------------------------------

fn docs_run(keywords: &str) -> (Publication, RouterId, String) {
    let source =
        format!("{HD}DOCS = '/d'\napp = FastAPI({keywords})\n@app.get(\"/x\")\ndef x(): pass\n");
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = router_id(&sources, ("app.py", "app", ("FastAPI(", 0)));
    (p, app, source)
}

#[test]
fn valid_docs_url_keeps_full() {
    for keywords in [
        "docs_url=\"/api-docs\"",
        "redoc_url=\"/api-redoc\"",
        "openapi_url=\"/api/openapi.json\"",
        "docs_url=\"/d/{p:int}\"",
        "docs_url=\"/d\", swagger_ui_oauth2_redirect_url=\"/d/redirect\"",
    ] {
        let (p, app, source) = docs_run(keywords);
        let sources = [("app.py", source.as_str())];
        let record = rec(&p, &sources, "app.py", "@app.get(\"/x\")");
        assert_quiet(keywords, record);
        assert_eq!(
            rooted_full(&record.retained),
            [(&app, "/x")],
            "{keywords}: rooted full kept"
        );
        assert_dispatch_unknown(keywords, &record.retained[0]);
    }
}

#[test]
fn disabled_docs_urls_keep_full() {
    // `None` alone is the baseline; the others are ignored because a disabled OpenAPI disables
    // the docs, ReDoc and redirect claims and a disabled Swagger disables its redirect.
    for keywords in [
        "docs_url=None, redoc_url=None, openapi_url=None",
        "openapi_url=None, docs_url=\"docs\"",
        "openapi_url=None, redoc_url=\"/bad{\"",
        "openapi_url=\"\", docs_url=\"docs\"",
        "docs_url=None, swagger_ui_oauth2_redirect_url=\"bad\"",
        "docs_url=\"\", swagger_ui_oauth2_redirect_url=\"bad\"",
    ] {
        let (p, app, source) = docs_run(keywords);
        let sources = [("app.py", source.as_str())];
        let record = rec(&p, &sources, "app.py", "@app.get(\"/x\")");
        assert_quiet(keywords, record);
        assert_eq!(
            rooted_full(&record.retained),
            [(&app, "/x")],
            "{keywords}: rooted full kept"
        );
    }
}

#[test]
fn invalid_enabled_docs_url_keeps_candidate() {
    for keywords in [
        "docs_url=\"docs\"",
        "docs_url=\"/d/{p:nope}\"",
        "docs_url=\"/d/{a}/{a}\"",
        "redoc_url=\"redoc\"",
        "openapi_url=\"openapi.json\"",
        "docs_url=\"/d\", swagger_ui_oauth2_redirect_url=\"bad\"",
        "docs_url=DOCS + \"/x\"",
    ] {
        let (p, app, source) = docs_run(keywords);
        let sources = [("app.py", source.as_str())];
        let record = rec(&p, &sources, "app.py", "@app.get(\"/x\")");
        assert!(
            record.candidate,
            "{keywords}: the source row stays a candidate"
        );
        assert_eq!(
            record.reason,
            Some(Reason::UnsupportedRegistration),
            "{keywords}"
        );
        assert!(
            record.triggers.is_empty(),
            "{keywords}: not an application trigger"
        );
        assert!(
            rooted_full(&record.retained).is_empty() && owned_by(&record.retained, &app).is_empty(),
            "{keywords}: an unvalidated constructor gets no `full`: {:?}",
            record.retained
        );
        assert_eq!(record.disposition, Disposition::Public, "{keywords}");
    }
}

// ---- activation -------------------------------------------------------------------------------

fn formals(count: usize) -> String {
    let mut source =
        String::from("from fastapi import APIRouter, FastAPI\ndef register(router):\n");
    for index in 0..count {
        source.push_str(&format!(
            "    @router.get(\"/f{index}\")\n    def f{index}(): pass\n"
        ));
    }
    source
}

#[test]
fn untraced_formals_do_not_activate() {
    // The document.ai shape: only formal receivers, no allocation anywhere.
    let source = formals(19);
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    assert_eq!(p.origins.len(), 19, "every staged fact keeps a record");
    assert!(
        p.activation.is_empty(),
        "no activation witness: {:?}",
        p.activation
    );
    for (origin, record) in &p.origins {
        assert_eq!(record.disposition, Disposition::Inactive, "{origin:?}");
        assert!(matches!(record.receiver, Receiver::Unproven { .. }));
        assert!(!record.candidate, "an inactive record publishes nothing");
        assert!(record.retained.is_empty() && record.withheld.is_empty());
    }
    assert_eq!(
        (
            p.counts.inactive,
            p.counts.public,
            p.counts.proven,
            p.counts.unproven,
            p.counts.candidates
        ),
        (19, 0, 0, 0, 0)
    );

    // Controls: an unused fastapi import supplies no activation.
    let unused = "from fastapi import FastAPI\nx = 1\n";
    let p = publish(&[("app.py", unused)]);
    assert!(p.activation.is_empty() && p.origins.is_empty());

    // Positive control: an empty certified application activates.
    let empty = format!("{HD}app = {NEW}\n");
    let sources = [("app.py", empty.as_str())];
    let p = publish(&sources);
    assert!(p.origins.is_empty());
    assert_eq!(
        p.activation,
        [ActivationWitness {
            site: site_text(&sources, "app.py", NEW),
            identity: Some(app_n(&sources, "app.py", "app", 0)),
            kind: Provenance::Certified,
        }]
    );

    // With a certified application the same formal facts are public, unproved candidates.
    let mixed = format!("{}app = {NEW}\n", formals(3));
    let sources = [("app.py", mixed.as_str())];
    let p = publish(&sources);
    assert_eq!(p.activation.len(), 1);
    assert_eq!(p.activation[0].kind, Provenance::Certified);
    for (origin, record) in &p.origins {
        assert_eq!(record.disposition, Disposition::Public, "{origin:?}");
        assert!(record.candidate && record.ordinary_reason.is_some());
    }
    assert_eq!(
        (p.counts.public, p.counts.unproven, p.counts.candidates),
        (3, 3, 3)
    );

    // A refusal traced to native construction activates too: a function-local allocation.
    let local =
        format!("{HD}def create():\n    app = {NEW}\n    @app.get(\"/a\")\n    def a(): pass\n");
    let sources = [("app.py", local.as_str())];
    let p = publish(&sources);
    assert_eq!(p.activation.len(), 1, "{:?}", p.activation);
    assert_eq!(p.activation[0].kind, Provenance::ConstructorTraced);
    assert!(p.activation[0].identity.is_some());
    let record = rec(&p, &sources, "app.py", "@app.get(\"/a\")");
    assert_eq!(record.disposition, Disposition::Public);
    assert!(record.candidate);
}

// ---- origins, suffixes and counts -------------------------------------------------------------

#[test]
fn same_line_origins_use_byte_spans() {
    let source = format!(
        "{HD}app = {NEW}\ndef h(): pass\napp.add_api_route(\"/a\", h); app.add_api_route(\"/b\", h)\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    let (first, second) = (
        "app.add_api_route(\"/a\", h)",
        "app.add_api_route(\"/b\", h)",
    );
    assert_eq!(p.origins.len(), 2, "one record per byte span, not per line");
    let (a, b) = (
        rec(&p, &sources, "app.py", first),
        rec(&p, &sources, "app.py", second),
    );
    assert_eq!(a.site.line, b.site.line, "the two origins share a line");
    assert_ne!(a.origin, b.origin);
    assert_eq!(
        (a.origin.start_byte, a.origin.end_byte),
        (
            byte_of(&sources, "app.py", (first, 0)),
            byte_of(&sources, "app.py", (first, 0)) + first.len()
        )
    );
    assert_eq!(a.origin.repo, "repo");
    assert_eq!(rooted_full(&a.retained), [(&app, "/a")]);
    assert_eq!(rooted_full(&b.retained), [(&app, "/b")]);
    assert_eq!(
        (
            p.counts.public,
            p.counts.rooted_full,
            p.counts.retained_exposures
        ),
        (2, 2, 2)
    );
}

#[test]
fn router_only_copies_remain_suffixes() {
    let source = format!(
        "{HD}p = APIRouter(prefix=\"/par\")\nc = APIRouter(prefix=\"/chi\")\n\
         @c.get(\"/x\")\ndef x(): pass\n@c.get(\"/y\")\ndef y(): pass\n\
         p.include_router(c, prefix=\"/p\")\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let (parent, child) = (
        router_n(&sources, "app.py", "p", 0),
        router_n(&sources, "app.py", "c", 1),
    );
    let include = site_text(&sources, "app.py", "p.include_router(c, prefix=\"/p\")");
    for (text, leaf, ordinal) in [("@c.get(\"/x\")", "x", 0), ("@c.get(\"/y\")", "y", 1)] {
        let record = rec(&p, &sources, "app.py", text);
        assert_quiet(text, record);
        assert_eq!(record.retained.len(), 2, "{text}: own suffix and the copy");
        assert!(
            rooted_full(&record.retained).is_empty(),
            "{text}: no rooted full without an app"
        );
        let own = owned_by(&record.retained, &child)[0];
        assert_eq!(
            own.exposure.status,
            ExposureStatus::Suffix {
                value: format!("/chi/{leaf}"),
                reason: Reason::NoKnownMount
            }
        );
        assert!(own.chain.is_empty());
        let copy = owned_by(&record.retained, &parent)[0];
        assert_eq!(copy.exposure.root, None);
        // The longest evidenced suffix keeps the parent's constructor prefix and the include's.
        assert_eq!(
            copy.exposure.status,
            ExposureStatus::Suffix {
                value: format!("/par/p/chi/{leaf}"),
                reason: Reason::NoKnownMount
            }
        );
        assert_eq!(
            copy.chain,
            [CopyStep {
                site: include.clone(),
                child_ordinal: ordinal,
                prefix: MountPrefix::Literal { value: "/p".into() },
            }],
            "{text}: the chain names the include and the child slot ordinal"
        );
        assert_dispatch_unknown(text, copy);
    }
    assert_eq!(
        (
            p.counts.rooted_full,
            p.counts.retained_exposures,
            p.counts.public
        ),
        (0, 4, 2)
    );
}

#[test]
fn multiple_exposures_count_one_origin() {
    let source = format!(
        "{HD}app = {NEW}\nitems = APIRouter()\n@items.get(\"/items\")\ndef i(): pass\n\
         app.include_router(items, prefix=\"/v1\")\napp.include_router(items, prefix=\"/v2\")\n"
    );
    let sources = [("app.py", source.as_str())];
    let p = publish(&sources);
    let app = app_n(&sources, "app.py", "app", 0);
    assert_eq!(p.origins.len(), 1);
    let record = rec(&p, &sources, "app.py", "@items.get(\"/items\")");
    assert_eq!(
        rooted_full(&record.retained),
        [(&app, "/v1/items"), (&app, "/v2/items")],
        "one fact, two rooted copies"
    );
    assert_eq!(record.retained.len(), 3, "plus the router's own suffix");
    assert_eq!(p.counts.public, 1);
    assert_eq!(p.counts.rooted_full, 1, "origins, not exposures");
    assert_eq!(
        p.counts.retained_exposures, 3,
        "exposures, counted separately"
    );
}

// ---- loaded inventory (#1056 L30) -------------------------------------------------------------

const GARBAGE: &str = "$ $ $ $\n";

fn write_repo(dir: &std::path::Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

#[test]
fn parse_failed_inventory_withholds_include_l30() {
    let app = format!(
        "{HD}app = {NEW}\nrouter = APIRouter()\n@router.get(\"/x\")\ndef x(): pass\n\
         import helpers\napp.include_router(router)\n"
    );
    let sources = [("app.py", app.as_str())];
    let include = site_text(&sources, "app.py", "app.include_router(router)");
    let app_id = app_n(&sources, "app.py", "app", 0);

    // The real loader drops `helpers.py` from the inventory: ParseFailed, no tree.
    let dir = tempfile::tempdir().unwrap();
    write_repo(
        dir.path(),
        &[("app.py", &app), ("helpers.py", &GARBAGE.repeat(20))],
    );
    let loaded = load_repo(dir.path()).unwrap();
    assert!(
        loaded
            .skipped
            .iter()
            .any(|skip| skip.path == "helpers.py" && matches!(skip.reason, SkipReason::ParseFailed)),
        "real ParseFailed: {:?}",
        loaded.skipped
    );
    assert!(
        !loaded.files.contains_key("helpers.py"),
        "no tree for helpers.py"
    );
    let p = project_loaded("repo", &loaded);
    let record = rec(&p, &sources, "app.py", "@router.get(\"/x\")");
    assert!(
        owned_by(&record.retained, &app_id).is_empty() && rooted_full(&record.retained).is_empty(),
        "the later include gets no copy: {:?}",
        record.retained
    );
    assert!(
        p.mounts.iter().any(|mount| mount.site == include),
        "the refused include is still a published mount: {:?}",
        p.mounts
    );
    assert!(
        p.diagnostics.contains(&Diagnostic {
            site: include.clone(),
            reason: Reason::SetupOrderUnproven
        }),
        "setup_order_unproven at the include: {:?}",
        p.diagnostics
    );

    // Control: the same repository with no `helpers.py` at all treats `helpers` as external
    // and copies the router.
    let clean = tempfile::tempdir().unwrap();
    write_repo(clean.path(), &[("app.py", &app)]);
    let loaded = load_repo(clean.path()).unwrap();
    assert!(loaded.skipped.is_empty(), "{:?}", loaded.skipped);
    let p = project_loaded("repo", &loaded);
    let record = rec(&p, &sources, "app.py", "@router.get(\"/x\")");
    assert_eq!(
        rooted_full(&record.retained),
        [(&app_id, "/x")],
        "clean absent-file control"
    );
}

// ---- #1042 item 3: candidate subjects ---------------------------------------------------------

const OWNER_PY: &str = "from fastapi import APIRouter\nrouter = APIRouter()\ndef cb(): pass\n";

#[test]
fn candidate_subjects_report_fastapi_refusals_1042_item_3() {
    let source = format!(
        "{HD}from owner import router as r1, cb as c1, router as p1, router as k1, router as z1\n\
         app = {NEW}\nloc = APIRouter()\n@r1.get(\"/held\")\ndef h(): pass\n\
         app.add_api_route(\"/c\", c1)\np1.include_router(loc)\napp.include_router(k1)\n\
         z1.configure()\nr1 = object()\nc1 = object()\np1 = object()\nk1 = object()\nz1 = object()\n"
    );
    let sources = [("owner.py", OWNER_PY), ("app.py", source.as_str())];
    let files = parsed(&sources);
    let bindings = index_python_view(&files, true);
    let p = project("repo", &bindings, NO_MAX);
    let span = |name: &str, member: &str| {
        let start = byte_of(&sources, "app.py", (&format!("{member} as {name}"), 0));
        ("app.py".to_owned(), start, start + member.len())
    };
    let all_spans: Vec<_> = bindings
        .import_refusals()
        .into_iter()
        .map(|r| (r.file, r.start_byte, r.end_byte))
        .collect();
    let reported_spans: Vec<_> = bindings
        .reported_import_refusals()
        .into_iter()
        .map(|r| (r.file, r.start_byte, r.end_byte))
        .collect();
    let sorted = |mut spans: Vec<(String, usize, usize)>| {
        spans.sort();
        spans
    };
    let mut all = vec![
        span("r1", "router"),
        span("c1", "cb"),
        span("p1", "router"),
        span("k1", "router"),
        span("z1", "router"),
    ];
    all.sort();
    assert_eq!(
        sorted(all_spans),
        all,
        "every multi-written import is refused once"
    );
    // Receiver, callback, mount parent and mount child subjects are reported; z1, read only by
    // an unrelated statement call, is not.
    let mut reported = vec![
        span("r1", "router"),
        span("c1", "cb"),
        span("p1", "router"),
        span("k1", "router"),
    ];
    reported.sort();
    assert_eq!(sorted(reported_spans), reported, "reported subjects");
    // The FastAPI role reasons stay on the records.
    let held = rec(&p, &sources, "app.py", "@r1.get(\"/held\")");
    assert_eq!(
        held.receiver,
        Receiver::Unproven {
            reason: Reason::ImportedUnproven
        }
    );
    let route = rec(&p, &sources, "app.py", "app.add_api_route(\"/c\", c1)");
    assert!(matches!(
        route.callbacks.first().map(|cb| &cb.status),
        Some(CallbackStatus::Unresolved {
            reason: Reason::ImportedUnproven,
            ..
        })
    ));
    assert!(
        p.mounts.iter().any(|m| m.parent
            == Receiver::Unproven {
                reason: Reason::ImportedUnproven
            }),
        "mount parent role reason: {:?}",
        p.mounts
    );
    assert!(
        p.mounts.iter().any(|m| m.child.receiver
            == Receiver::Unproven {
                reason: Reason::MountChildUnproven
            }),
        "mount child role reason: {:?}",
        p.mounts
    );
}

#[test]
fn shared_span_keeps_flask_diagnostic_and_fastapi_role_reason() {
    let app = super::binding::mixed();
    let sources = [("owner.py", OWNER), ("app.py", app.as_str())];
    let files = parsed(&sources);
    let before = flask_refusals(&files);
    let bindings = index_python_view(&files, true);
    let p = project("repo", &bindings, NO_MAX);
    assert_eq!(
        before,
        flask_refusals(&files),
        "Flask's refusals are not moved"
    );
    let flask: Vec<_> = before
        .iter()
        .filter(|(file, _, _, reason)| file == "app.py" && reason == "multi_write")
        .collect();
    assert_eq!(
        flask.len(),
        1,
        "Flask owns the multi_write at the shared span: {before:?}"
    );
    let reported: Vec<_> = bindings
        .reported_import_refusals()
        .into_iter()
        .map(|r| (r.file, r.start_byte, r.end_byte, wire(r.reason.into())))
        .collect();
    assert!(
        reported.iter().any(|r| r == flask[0]),
        "the FastAPI candidate `/held` reports the shared span {:?}: {reported:?}",
        flask[0]
    );
    let held = rec(&p, &sources, "app.py", "@r.get('/held')");
    assert_eq!(
        held.receiver,
        Receiver::Unproven {
            reason: Reason::ImportedUnproven
        }
    );
    assert!(held.candidate && held.reason == Some(Reason::ImportedUnproven));
}

// ---- budgets ----------------------------------------------------------------------------------

#[test]
fn budget_cutoff_reports_withheld_tail() {
    // Limited copies: one copy fits, the second include is cut.
    let limited = format!(
        "{HD}app = {NEW}\nitems = APIRouter()\n@items.get(\"/items\")\ndef i(): pass\n\
         app.include_router(items, prefix=\"/v1\")\napp.include_router(items, prefix=\"/v2\")\n"
    );
    let limited_sources = [("app.py", limited.as_str())];
    let cut = site_text(
        &limited_sources,
        "app.py",
        "app.include_router(items, prefix=\"/v2\")",
    );
    let limited_app = app_n(&limited_sources, "app.py", "app", 0);
    // Shared traversal: the empty-prefix doubling exhausts the visit budget before copying.
    let mut doubling = format!("{HD}app = {NEW}\nr0 = APIRouter()\n@r0.get('/x')\ndef x(): pass\n");
    for level in 1..=15 {
        let previous = level - 1;
        doubling.push_str(&format!(
            "r{level} = APIRouter()\nr{level}.include_router(r{previous})\nr{level}.include_router(r{previous})\n"
        ));
    }
    let exhausted = "app.include_router(r0)";
    doubling.push_str(&format!("app.include_router(r1)\n{exhausted}\n"));
    let shared_sources = [("entry.py", doubling.as_str())];
    let at = site_text(&shared_sources, "entry.py", exhausted);
    let shared_app = app_n(&shared_sources, "entry.py", "app", 0);

    // Controls on the staged producer: both stops exist at the actual include.
    let snap = collect_snapshots_limited(&parsed(&limited_sources), 1);
    assert_eq!(snap.stops.len(), 1);
    assert_eq!(
        (snap.stops[0].site.clone(), snap.stops[0].reason.as_str()),
        (cut.clone(), "expansion_truncated")
    );
    let staged = collect_snapshots(&parsed(&shared_sources));
    let stops: Vec<_> = staged
        .stops
        .iter()
        .filter(|stop| stop.owner == shared_app)
        .collect();
    assert_eq!(stops.len(), 1, "control: the staged stop");
    assert_eq!(
        (stops[0].reason.as_str(), stops[0].site.clone()),
        ("expansion_truncated", at.clone())
    );

    let p = publish_limited(&limited_sources, 1);
    assert_eq!(
        p.cutoffs,
        [Cutoff {
            entry: "app.py".into(),
            site: cut.clone(),
            owner: Some(limited_app.clone())
        }],
        "the cutoff is recorded at the actual include"
    );
    assert!(
        p.diagnostics.contains(&Diagnostic {
            site: cut,
            reason: Reason::ExpansionTruncated
        }),
        "the withheld tail is never silent: {:?}",
        p.diagnostics
    );
    let record = rec(&p, &limited_sources, "app.py", "@items.get(\"/items\")");
    assert_eq!(
        rooted_full(&record.retained),
        [(&limited_app, "/v1/items")],
        "the first copy survives"
    );

    let p = publish_limited(&shared_sources, 65_536);
    assert_eq!(
        p.cutoffs,
        [Cutoff {
            entry: "entry.py".into(),
            site: at.clone(),
            owner: Some(shared_app)
        }],
        "traversal exhaustion is recorded at the include that hit it"
    );
    assert!(p.diagnostics.contains(&Diagnostic {
        site: at,
        reason: Reason::ExpansionTruncated
    }));
}

/// S1 (PR A review): an unresolved include into a router whose application was never replayed
/// flags the router's own source routes, exactly as it does when the application is replayed.
#[test]
fn unresolved_include_into_a_router_flags_its_own_routes_without_an_application() {
    let flagged = format!(
        "{HD}from mystery import child as mystery\nrouter = APIRouter()\n\
         @router.get(\"/x\")\ndef x(): pass\nrouter.include_router(mystery)\n"
    );
    let sources = [("r.py", flagged.as_str())];
    let p = publish(&sources);
    let router = router_n(&sources, "r.py", "router", 0);
    let record = rec(&p, &sources, "r.py", "@router.get(\"/x\")");
    assert_eq!(record.disposition, Disposition::Public);
    assert!(record.candidate, "the router's own source is incomplete");
    assert_eq!(record.reason, Some(Reason::UnsupportedRegistration));
    assert_eq!(record.triggers.keys().collect::<Vec<_>>(), [&router]);
    assert_eq!(record.triggers[&router][0].kind, Trigger::UnresolvedMount);

    // Control: a resolved include on the same router flags nothing.
    let resolved = format!(
        "{HD}router = APIRouter()\nchild = APIRouter()\n\
         @router.get(\"/x\")\ndef x(): pass\nrouter.include_router(child)\n"
    );
    let sources = [("r.py", resolved.as_str())];
    let p = publish(&sources);
    let record = rec(&p, &sources, "r.py", "@router.get(\"/x\")");
    assert!(!record.candidate);
    assert!(record.triggers.is_empty());
}
