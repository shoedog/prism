//! FastAPI checkpoint 2a tests: local router snapshots (mounts, ordered slots, versions, copies).
//!
//! The record types live in this test module for now; the future private producer returns
//! equivalents and a later step repoints `collect_snapshots_limited` without changing a fixture or
//! an assertion. On the cp1 base the collector is built from `fastapi_facts` with EMPTY mount,
//! sequence (slot and copy), stop and rejection collections, so every positive assertion fails at
//! a left/right mismatch on the missing records; the cp1 control tests pass.
//!
//! Reading choices where the plan is ambiguous (also listed in the commit report):
//! * a slot's `origin` is the cp1 fact's `Site` (the decorator for decorated registrations);
//! * a copy's position is (parent file, include statement byte, 0, Some(copy ordinal in that mount));
//!   a direct slot's is (its fact position, None);
//! * a chain is rendered origin outward as `line.ordinal` hops joined by `->`, one hop per include;
//! * the constructor rejection of an invalid router prefix points at the constructor call span;
//! * a mount refusal is a (role, wire reason) pair, roles: registration, receiver, child, prefix, setup;
//! * a proved native rejection is a separate `Rejection` and carries the local app allocation;
//! * the owner module's own registration is a direct slot even when its include is withheld.
#![allow(dead_code)] // The record types are read once the private producer exists.
use super::*;
use std::collections::BTreeMap;

// ---- the private records as the test sees them -----------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Prefix {
    Absent,
    Literal(String),
    Unevaluated(String),
}

/// The allocation and the sealed prefix length at the read, with its completeness or opaque stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Version {
    pub allocation: RouterId,
    pub len: usize,
    pub complete: bool,
    pub stop: Option<String>,
}

/// Backreference of a copied slot onto the immutable child slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Via {
    pub site: Site,
    pub child_ordinal: usize,
    pub child_owner: RouterId,
    pub child_index: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Slot {
    pub owner: RouterId,
    pub index: usize,
    /// The site of the cp1 fact this slot came from.
    pub origin: Site,
    pub family: Option<&'static str>,
    pub protocol: Protocol,
    pub methods: Option<MethodSet>,
    pub default_methods: Option<MethodSet>,
    pub callback: Option<Cb>,
    pub stored_path: String,
    /// (owner file, statement byte, application ordinal, copy ordinal or null).
    pub position: (String, usize, usize, Option<usize>),
    pub via: Option<Via>,
}

#[derive(Clone, Debug)]
pub(super) struct Mount {
    pub site: Site,
    pub position: (String, usize, usize),
    pub parent: Option<RouterId>,
    pub child: Option<RouterId>,
    pub prefix: Prefix,
    pub guard: Option<String>,
    pub version: Option<Version>,
    /// (role, wire reason): unproved shapes, not proved native rejections.
    pub reasons: Vec<(&'static str, String)>,
}

/// A proved native rejection at a site, with the local app it affects.
#[derive(Clone, Debug)]
pub(super) struct Rejection {
    pub site: Site,
    pub app: Option<RouterId>,
    pub reason: String,
}

/// An ordered opaque stop in an allocation's sequence.
#[derive(Clone, Debug)]
pub(super) struct Stop {
    pub owner: RouterId,
    pub index: usize,
    pub site: Site,
    pub reason: String,
}

pub(super) struct Snapshots {
    pub facts: Vec<FastApiFact>,
    pub import_refusals: Vec<Refusal>,
    pub mounts: Vec<Mount>,
    pub sequences: BTreeMap<RouterId, Vec<Slot>>,
    pub stops: Vec<Stop>,
    pub rejections: Vec<Rejection>,
}

impl Snapshots {
    pub fn seq(&self, owner: &RouterId) -> &[Slot] {
        self.sequences.get(owner).map_or(&[], |v| v.as_slice())
    }
    pub fn copies(&self) -> Vec<&Slot> {
        self.sequences
            .values()
            .flatten()
            .filter(|s| s.via.is_some())
            .collect()
    }
    /// Test-only traversal: hops from the origin outward, one `line.ordinal` per include.
    pub fn chain(&self, slot: &Slot) -> String {
        let mut hops = vec![];
        let mut at = slot;
        while let Some(via) = &at.via {
            hops.push(format!("{}.{}", via.site.line, via.child_ordinal));
            at = &self.seq(&via.child_owner)[via.child_index];
        }
        hops.reverse();
        hops.join("->")
    }
}

pub(super) fn collect_snapshots_limited(files: &Files, work_limit: usize) -> Snapshots {
    let bindings = index_python_view(files, true);
    collect_bound_snapshots(&bindings, work_limit)
}

fn collect_bound_snapshots<'a>(
    bindings: &'a super::super::super::receivers::PythonBindings<'a>,
    work_limit: usize,
) -> Snapshots {
    let product::Snapshots {
        facts,
        mounts,
        sequences,
        rejections,
    } = product::collect(bindings, work_limit);
    let import_refusals = bindings
        .import_refusals()
        .into_iter()
        .map(|refusal| Refusal {
            kind: "import",
            file: refusal.file,
            start_byte: refusal.start_byte,
            end_byte: refusal.end_byte,
            reason: wire(refusal.reason.into()),
        })
        .collect();
    let mut facts: Vec<_> = facts.into_iter().map(fact_of).collect();
    let mounts: Vec<_> = mounts.into_iter().map(adapt_mount).collect();
    let mut stops = Vec::new();
    let sequences = sequences
        .into_iter()
        .map(|(owner, sequence)| {
            if let Some((site, reason)) = sequence.stop {
                stops.push(Stop {
                    owner: owner.clone(),
                    index: sequence.slots.len(),
                    site,
                    reason: wire(reason),
                });
            }
            let slots = sequence
                .slots
                .into_iter()
                .enumerate()
                .map(|(index, slot)| adapt_slot(&owner, index, slot, &facts, &mounts))
                .collect();
            (owner, slots)
        })
        .collect();
    facts.sort_by(|a, b| a.position.cmp(&b.position));
    Snapshots {
        facts,
        import_refusals,
        mounts,
        sequences,
        stops,
        rejections: rejections
            .into_iter()
            .map(|(site, app)| Rejection {
                site,
                app,
                reason: wire(Reason::UnsupportedRegistration),
            })
            .collect(),
    }
}

use super::super::super::python::fastapi::snapshots as product;

fn receiver_id(receiver: Receiver) -> Option<RouterId> {
    match receiver {
        Receiver::Router { identity, .. } => Some(identity),
        Receiver::Unproven { .. } => None,
    }
}

fn adapt_mount(mount: product::Mount) -> Mount {
    let parent = receiver_id(mount.parent);
    let child = receiver_id(mount.child);
    let version = mount.version.map(|version| Version {
        allocation: child.clone().expect("a version has a certified child"),
        len: version.len,
        complete: version.stop.is_none(),
        stop: version.stop.map(wire),
    });
    let position = (mount.site.file.clone(), mount.statement, 0);
    Mount {
        site: mount.site,
        position,
        parent,
        child,
        prefix: match mount.prefix {
            MountPrefix::Absent => Prefix::Absent,
            MountPrefix::Literal { value } => Prefix::Literal(value),
            MountPrefix::Unevaluated { text } => Prefix::Unevaluated(text),
        },
        guard: mount.guard,
        version,
        reasons: mount
            .reasons
            .into_iter()
            .map(|(role, reason)| (role, wire(reason)))
            .collect(),
    }
}

