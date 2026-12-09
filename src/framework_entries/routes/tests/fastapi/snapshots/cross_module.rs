//! FastAPI checkpoint 2b PR 1 (option O-A) tests: a child router allocated in another module is
//! copied when the root schedule proves the child's whole history before the include.
//!
//! Every positive row here is RED on main: today any child allocated in another file is a
//! mount with `setup_order_unproven` and no copies. Rows that only refuse are controls that must
//! stay green. Counts quote `.pr1/YIELD.md` (27 census applications; 286 non-test mounts, 148
//! of them cross-module direct children).
//!
//! The helpers live here (children see them); the rows are split by theme:
//! `forms` (admitted import spellings), `order` (order cases, L15, L30, shared children),
//! `limits` (L16, the constructor gap, controls that stay refused).
use super::*;

mod coverage;
mod fold_initializer;
mod fold_path;
mod fold_positions;
mod forms;
mod limits;
mod oa_ruling;
mod order;

const HDR: &str = "from fastapi import APIRouter, FastAPI\n";
const APP_NEW: &str = "app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)\n";
const CHILD: &str =
    "from fastapi import APIRouter\nrouter = APIRouter()\n\n@router.get(\"/x\")\ndef x(): pass\n";
const GET_X: &str = "@router.get(\"/x\")";

fn owner_in(
    sources: &[(&str, &str)],
    file: &str,
    binding: &str,
    ctor: &str,
    nth: usize,
) -> RouterId {
    router_id(sources, (file, binding, (ctor, nth)))
}

fn app_in(sources: &[(&str, &str)], file: &str) -> RouterId {
    owner_in(sources, file, "app", APP_CTOR, 0)
}

fn child_in(sources: &[(&str, &str)], file: &str) -> RouterId {
    owner_in(sources, file, "router", "APIRouter()", 0)
}

/// An expected copy: installed path, the file and text of the origin registration, and the chain.
struct Copy {
    path: String,
    file: String,
    origin: String,
    chain: String,
}

fn copy(path: &str, file: &str, origin: &str, chain: String) -> Copy {
    Copy {
        path: path.into(),
        file: file.into(),
        origin: origin.into(),
        chain,
    }
}

/// The 1-based line of the first occurrence of `text` in `file`.
fn line_of(sources: &[(&str, &str)], file: &str, text: &str) -> usize {
    line_at(sources, file, byte_of(sources, file, (text, 0)))
}

fn mount_of<'a>(
    snap: &'a Snapshots,
    sources: &[(&str, &str)],
    file: &str,
    include: &str,
) -> &'a Mount {
    let site = site_of(sources, file, (include, 0));
    let found: Vec<_> = snap.mounts.iter().filter(|m| m.site == site).collect();
    assert_eq!(
        found.len(),
        1,
        "expected exactly one mount record at {include:?} in {file}, got {} of {}: {:?}",
        found.len(),
        snap.mounts.len(),
        snap.mounts.iter().map(|m| &m.site).collect::<Vec<_>>()
    );
    found[0]
}

/// A mount copied in order: no refusal, the parent and child as certified, the literal prefix,
/// a complete version of `copies.len()` slots, and each copy's path, origin, chain and position.
#[track_caller]
fn assert_copied(
    label: &str,
    sources: &[(&str, &str)],
    snap: &Snapshots,
    (file, include): (&str, &str),
    (parent, child): (RouterId, RouterId),
    prefix: Prefix,
    copies: &[Copy],
) {
    let mount = mount_of(snap, sources, file, include);
    assert_eq!(
        mount.reasons,
        vec![],
        "{label}: no refusal on a copied mount"
    );
    assert_eq!(mount.guard, None, "{label}: guard");
    assert_eq!(mount.parent, Some(parent), "{label}: parent");
    assert_eq!(mount.child, Some(child.clone()), "{label}: child");
    assert_eq!(mount.prefix, prefix, "{label}: include prefix");
    assert_eq!(
        mount
            .version
            .as_ref()
            .map(|v| (v.allocation.clone(), v.len, v.complete, v.stop.clone())),
        Some((child, copies.len(), true, None)),
        "{label}: observed child version"
    );
    let got = mount_copies(snap, mount);
    assert_eq!(got.len(), copies.len(), "{label}: copies of this mount");
    for (k, (slot, want)) in got.iter().zip(copies).enumerate() {
        let at = format!("{label}: copy[{k}]");
        assert_eq!(slot.stored_path, want.path, "{at}: installed path");
        assert_eq!(
            slot.origin,
            site_of(sources, &want.file, (&want.origin, 0)),
            "{at}: origin registration"
        );
        assert_eq!(snap.chain(slot), want.chain, "{at}: chain, origin outward");
        assert_eq!(
            slot.position,
            (file.to_owned(), mount.site.start_byte, 0, Some(k)),
            "{at}: position (parent file, include statement, 0, copy ordinal)"
        );
    }
}

/// A refused mount: exactly `reasons` (role, wire reason), the child as given, no copy and no
/// complete version.
#[track_caller]
fn assert_refused(
    label: &str,
    sources: &[(&str, &str)],
    snap: &Snapshots,
    (file, include): (&str, &str),
    child: Option<RouterId>,
    reasons: &[(&str, &str)],
) {
    let mount = mount_of(snap, sources, file, include);
    let mut got: Vec<_> = mount
        .reasons
        .iter()
        .map(|(r, w)| (r.to_string(), w.clone()))
        .collect();
    let mut want: Vec<_> = reasons
        .iter()
        .map(|(r, w)| (r.to_string(), w.to_string()))
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want, "{label}: refusal reasons by role");
    assert_eq!(mount.child, child, "{label}: child");
    assert!(
        mount.version.as_ref().is_none_or(|v| !v.complete),
        "{label}: no complete version after a refusal: {:?}",
        mount.version
    );
    assert_eq!(
        mount_copies(snap, mount).len(),
        0,
        "{label}: a refused mount copies nothing"
    );
}

fn run_snapshots(sources: &[(&str, &str)]) -> Snapshots {
    collect_snapshots(&parsed(sources))
}

/// The common one-mount fixture: `entry` allocates the app and ends with `include`; the rest are
/// the other modules. The child's one route `/x` is copied under `/v1`.
#[track_caller]
fn assert_one_copy(
    label: &str,
    files: &[(&str, &str)],
    entry: &str,
    include: &str,
    child_file: &str,
) {
    let sources = files.to_vec();
    let snap = run_snapshots(&sources);
    let line = line_of(&sources, entry, include);
    assert_copied(
        label,
        &sources,
        &snap,
        (entry, include),
        (app_in(&sources, entry), child_in(&sources, child_file)),
        Prefix::Literal("/v1".into()),
        &[copy("/v1/x", child_file, GET_X, format!("{line}.0"))],
    );
    assert_eq!(
        paths(&snap, &app_in(&sources, entry)),
        strs(&["/v1/x"]),
        "{label}: the app's ordered sequence"
    );
    assert_eq!(snap.copies().len(), 1, "{label}: one copy in all");
}