fn adapt_slot(
    owner: &RouterId,
    index: usize,
    slot: product::Slot,
    facts: &[FastApiFact],
    mounts: &[Mount],
) -> Slot {
    let fact = &facts[slot.origin];
    let (position, copy_ordinal, via) = match slot.via {
        Some((mount_index, ordinal)) => {
            let mount = &mounts[mount_index];
            let via = Via {
                site: mount.site.clone(),
                child_ordinal: ordinal,
                child_owner: mount.child.clone().expect("a copy has a certified child"),
                child_index: ordinal,
            };
            (&mount.position, Some(ordinal), Some(via))
        }
        None => (&fact.position, None, None),
    };
    Slot {
        owner: owner.clone(),
        index,
        origin: fact.site.clone(),
        family: fact.family,
        protocol: fact.protocol,
        methods: fact.methods.clone(),
        default_methods: fact.default_methods.clone(),
        callback: fact.callback.clone(),
        stored_path: slot.path,
        position: (position.0.clone(), position.1, position.2, copy_ordinal),
        via,
    }
}

pub(super) fn collect_snapshots(files: &Files) -> Snapshots {
    collect_snapshots_limited(files, usize::MAX)
}

// ---- expectations ------------------------------------------------------------------------------

type Id = (String, String, (String, usize));

fn id(binding: &str, ctor: &str) -> Id {
    ("app.py".into(), binding.into(), (ctor.into(), 0))
}

const APP_CTOR: &str = "FastAPI(docs_url";

fn app_id() -> Id {
    id("app", APP_CTOR)
}

fn rid(sources: &[(&str, &str)], want: &Id) -> RouterId {
    router_id(sources, (&want.0, &want.1, (&want.2 .0, want.2 .1)))
}

#[derive(Clone)]
struct Wc {
    path: String,
    origin: (String, usize),
    origin_file: String,
    chain: String,
}

fn wc(path: &str, origin: &str, chain: &str) -> Wc {
    Wc {
        path: path.into(),
        origin: (origin.into(), 0),
        origin_file: "app.py".into(),
        chain: chain.into(),
    }
}

impl Wc {
    fn in_file(mut self, file: &str) -> Self {
        self.origin_file = file.into();
        self
    }
    fn nth(mut self, nth: usize) -> Self {
        self.origin.1 = nth;
        self
    }
}

enum Ver {
    Unchecked,
    Complete(usize),
    NotComplete,
}

struct Wm {
    file: String,
    include: (String, usize),
    parent: Id,
    child: Option<Id>,
    prefix: Prefix,
    version: Ver,
    copies: Vec<Wc>,
    reasons: Vec<(String, String)>,
    guard: Option<String>,
}

fn wm(include: &str, parent: Id, child: Id, prefix: Prefix, version: Ver, copies: Vec<Wc>) -> Wm {
    Wm {
        file: "app.py".into(),
        include: (include.into(), 0),
        parent,
        child: Some(child),
        prefix,
        version,
        copies,
        reasons: vec![],
        guard: None,
    }
}

impl Wm {
    fn nth(mut self, nth: usize) -> Self {
        self.include.1 = nth;
        self
    }
    fn no_child(mut self) -> Self {
        self.child = None;
        self
    }
    fn reason(mut self, role: &str, reason: &str) -> Self {
        self.reasons.push((role.into(), reason.into()));
        self
    }
    fn guard(mut self, text: &str) -> Self {
        self.guard = Some(text.into());
        self
    }
}

struct Wr {
    site: (String, usize),
    app: Option<Id>,
    reason: String,
}

struct Ws {
    owner: Id,
    index: usize,
    site: (String, usize),
}

#[derive(Default)]
struct Want {
    facts: Option<usize>,
    mounts: Vec<Wm>,
    seqs: Vec<(Id, Vec<String>)>,
    rejections: Vec<Wr>,
    stops: Vec<Ws>,
    /// (mounts, copies at all levels, copies in the app's sequence).
    counts: Option<(usize, usize, usize)>,
}

fn site_of(sources: &[(&str, &str)], file: &str, at: (&str, usize)) -> Site {
    let start = byte_of(sources, file, at);
    Site {
        file: file.into(),
        start_byte: start,
        end_byte: start + at.0.len(),
        line: line_at(sources, file, start),
    }
}

fn paths(snap: &Snapshots, owner: &RouterId) -> Vec<String> {
    snap.seq(owner)
        .iter()
        .map(|s| s.stored_path.clone())
        .collect()
}

/// The copies a mount appended to its parent's sequence, in append order.
fn mount_copies<'a>(snap: &'a Snapshots, mount: &Mount) -> Vec<&'a Slot> {
    match &mount.parent {
        Some(parent) => snap
            .seq(parent)
            .iter()
            .filter(|s| s.via.as_ref().is_some_and(|v| v.site == mount.site))
            .collect(),
        None => vec![],
    }
}

/// Everything an expectation can pin, asserted in an order that makes a missing record the first
/// failure: control (cp1 facts), mount count, mounts, sequences, rejections, stops, counts, then
/// the invariants every copy owes its original registration.
fn assert_snapshots(label: &str, sources: &[(&str, &str)], snap: &Snapshots, want: &Want) {
    if let Some(facts) = want.facts {
        assert_eq!(
            snap.facts.len(),
            facts,
            "{label}: cp1 registration facts (control)"
        );
    }
    assert_eq!(
        snap.mounts.len(),
        want.mounts.len(),
        "{label}: source mount records over {} fact(s)",
        snap.facts.len()
    );
    for (i, (mount, exp)) in snap.mounts.iter().zip(&want.mounts).enumerate() {
        let at = format!("{label}: mount[{i}]");
        assert_eq!(
            mount.site,
            site_of(sources, &exp.file, (&exp.include.0, exp.include.1)),
            "{at}: include site span"
        );
        assert_eq!(
            mount.position,
            (exp.file.clone(), mount.site.start_byte, 0),
            "{at}: position (file, statement byte, ordinal)"
        );
        assert_eq!(
            mount.parent,
            Some(rid(sources, &exp.parent)),
            "{at}: parent receiver"
        );
        assert_eq!(
            mount.child,
            exp.child.as_ref().map(|c| rid(sources, c)),
            "{at}: child receiver"
        );
        assert_eq!(mount.prefix, exp.prefix, "{at}: include prefix");
        assert_eq!(mount.guard, exp.guard, "{at}: guard text");
        let mut reasons: Vec<_> = mount
            .reasons
            .iter()
            .map(|(r, w)| (r.to_string(), w.clone()))
            .collect();
        let mut wanted = exp.reasons.clone();
        reasons.sort();
        wanted.sort();
        assert_eq!(reasons, wanted, "{at}: refusal reasons by role");
        match &exp.version {
            Ver::Unchecked => {}
            Ver::Complete(len) => {
                let child = exp.child.as_ref().map(|c| rid(sources, c));
                assert_eq!(
                    mount
                        .version
                        .as_ref()
                        .map(|v| (v.allocation.clone(), v.len, v.complete)),
                    child.map(|c| (c, *len, true)),
                    "{at}: observed child version (allocation, sealed length, complete)"
                );
            }
            Ver::NotComplete => assert!(
                mount.version.as_ref().is_none_or(|v| !v.complete),
                "{at}: no complete version may be claimed, got {:?}",
                mount.version
            ),
        }
        let copies = mount_copies(snap, mount);
        assert_eq!(
            copies.len(),
            exp.copies.len(),
            "{at}: copies appended by this mount"
        );
        for (k, (slot, c)) in copies.iter().zip(&exp.copies).enumerate() {
            let at = format!("{at} copy[{k}]");
            assert_eq!(slot.stored_path, c.path, "{at}: installed path");
            assert_eq!(
                slot.origin,
                site_of(sources, &c.origin_file, (&c.origin.0, c.origin.1)),
                "{at}: origin registration site"
            );
            assert_eq!(snap.chain(slot), c.chain, "{at}: chain, origin outward");
            assert_eq!(
                slot.position,
                (exp.file.clone(), mount.site.start_byte, 0, Some(k)),
                "{at}: parent position"
            );
        }
    }
    for (owner, expected) in &want.seqs {
        let owner = rid(sources, owner);
        assert_eq!(
            paths(snap, &owner),
            *expected,
            "{label}: ordered sequence of {}",
            owner.binding
        );
        for (index, slot) in snap.seq(&owner).iter().enumerate() {
            assert_eq!(
                slot.index, index,
                "{label}: sequence index in {}",
                owner.binding
            );
            assert_eq!(slot.owner, owner, "{label}: slot owner");
        }
    }
    assert_eq!(
        snap.rejections.len(),
        want.rejections.len(),
        "{label}: private rejections"
    );
    for (got, exp) in snap.rejections.iter().zip(&want.rejections) {
        assert_eq!(
            got.site,
            site_of(sources, "app.py", (&exp.site.0, exp.site.1)),
            "{label}: rejection site"
        );
        assert_eq!(
            got.app,
            exp.app.as_ref().map(|a| rid(sources, a)),
            "{label}: rejected app"
        );
        assert_eq!(got.reason, exp.reason, "{label}: rejection reason");
    }
    assert_eq!(
        snap.stops.len(),
        want.stops.len(),
        "{label}: opaque stops and truncation markers"
    );
    for (got, exp) in snap.stops.iter().zip(&want.stops) {
        assert_eq!(got.owner, rid(sources, &exp.owner), "{label}: stop owner");
        assert_eq!(got.index, exp.index, "{label}: stop insertion point");
        assert_eq!(
            got.site,
            site_of(sources, "app.py", (&exp.site.0, exp.site.1)),
            "{label}: stop site"
        );
        assert_eq!(got.reason, "expansion_truncated", "{label}: stop reason");
    }
    if let Some(counts) = want.counts {
        let app = rid(sources, &app_id());
        assert_eq!(
            (
                snap.mounts.len(),
                snap.copies().len(),
                snap.seq(&app).iter().filter(|s| s.via.is_some()).count()
            ),
            counts,
            "{label}: mounts / copies at all levels / app copies"
        );
    }
    assert_invariants(label, snap);
}

/// Every copy keeps its original registration and callback, and a direct slot is its cp1 fact.
fn assert_invariants(label: &str, snap: &Snapshots) {
    for slot in snap.sequences.values().flatten() {
        let fact = snap
            .facts
            .iter()
            .find(|f| f.site == slot.origin)
            .unwrap_or_else(|| panic!("{label}: slot origin {:?} is no cp1 fact", slot.origin));
        assert_eq!(
            slot.callback, fact.callback,
            "{label}: callback identity inherited from the fact"
        );
        assert_eq!(slot.protocol, fact.protocol, "{label}: protocol inherited");
        assert_eq!(slot.methods, fact.methods, "{label}: methods inherited");
        assert_eq!(
            slot.default_methods, fact.default_methods,
            "{label}: default methods inherited"
        );
        if slot.via.is_none() {
            assert_eq!(
                slot.position,
                (
                    fact.position.0.clone(),
                    fact.position.1,
                    fact.position.2,
                    None
                ),
                "{label}: direct slot position is the fact's"
            );
        }
    }
    for mount in &snap.mounts {
        assert!(
            mount.reasons.iter().all(|(_, r)| r != "mount_cycle"),
            "{label}: no mount_cycle on {:?}",
            mount.site
        );
    }
}

fn check(label: &str, sources: &[(&str, &str)], want: &Want) {
    let snap = collect_snapshots(&parsed(sources));
    assert_snapshots(label, sources, &snap, want);
}

// ---- the six matrix fixtures -------------------------------------------------------------------

const FA08: &str = include_str!("../../../../../tests/routes_matrix/fa08/app.py");
const FA09: &str = include_str!("../../../../../tests/routes_matrix/fa09/app.py");
const ET6_01: &str = include_str!("../../../../../tests/routes_matrix/et6-01/app.py");
const ES1_18: &str = include_str!("../../../../../tests/routes_matrix/es1-18/app.py");
const ES2_12: &str = include_str!("../../../../../tests/routes_matrix/es2-12/app.py");
const ES7_08: &str = include_str!("../../../../../tests/routes_matrix/es7-08/app.py");
const ES2_10: &str = include_str!("../../../../../tests/routes_matrix/es2-10/app.py");

const ROUTER: &str = "APIRouter(";

fn lit(s: &str) -> Prefix {
    Prefix::Literal(s.into())
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn fa08_want() -> Want {
    let items = id("items", ROUTER);
    let get = "@items.get(\"/items\")";
    Want {
        facts: Some(1),
        mounts: vec![
            wm(
                "app.include_router(items, prefix=\"/v1\")",
                app_id(),
                items.clone(),
                lit("/v1"),
                Ver::Complete(1),
                vec![wc("/v1/items", get, "14.0")],
            ),
            wm(
                "app.include_router(items, prefix=\"/v2\")",
                app_id(),
                items.clone(),
                lit("/v2"),
                Ver::Complete(1),
                vec![wc("/v2/items", get, "15.0")],
            ),
        ],
        seqs: vec![
            (items, strs(&["/items"])),
            (app_id(), strs(&["/v1/items", "/v2/items"])),
        ],
        counts: Some((2, 2, 2)),
        ..Want::default()
    }
}

#[test]
fn fa08_two_prefixes_one_child() {
    check("fa08", &[("app.py", FA08)], &fa08_want());
}

#[test]
fn fa09_nested_includes() {
    let (admin, reports) = (
        id("admin", "APIRouter(tags=[\"admin\"])"),
        id("reports", "APIRouter(tags=[\"reports\"])"),
    );
    let get = "@reports.get(\"/summary\")";
    let want = Want {
        facts: Some(1),
        mounts: vec![
            wm(
                "admin.include_router(reports, prefix=\"/reports\")",
                admin.clone(),
                reports.clone(),
                lit("/reports"),
                Ver::Complete(1),
                vec![wc("/reports/summary", get, "15.0")],
            ),
            wm(
                "app.include_router(admin, prefix=\"/admin\")",
                app_id(),
                admin.clone(),
                lit("/admin"),
                Ver::Complete(1),
                vec![wc("/admin/reports/summary", get, "15.0->16.0")],
            ),
        ],
        seqs: vec![
            (reports, strs(&["/summary"])),
            (admin, strs(&["/reports/summary"])),
            (app_id(), strs(&["/admin/reports/summary"])),
        ],
        counts: Some((2, 2, 1)),
        ..Want::default()
    };
    check("fa09", &[("app.py", FA09)], &want);
}

fn et6_01_want() -> Want {
    let router = id("router", ROUTER);
    Want {
        facts: Some(1),
        mounts: vec![
            wm(
                "app.include_router(router, prefix=\"/v1\")",
                app_id(),
                router.clone(),
                lit("/v1"),
                Ver::Complete(0),
                vec![],
            ),
            wm(
                "app.include_router(router, prefix=\"/v2\")",
                app_id(),
                router.clone(),
                lit("/v2"),
                Ver::Complete(1),
                vec![wc("/v2/items", "@router.get(\"/items\")", "11.0")],
            ),
        ],
        seqs: vec![
            (router, strs(&["/items"])),
            (app_id(), strs(&["/v2/items"])),
        ],
        counts: Some((2, 1, 1)),
        ..Want::default()
    }
}

#[test]
fn et6_01_include_before_registration() {
    check("et6-01", &[("app.py", ET6_01)], &et6_01_want());
}

fn es1_18_want() -> Want {
    let items = id("items", "APIRouter(tags=[\"items\"])");
    let mirror = id("mirror", "APIRouter(tags=[\"mirror\"])");
    let (get_items, get_health) = ("@items.get(\"/items\")", "@mirror.get(\"/health\")");
    Want {
        facts: Some(2),
        mounts: vec![
            wm(
                "mirror.include_router(items, prefix=\"/first\")",
                mirror.clone(),
                items.clone(),
                lit("/first"),
                Ver::Complete(1),
                vec![wc("/first/items", get_items, "15.0")],
            ),
            wm(
                "items.include_router(mirror, prefix=\"/mirror\")",
                items.clone(),
                mirror.clone(),
                lit("/mirror"),
                Ver::Complete(2),
                vec![
                    wc("/mirror/health", get_health, "16.0"),
                    wc("/mirror/first/items", get_items, "15.0->16.1"),
                ],
            ),
            wm(
                "app.include_router(items, prefix=\"/api\")",
                app_id(),
                items.clone(),
                lit("/api"),
                Ver::Complete(3),
                vec![
                    wc("/api/items", get_items, "17.0"),
                    wc("/api/mirror/health", get_health, "16.0->17.1"),
                    wc("/api/mirror/first/items", get_items, "15.0->16.1->17.2"),
                ],
            ),
        ],
        seqs: vec![
            (mirror, strs(&["/health", "/first/items"])),
            (
                items,
                strs(&["/items", "/mirror/health", "/mirror/first/items"]),
            ),
            (
                app_id(),
                strs(&[
                    "/api/items",
                    "/api/mirror/health",
                    "/api/mirror/first/items",
                ]),
            ),
        ],
        counts: Some((3, 6, 3)),
        ..Want::default()
    }
}

#[test]
fn es1_18_reciprocal_includes() {
    check("es1-18", &[("app.py", ES1_18)], &es1_18_want());
}

fn es2_12_want() -> Want {
    let feed = id("feed", "APIRouter(prefix=\"/feed\")");
    Want {
        facts: Some(1),
        mounts: vec![wm(
            "app.include_router(feed, prefix=\"/v2\")",
            app_id(),
            feed.clone(),
            lit("/v2"),
            Ver::Complete(1),
            vec![wc("/v2/feed", "@feed.get(\"\")", "10.0")],
        )],
        seqs: vec![(feed, strs(&["/feed"])), (app_id(), strs(&["/v2/feed"]))],
        counts: Some((1, 1, 1)),
        ..Want::default()
    }
}

#[test]
fn es2_12_empty_declaration_stores_router_path() {
    check("es2-12", &[("app.py", ES2_12)], &es2_12_want());
}

#[test]
fn es7_08_two_declarations_one_callback() {
    let router = id("router", "APIRouter(prefix=\"/reports\")");
    let add = "router.add_api_route(\"/daily\", daily, methods=[\"GET\"])";
    let want = Want {
        facts: Some(2),
        mounts: vec![
            wm(
                "app.include_router(router, prefix=\"/first\")",
                app_id(),
                router.clone(),
                lit("/first"),
                Ver::Complete(1),
                vec![wc("/first/reports/daily", add, "12.0")],
            ),
            wm(
                "app.include_router(router, prefix=\"/second\")",
                app_id(),
                router.clone(),
                lit("/second"),
                Ver::Complete(2),
                vec![
                    wc("/second/reports/daily", add, "14.0"),
                    wc("/second/reports/daily", add, "14.1").nth(1),
                ],
            ),
        ],
        seqs: vec![
            (router, strs(&["/reports/daily", "/reports/daily"])),
            (
                app_id(),
                strs(&[
                    "/first/reports/daily",
                    "/second/reports/daily",
                    "/second/reports/daily",
                ]),
            ),
        ],
        counts: Some((2, 3, 3)),
        ..Want::default()
    };
    check("es7-08", &[("app.py", ES7_08)], &want);
}

#[test]
fn es7_08_origins_are_distinct_registrations_of_one_callback() {
    let sources = [("app.py", ES7_08)];
    let snap = collect_snapshots(&parsed(&sources));
    let app = rid(&sources, &app_id());
    let slots = snap.seq(&app);
    assert_eq!(slots.len(), 3, "app sequence length");
    let lines: Vec<usize> = slots.iter().map(|s| s.origin.line).collect();
    assert_eq!(
        lines,
        [11, 11, 13],
        "origin lines in append order (line 11 vs line 13)"
    );
    assert_eq!(
        slots[1].callback, slots[2].callback,
        "both origins point at `daily`"
    );
    assert!(matches!(
        &slots[1].callback,
        Some(Cb::Resolved { start_line: 7, .. })
    ));
    // Origin 13 has zero copies at the first include.
    let first = &snap.mounts[0];
    assert!(
        mount_copies(&snap, first)
            .iter()
            .all(|s| s.origin.line == 11),
        "origin 13 absent at 12"
    );
}

#[test]
fn matrix_totals() {
    let fixtures = [
        ("fa08", FA08, 8usize),
        ("fa09", FA09, 0),
        ("et6-01", ET6_01, 0),
        ("es1-18", ES1_18, 0),
        ("es2-12", ES2_12, 0),
        ("es7-08", ES7_08, 0),
    ];
    let (mut facts, mut mounts, mut copies, mut app_copies) = (0, 0, 0, 0);
    for (_, source, _) in fixtures {
        let sources = [("app.py", source)];
        let snap = collect_snapshots(&parsed(&sources));
        let app = rid(&sources, &app_id());
        facts += snap.facts.len();
        mounts += snap.mounts.len();
        copies += snap.copies().len();
        app_copies += snap.seq(&app).iter().filter(|s| s.via.is_some()).count();
        assert!(
            snap.rejections.is_empty() && snap.stops.is_empty(),
            "zero rejections and truncations"
        );
        assert!(
            snap.mounts.iter().all(|m| m.reasons.is_empty()),
            "zero refusals"
        );
        assert!(snap
            .sequences
            .values()
            .flatten()
            .all(|s| s.protocol == Protocol::Http));
    }
    assert_eq!(
        (facts, mounts, copies, app_copies),
        (8, 12, 15, 11),
        "direct origins, mounts, copies, app copies"
    );
}

// ---- cp1 controls: pass on the base and after ----------------------------------------------------

#[test]
fn cp1_control_the_six_fixtures_keep_their_leaf_facts() {
    for (label, source, facts) in [
        ("fa08", FA08, 1usize),
        ("fa09", FA09, 1),
        ("et6-01", ET6_01, 1),
        ("es1-18", ES1_18, 2),
        ("es2-12", ES2_12, 1),
        ("es7-08", ES7_08, 2),
    ] {
        let got = run(&[("app.py", source)]);
        assert_counts(label, &got, (facts, facts, facts));
        let snap = collect_snapshots(&parsed(&[("app.py", source)]));
        assert_eq!(
            snap.facts.len(),
            facts,
            "{label}: collector facts equal the cp1 producer's"
        );
    }
    let got = run(&[("app.py", ES2_12)]);
    assert_eq!(
        got.facts[0].path.as_ref().unwrap().literal.as_deref(),
        Some(""),
        "es2-12 declares the empty path"
    );
    let es7 = run(&[("app.py", ES7_08)]);
    assert_eq!(
        es7.facts[0].callback, es7.facts[1].callback,
        "es7-08: one callback, two facts"
    );
    assert_ne!(es7.facts[0].site, es7.facts[1].site);
}

#[test]
fn cp1_control_registration_facts_of_the_controls() {
    let reciprocal = run(&[("app.py", ES1_18)]);
    assert_eq!(reciprocal.facts.len(), 2);
    let preflight =
        format!("{R}r.add_api_route('/ok', h)\nr.add_api_route('', h)\napp.include_router(r)\n");
    let got = run(&[("app.py", preflight.as_str())]);
    assert_counts("preflight", &got, (2, 2, 2));
    let late = format!("{ET6_01}\n@router.get('/late')\ndef late(): pass\n");
    assert_counts("late", &run(&[("app.py", late.as_str())]), (2, 2, 2));
}

#[test]
fn snapshot_fixtures_publish_origins_and_rooted_copies() {
    for (label, source, origins, mounts, full) in [
        ("fa08", FA08, 1, 2, &["/v1/items", "/v2/items"][..]),
        ("fa09", FA09, 1, 2, &["/admin/reports/summary"][..]),
        ("et6-01", ET6_01, 1, 2, &["/v2/items"][..]),
        (
            "es1-18",
            ES1_18,
            2,
            3,
            &[
                "/api/items",
                "/api/mirror/first/items",
                "/api/mirror/health",
            ][..],
        ),
        ("es2-12", ES2_12, 1, 1, &["/v2/feed"][..]),
        (
            "es7-08",
            ES7_08,
            2,
            2,
            &[
                "/first/reports/daily",
                "/second/reports/daily",
                "/second/reports/daily",
            ][..],
        ),
        (
            "es2-10",
            ES2_10,
            2,
            1,
            &["/v2/feed/status", "/v2/feed/status"][..],
        ),
    ] {
        let files = parsed(&[("app.py", source)]);
        let table = routes(
            &files,
            &CallGraph::empty(),
            &ManifestSnapshot::default(),
            None,
        )
        .unwrap();
        assert_eq!(
            table.routes().len(),
            origins,
            "{label}: FastAPI source rows"
        );
        let mut paths = Vec::new();
        for row in table.routes() {
            assert_eq!(row.framework, Framework::FastApi, "{label}");
            for exposure in &row.paths {
                if let ExposureStatus::Full { value } = &exposure.status {
                    assert_eq!(exposure.root.as_ref().unwrap().binding, "app", "{label}");
                    paths.push(value.as_str());
                }
            }
        }
        paths.sort_unstable();
        assert_eq!(paths, full, "{label}: rooted copies");
        assert_eq!(
            serde_json::to_value(table.summary()).unwrap(),
            json!({"enabled_adapters": ["fastapi", "flask"], "registrations": origins,
                "proven": origins, "unproven": 0, "candidates": 0, "mounts": mounts,
                "failed_roots": [], "diagnostics": []}),
            "{label}: summary"
        );
    }
}

// ---- focused in-memory controls -------------------------------------------------------------------

const B: &str = "from fastapi import APIRouter, FastAPI\napp = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n";
const R: &str = "from fastapi import APIRouter, FastAPI\napp = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\nr = APIRouter()\ndef h(): pass\n";

fn swap_last_two(source: &str) -> String {
    let mut lines: Vec<&str> = source.lines().collect();
    let n = lines.len();
    lines.swap(n - 2, n - 1);
    format!("{}\n", lines.join("\n"))
}

#[test]
fn reverse_sibling_includes() {
    let source = swap_last_two(FA08);
    let items = id("items", ROUTER);
    let get = "@items.get(\"/items\")";
    let want = Want {
        facts: Some(1),
        mounts: vec![
            wm(
                "app.include_router(items, prefix=\"/v2\")",
                app_id(),
                items.clone(),
                lit("/v2"),
                Ver::Complete(1),
                vec![wc("/v2/items", get, "14.0")],
            ),
            wm(
                "app.include_router(items, prefix=\"/v1\")",
                app_id(),
                items.clone(),
                lit("/v1"),
                Ver::Complete(1),
                vec![wc("/v1/items", get, "15.0")],
            ),
        ],
        seqs: vec![(app_id(), strs(&["/v2/items", "/v1/items"]))],
        counts: Some((2, 2, 2)),
        ..Want::default()
    };
    check("fa08 reversed", &[("app.py", source.as_str())], &want);
}

#[test]
fn reverse_nested_includes() {
    let source = swap_last_two(FA09);
    let (admin, reports) = (
        id("admin", "APIRouter(tags=[\"admin\"])"),
        id("reports", "APIRouter(tags=[\"reports\"])"),
    );
    let want = Want {
        facts: Some(1),
        mounts: vec![
            // The app reads admin while it is still empty; the later copy never enters that version.
            wm(
                "app.include_router(admin, prefix=\"/admin\")",
                app_id(),
                admin.clone(),
                lit("/admin"),
                Ver::Complete(0),
                vec![],
            ),
            wm(
                "admin.include_router(reports, prefix=\"/reports\")",
                admin.clone(),
                reports.clone(),
                lit("/reports"),
                Ver::Complete(1),
                vec![wc("/reports/summary", "@reports.get(\"/summary\")", "16.0")],
            ),
        ],
        seqs: vec![(admin, strs(&["/reports/summary"])), (app_id(), vec![])],
        counts: Some((2, 1, 0)),
        ..Want::default()
    };
    check("fa09 reversed", &[("app.py", source.as_str())], &want);
}

#[test]
fn repeat_same_prefix_keeps_both_occurrences() {
    let source = FA08.replace("\"/v2\"", "\"/v1\"");
    let items = id("items", ROUTER);
    let get = "@items.get(\"/items\")";
    let text = "app.include_router(items, prefix=\"/v1\")";
    let want = Want {
        facts: Some(1),
        mounts: vec![
            wm(
                text,
                app_id(),
                items.clone(),
                lit("/v1"),
                Ver::Complete(1),
                vec![wc("/v1/items", get, "14.0")],
            ),
            wm(
                text,
                app_id(),
                items,
                lit("/v1"),
                Ver::Complete(1),
                vec![wc("/v1/items", get, "15.0")],
            )
            .nth(1),
        ],
        seqs: vec![(app_id(), strs(&["/v1/items", "/v1/items"]))],
        counts: Some((2, 2, 2)),
        ..Want::default()
    };
    let sources = [("app.py", source.as_str())];
    check("fa08 repeated prefix", &sources, &want);
    let snap = collect_snapshots(&parsed(&sources));
    let app = rid(&sources, &app_id());
    let positions: Vec<_> = snap.seq(&app).iter().map(|s| s.index).collect();
    assert_eq!(positions, [0, 1], "app positions");
    assert_ne!(
        snap.seq(&app)[0].via.as_ref().unwrap().site,
        snap.seq(&app)[1].via.as_ref().unwrap().site
    );
}

fn depth_source(path: &str, depth: usize) -> String {
    let mut s = format!("{B}leaf = APIRouter(prefix='/items')\nmid = APIRouter(prefix='/mid')\n");
    if depth == 3 {
        s += "outer = APIRouter(prefix='/outer')\n";
    }
    s += &format!("@leaf.get('{path}')\ndef h(): pass\n");
    s += "mid.include_router(router=leaf, prefix='/v1', tags=['t'], dependencies=[])\n";
    if depth == 3 {
        s += "outer.include_router(mid, prefix='/v2')\napp.include_router(outer, prefix='/api')\n";
    } else {
        s += "app.include_router(mid, prefix='/api')\n";
    }
    s
}

#[test]
fn depths_two_and_three_compose_verbatim() {
    for path in ["", "/", "//x"] {
        for depth in [2usize, 3] {
            let source = depth_source(path, depth);
            let line = |text: &str| source[..source.find(text).unwrap()].matches('\n').count() + 1;
            let (leaf, mid) = (
                id("leaf", "APIRouter(prefix='/items')"),
                id("mid", "APIRouter(prefix='/mid')"),
            );
            let origin = format!("@leaf.get('{path}')");
            let l1 = line("mid.include_router(");
            let mut mounts = vec![wm(
                "mid.include_router(router=leaf, prefix='/v1', tags=['t'], dependencies=[])",
                mid.clone(),
                leaf.clone(),
                lit("/v1"),
                Ver::Complete(1),
                vec![wc(
                    &format!("/mid/v1/items{path}"),
                    &origin,
                    &format!("{l1}.0"),
                )],
            )];
            let (copies, app_seq);
            if depth == 2 {
                let l2 = line("app.include_router(");
                mounts.push(wm(
                    "app.include_router(mid, prefix='/api')",
                    app_id(),
                    mid.clone(),
                    lit("/api"),
                    Ver::Complete(1),
                    vec![wc(
                        &format!("/api/mid/v1/items{path}"),
                        &origin,
                        &format!("{l1}.0->{l2}.0"),
                    )],
                ));
                (copies, app_seq) = (2, format!("/api/mid/v1/items{path}"));
            } else {
                let outer = id("outer", "APIRouter(prefix='/outer')");
                let (l2, l3) = (line("outer.include_router("), line("app.include_router("));
                mounts.push(wm(
                    "outer.include_router(mid, prefix='/v2')",
                    outer.clone(),
                    mid.clone(),
                    lit("/v2"),
                    Ver::Complete(1),
                    vec![wc(
                        &format!("/outer/v2/mid/v1/items{path}"),
                        &origin,
                        &format!("{l1}.0->{l2}.0"),
                    )],
                ));
                mounts.push(wm(
                    "app.include_router(outer, prefix='/api')",
                    app_id(),
                    outer,
                    lit("/api"),
                    Ver::Complete(1),
                    vec![wc(
                        &format!("/api/outer/v2/mid/v1/items{path}"),
                        &origin,
                        &format!("{l1}.0->{l2}.0->{l3}.0"),
                    )],
                ));
                (copies, app_seq) = (3, format!("/api/outer/v2/mid/v1/items{path}"));
            }
            let want = Want {
                facts: Some(1),
                mounts,
                seqs: vec![
                    (leaf, vec![format!("/items{path}")]),
                    (app_id(), vec![app_seq]),
                ],
                counts: Some((copies, copies, 1)),
                ..Want::default()
            };
            check(
                &format!("depth {depth} path {path:?}"),
                &[("app.py", source.as_str())],
                &want,
            );
        }
    }
}

#[test]
fn empty_include_is_a_complete_empty_version() {
    for (include, prefix) in [
        ("app.include_router(r)", Prefix::Absent),
        ("app.include_router(r, prefix='')", lit("")),
    ] {
        let source = format!("{R}{include}\n");
        let want = Want {
            facts: Some(0),
            mounts: vec![wm(
                include,
                app_id(),
                id("r", ROUTER),
                prefix,
                Ver::Complete(0),
                vec![],
            )],
            seqs: vec![(app_id(), vec![])],
            counts: Some((1, 0, 0)),
            ..Want::default()
        };
        check(include, &[("app.py", source.as_str())], &want);
    }
}

#[test]
fn invalid_prefixes_reject_the_local_app() {
    let rejected = |label: &str, source: String, include: &str, site: &str, mounts: Vec<Wm>| {
        let want = Want {
            facts: None,
            mounts,
            rejections: vec![Wr {
                site: (site.into(), 0),
                app: Some(app_id()),
                reason: "unsupported_registration".into(),
            }],
            counts: Some((1, 0, 0)),
            ..Want::default()
        };
        let _ = include;
        check(label, &[("app.py", source.as_str())], &want);
    };
    let feed = id("feed", "APIRouter(prefix=\"/feed\")");
    for bad in ["v2", "/v2/"] {
        let source = ES2_12.replace("\"/v2\"", &format!("\"{bad}\""));
        let text = format!("app.include_router(feed, prefix=\"{bad}\")");
        let mount = wm(
            &text,
            app_id(),
            feed.clone(),
            lit(bad),
            Ver::Unchecked,
            vec![],
        );
        rejected(
            &format!("es2-12 prefix {bad}"),
            source.clone(),
            &text,
            &text,
            vec![mount],
        );
        assert_eq!(
            run(&[("app.py", source.as_str())]).facts.len(),
            1,
            "{bad}: the leaf fact survives (control)"
        );
    }
    let source = format!("{R}app.include_router(r, prefix='/')\n");
    let mount = wm(
        "app.include_router(r, prefix='/')",
        app_id(),
        id("r", ROUTER),
        lit("/"),
        Ver::Unchecked,
        vec![],
    );
    rejected(
        "empty child, slash prefix",
        source,
        "",
        "app.include_router(r, prefix='/')",
        vec![mount],
    );
    // Constructor prefix with a trailing slash: the rejection points at the constructor call.
    let source = ES2_12.replace("prefix=\"/feed\"", "prefix=\"/feed/\"");
    let feed = id("feed", "APIRouter(prefix=\"/feed/\")");
    let mount = wm(
        "app.include_router(feed, prefix=\"/v2\")",
        app_id(),
        feed,
        lit("/v2"),
        Ver::Unchecked,
        vec![],
    );
    rejected(
        "constructor slash",
        source.clone(),
        "",
        "APIRouter(prefix=\"/feed/\")",
        vec![mount],
    );
    assert_eq!(
        run(&[("app.py", source.as_str())]).facts.len(),
        1,
        "constructor variant keeps its leaf fact (control)"
    );
}

#[test]
fn empty_path_preflight_rejects_before_copying() {
    let body = "r.add_api_route('/ok', h)\nr.add_api_route('', h)\n";
    let source = format!("{R}{body}app.include_router(r)\n");
    let r = id("r", ROUTER);
    let want = Want {
        facts: Some(2),
        mounts: vec![wm(
            "app.include_router(r)",
            app_id(),
            r.clone(),
            Prefix::Absent,
            Ver::Complete(2),
            vec![],
        )
        .reason("registration", "unsupported_registration")],
        seqs: vec![(app_id(), vec![])],
        rejections: vec![Wr {
            site: ("app.include_router(r)".into(), 0),
            app: Some(app_id()),
            reason: "unsupported_registration".into(),
        }],
        counts: Some((1, 0, 0)),
        ..Want::default()
    };
    let sources = [("app.py", source.as_str())];
    check("empty path, absent prefix", &sources, &want);

    let source = format!("{R}{body}app.include_router(r, prefix='/api')\n");
    let mount = wm(
        "app.include_router(r, prefix='/api')",
        app_id(),
        r.clone(),
        lit("/api"),
        Ver::Complete(2),
        vec![
            wc("/api/ok", "r.add_api_route('/ok', h)", "7.0"),
            wc("/api", "r.add_api_route('', h)", "7.1"),
        ],
    );
    let want = Want {
        facts: Some(2),
        mounts: vec![mount],
        seqs: vec![
            (r, strs(&["/ok", ""])),
            (app_id(), strs(&["/api/ok", "/api"])),
        ],
        counts: Some((1, 2, 2)),
        ..Want::default()
    };
    let sources = [("app.py", source.as_str())];
    check("empty path, control prefix", &sources, &want);
    // Both callbacks resolve to the preceding `h` (cp1 facts and every copy).
    let snap = collect_snapshots(&parsed(&sources));
    let h = source.find("def h()").unwrap();
    for fact in &snap.facts {
        assert!(
            matches!(&fact.callback, Some(Cb::Resolved { name, start_byte, .. }) if name == "h" && *start_byte == h),
            "{:?}",
            fact.callback
        );
    }
}

#[test]
fn late_child_registration_is_cut_off() {
    let source = format!("{ET6_01}\n@router.get('/late')\ndef late(): pass\n");
    let router = id("router", ROUTER);
    let want = Want {
        facts: Some(2),
        mounts: vec![
            wm(
                "app.include_router(router, prefix=\"/v1\")",
                app_id(),
                router.clone(),
                lit("/v1"),
                Ver::Complete(0),
                vec![],
            ),
            wm(
                "app.include_router(router, prefix=\"/v2\")",
                app_id(),
                router.clone(),
                lit("/v2"),
                Ver::Complete(1),
                vec![wc("/v2/items", "@router.get(\"/items\")", "11.0")],
            ),
        ],
        seqs: vec![
            (router, strs(&["/items", "/late"])),
            (app_id(), strs(&["/v2/items"])),
        ],
        counts: Some((2, 1, 1)),
        ..Want::default()
    };
    check("et6-01 late", &[("app.py", source.as_str())], &want);
}

#[test]
fn reciprocal_cutoffs_and_chains_are_pinned_apart() {
    let sources = [("app.py", ES1_18)];
    let snap = collect_snapshots(&parsed(&sources));
    let cutoffs: Vec<_> = snap
        .mounts
        .iter()
        .map(|m| m.version.as_ref().map(|v| (v.len, v.complete)))
        .collect();
    assert_eq!(
        cutoffs,
        [Some((1, true)), Some((2, true)), Some((3, true))],
        "child cutoffs"
    );
    let per_mount: Vec<usize> = snap
        .mounts
        .iter()
        .map(|m| mount_copies(&snap, m).len())
        .collect();
    assert_eq!(per_mount, [1, 2, 3], "per-mount copies");
    let app = rid(&sources, &app_id());
    let chains: Vec<String> = snap.seq(&app).iter().map(|s| snap.chain(s)).collect();
    assert_eq!(
        chains,
        ["17.0", "16.0->17.1", "15.0->16.1->17.2"],
        "app chains"
    );
    let origin7 = snap.copies().iter().filter(|s| s.origin.line == 7).count();
    let origin11 = snap.copies().iter().filter(|s| s.origin.line == 11).count();
    assert_eq!(
        (origin7, origin11),
        (4, 2),
        "copies per origin across all levels"
    );
    assert!(
        snap.mounts.iter().all(|m| m.reasons.is_empty()),
        "no mount_cycle"
    );
}

#[test]
fn protocol_and_parent_order() {
    let source = format!("{ES2_10}app.add_api_route('/after', describe)\n");
    let sources = [("app.py", source.as_str())];
    let snap = collect_snapshots(&parsed(&sources));
    let feed = id("feed", "APIRouter(prefix=\"/feed\")");
    let want = Want {
        facts: Some(3),
        mounts: vec![wm(
            "app.include_router(feed, prefix=\"/v2\")",
            app_id(),
            feed,
            lit("/v2"),
            Ver::Complete(2),
            vec![
                wc(
                    "/v2/feed/status",
                    "feed.add_api_route(\"/status\", describe, methods=[\"GET\"])",
                    "15.0",
                ),
                wc(
                    "/v2/feed/status",
                    "feed.add_api_websocket_route(path=\"/status\", endpoint=stream)",
                    "15.1",
                ),
            ],
        )],
        seqs: vec![(
            app_id(),
            strs(&["/v2/feed/status", "/v2/feed/status", "/after"]),
        )],
        counts: Some((1, 2, 2)),
        ..Want::default()
    };
    assert_snapshots("es2-10 + after", &sources, &snap, &want);
    let app = rid(&sources, &app_id());
    let slots = snap.seq(&app);
    let shape: Vec<_> = slots
        .iter()
        .map(|s| (s.protocol, s.methods.clone(), s.default_methods.clone()))
        .collect();
    assert_eq!(
        shape,
        [
            (Protocol::Http, Some(MethodSet::known(["GET"])), None),
            (Protocol::Websocket, None, None),
            (Protocol::Http, None, Some(MethodSet::known(["GET"]))),
        ],
        "explicit GET, WS with null methods, direct default GET"
    );
    assert!(
        slots[2].via.is_none() && slots[2].position.3.is_none(),
        "the direct app slot is not a copy"
    );
    assert!(matches!(&slots[2].callback, Some(Cb::Resolved { name, .. }) if name == "describe"));
}

#[test]
fn withheld_children_keep_a_mount_and_no_copies() {
    let one = |label: &str, source: String, mount: Wm| {
        let want = Want {
            mounts: vec![mount],
            counts: Some((1, 0, 0)),
            ..Want::default()
        };
        check(label, &[("app.py", source.as_str())], &want);
    };
    one(
        "missing child",
        format!("{R}app.include_router(missing)\n"),
        wm(
            "app.include_router(missing)",
            app_id(),
            app_id(),
            Prefix::Absent,
            Ver::Unchecked,
            vec![],
        )
        .no_child()
        .reason("child", "mount_child_unproven"),
    );
    one(
        "variable prefix",
        format!("{R}app.include_router(r, prefix=P)\n"),
        wm(
            "app.include_router(r, prefix=P)",
            app_id(),
            id("r", ROUTER),
            Prefix::Unevaluated("P".into()),
            Ver::Unchecked,
            vec![],
        )
        .reason("prefix", "variable_prefix"),
    );
    // Cross-file: owner.py defines the child; the replayed import writes nothing on it (F1 amended).
    let owner = "from fastapi import APIRouter\nr = APIRouter()\n@r.get('/x')\ndef h(): pass\n";
    for (import, include) in [
        ("from owner import r", "app.include_router(r)"),
        ("import owner", "app.include_router(owner.r)"),
    ] {
        let source = format!("{B}{import}\n{include}\n");
        let sources = [("owner.py", owner), ("app.py", source.as_str())];
        let child: Id = ("owner.py".into(), "r".into(), ("APIRouter()".into(), 0));
        let mount = wm(
            include,
            app_id(),
            child,
            Prefix::Absent,
            Ver::Complete(1),
            vec![wc("/x", "@r.get('/x')", "4.0").in_file("owner.py")],
        );
        // DESIGN 12.8 F1 (amended): a replayed in-repo import that writes nothing on the router is transparent.
        let want = Want {
            mounts: vec![mount],
            counts: Some((1, 1, 1)),
            ..Want::default()
        };
        let snap = collect_snapshots(&parsed(&sources));
        assert_snapshots(&format!("{import}"), &sources, &snap, &want);
    }
}

#[test]
fn unscheduled_effect_on_a_local_child() {
    let source = format!("{R}import augment\napp.include_router(r)\n");
    let augment = "from app import r\ndef extra(): pass\nr.add_api_route('/extra', extra)\n";
    let sources = [("app.py", source.as_str()), ("augment.py", augment)];
    let mount = wm(
        "app.include_router(r)",
        app_id(),
        id("r", ROUTER),
        Prefix::Absent,
        Ver::NotComplete,
        vec![],
    )
    .reason("setup", "setup_order_unproven");
    let want = Want {
        mounts: vec![mount],
        counts: Some((1, 0, 0)),
        ..Want::default()
    };
    let snap = collect_snapshots(&parsed(&sources));
    assert_snapshots("augment", &sources, &snap, &want);
}

#[test]
fn guard_and_argument_refusals() {
    let base = format!("{R}r.add_api_route('/x', h)\n");
    let r = id("r", ROUTER);
    let cases = [
        (
            "guarded",
            format!("{base}if enabled:\n    app.include_router(r)\n"),
            "app.include_router(r)",
            Some("enabled"),
            "setup",
            "setup_guard_unproven",
        ),
        (
            "duplicate child",
            format!("{base}app.include_router(r, router=r)\n"),
            "app.include_router(r, router=r)",
            None,
            "registration",
            "unsupported_registration",
        ),
    ];
    for (label, source, include, guard, role, reason) in cases {
        let mut mount = wm(
            include,
            app_id(),
            r.clone(),
            Prefix::Absent,
            Ver::Unchecked,
            vec![],
        )
        .reason(role, reason);
        mount.guard = guard.map(Into::into);
        // DESIGN 12.2/12.3: `router=` duplicates the first positional, a proved native
        // TypeError at the include site, so the local app is a FailedRoot.
        let rejections = if label == "duplicate child" {
            vec![Wr {
                site: (include.into(), 0),
                app: Some(app_id()),
                reason: "unsupported_registration".into(),
            }]
        } else {
            vec![]
        };
        let want = Want {
            mounts: vec![mount],
            rejections,
            counts: Some((1, 0, 0)),
            ..Want::default()
        };
        check(label, &[("app.py", source.as_str())], &want);
    }
    // Self-include is outside the model: a refusal, never a proved native rejection.
    let source = format!("{base}r.include_router(r)\n");
    let mount = wm(
        "r.include_router(r)",
        r.clone(),
        r.clone(),
        Prefix::Absent,
        Ver::Unchecked,
        vec![],
    )
    .reason("registration", "unsupported_registration");
    let want = Want {
        mounts: vec![mount],
        counts: Some((1, 0, 0)),
        ..Want::default()
    };
    check("self include", &[("app.py", source.as_str())], &want);
}

#[test]
fn bounded_expansion_truncates_the_second_mount() {
    let sources = [("app.py", FA08)];
    let snap = collect_snapshots_limited(&parsed(&sources), 1);
    let items = id("items", ROUTER);
    let want = Want {
        facts: Some(1),
        mounts: vec![
            wm(
                "app.include_router(items, prefix=\"/v1\")",
                app_id(),
                items.clone(),
                lit("/v1"),
                Ver::Complete(1),
                vec![wc("/v1/items", "@items.get(\"/items\")", "14.0")],
            ),
            wm(
                "app.include_router(items, prefix=\"/v2\")",
                app_id(),
                items,
                lit("/v2"),
                Ver::Complete(1),
                vec![],
            ),
        ],
        seqs: vec![(app_id(), strs(&["/v1/items"]))],
        stops: vec![Ws {
            owner: app_id(),
            index: 1,
            site: ("app.include_router(items, prefix=\"/v2\")".into(), 0),
        }],
        counts: Some((2, 1, 1)),
        ..Want::default()
    };
    assert_snapshots("fa08 limit 1", &sources, &snap, &want);
}

mod census;
mod cross_module;
