//! C6 of the alias certificate: the routes a package name opens beside the alias.
//!
//! When a repository package has the name, certificate P (`identity.rs`) says whether an install
//! links to it. A manifest above the importer that declares the name without that proof, an
//! unknown package manager included, may install a registry copy: the alias refuses. A name no
//! manifest declares keeps the edge unless a copy stands in a `node_modules` in reach: nothing
//! names another file.
use super::super::super::paths_syntax::{dir, norm};
use super::super::configs::Effective;
use super::super::external::{installed, package_name};
use super::super::manifest::{join, RouteInventory};
use super::super::{identity, UnknownReason};
use super::candidate::{meets, Meets, Occupancy};
use serde_json::Value;

/// Name and subpath of a specifier read as a package: the first segment, or two after `@`.
pub(in super::super) fn split(spec: &str) -> (&str, &str) {
    let mut ends = spec.match_indices('/').map(|(i, _)| i);
    let end = if spec.starts_with('@') {
        ends.nth(1)
    } else {
        ends.next()
    };
    end.map_or((spec, ""), |i| (&spec[..i], &spec[i + 1..]))
}

fn strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        Value::Object(o) => o.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// The capture of a one-star `pattern` in `key`.
fn capture<'k>(pattern: &str, key: &'k str) -> Option<&'k str> {
    let (pre, post) = pattern.split_once('*')?;
    let fits = !post.contains('*') && key.len() >= pre.len() + post.len();
    (fits && key.starts_with(pre) && key.ends_with(post))
        .then(|| &key[pre.len()..key.len() - post.len()])
}

/// Every string below the `exports` keys that match `sub`, under all conditions.
fn exports_leaves(exports: &Value, sub: &str) -> Vec<String> {
    let mut out = Vec::new();
    let map = exports
        .as_object()
        .filter(|m| m.keys().any(|k| k.starts_with('.')));
    let Some(map) = map else {
        if sub.is_empty() {
            strings(exports, &mut out);
        }
        return out;
    };
    let key = if sub.is_empty() {
        ".".to_owned()
    } else {
        format!("./{sub}")
    };
    for (k, v) in map {
        let mut leaves = Vec::new();
        strings(v, &mut leaves);
        if *k == key {
            out.extend(leaves);
        } else if let Some(c) = capture(k, &key) {
            out.extend(leaves.iter().map(|l| l.replace('*', c)));
        } else if let Some(rest) = k
            .ends_with('/')
            .then(|| key.strip_prefix(k.as_str()))
            .flatten()
        {
            out.extend(leaves.iter().map(|l| format!("{l}{rest}")));
        }
    }
    out
}

/// Every manifest leaf for `sub`: `exports`, the entry fields, the plain subpath, `index` when
/// `main` is missing or names nothing (`absent`), and what each `typesVersions` range redirects
/// them to.
fn leaves(pkg: &Value, sub: &str, absent: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = pkg
        .get("exports")
        .map(|e| exports_leaves(e, sub))
        .unwrap_or_default();
    if sub.is_empty() {
        let field = |k: &str| pkg.get(k).and_then(Value::as_str).map(str::to_owned);
        out.extend(
            ["main", "module", "types", "typings", "source", "browser"]
                .iter()
                .filter_map(|k| field(k)),
        );
        if field("main").is_none_or(|m| absent(&m)) {
            out.push("index".to_owned());
        }
    } else {
        out.push(sub.to_owned());
    }
    let ranges = pkg.get("typesVersions").and_then(Value::as_object);
    let written = out.clone();
    for (pattern, targets) in ranges
        .into_iter()
        .flat_map(|r| r.values())
        .filter_map(Value::as_object)
        .flatten()
    {
        let mut to = Vec::new();
        strings(targets, &mut to);
        for leaf in &written {
            let leaf = leaf.strip_prefix("./").unwrap_or(leaf);
            if pattern == leaf {
                out.extend(to.iter().cloned());
            } else if let Some(c) = capture(pattern, leaf) {
                out.extend(to.iter().map(|t| t.replace('*', c)));
            }
        }
    }
    out
}

fn inside(path: &str, dir: &str) -> bool {
    dir.is_empty() || path.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

/// The importer, the specifier and its certified answer, with the configs above the importer.
pub(super) struct Question<'q> {
    pub(super) importer: &'q str,
    pub(super) spec: &'q str,
    pub(super) answer: &'q str,
    pub(super) participants: &'q [(String, std::rc::Rc<Effective>)],
}

/// Whether the package the specifier names opens a route to another file.
pub(super) fn conflict(
    inv: &RouteInventory,
    q: &Question<'_>,
    occupancy: Occupancy<'_>,
    link: &dyn Fn(&str) -> Option<String>,
) -> Option<UnknownReason> {
    let (name, sub) = split(q.spec);
    let in_repo = inv.packages_named(name);
    let up = || std::iter::successors(Some(dir(q.importer)), |d| (!d.is_empty()).then(|| dir(d)));
    let declares = |name: &str| {
        up().filter_map(|d| inv.pkg(d)).any(|pkg| {
            let peer = pkg.get("peerDependencies").and_then(|m| m.get(name));
            installed(pkg, name).chain(peer).next().is_some()
        })
    };
    let types = match name.strip_prefix('@') {
        Some(scoped) => format!("@types/{}", scoped.replacen('/', "__", 1)),
        None => format!("@types/{name}"),
    };
    // A declared range that is not proved to install the in-repo package may install another.
    let unproved = |d: &String| identity::certificate_p(inv, q.importer, name, d).is_err();
    if declares(&types)
        || (in_repo.is_empty() && declares(name))
        || (declares(name) && in_repo.iter().any(unproved))
    {
        return Some(UnknownReason::AliasDeclaredDependency);
    }
    let conflict = Some(UnknownReason::AliasPackageConflict);
    // A manifest that was not read may carry the name.
    if package_name(q.spec).is_some() && in_repo.is_empty() && !inv.complete {
        return conflict;
    }
    for d in up() {
        let at = join(d, &format!("node_modules/{name}"));
        if occupancy(&at).is_some() && link(&at).is_none_or(|t| in_repo != [t]) {
            return conflict;
        }
    }
    for d in in_repo {
        let absent = |leaf: &str| {
            norm(d, leaf).is_none_or(|p| meets(&p, q.answer, occupancy) == Meets::Nothing)
        };
        let leaves = inv.pkg(d).map(|p| leaves(p, sub, absent));
        let leaves = leaves.unwrap_or_default();
        let other = |leaf: &String| {
            norm(d, leaf).is_none_or(|p| meets(&p, q.answer, occupancy) == Meets::Other)
        };
        if leaves.iter().any(other) {
            return conflict;
        }
    }
    own_output(inv, q, name, sub).then_some(UnknownReason::AliasPackageConflict)
}

/// Whether the importer's own package, named by the specifier, exports a file below the output
/// directory of a config inside it: TypeScript maps such a leaf back to an input file.
fn own_output(inv: &RouteInventory, q: &Question<'_>, name: &str, sub: &str) -> bool {
    let mut own = dir(q.importer);
    while !own.is_empty() && !inv.packages.contains_key(own) {
        own = dir(own);
    }
    let Some(pkg) = inv.pkg(own) else {
        return false;
    };
    if pkg.get("name").and_then(Value::as_str) != Some(name) {
        return false;
    }
    let Some(exports) = pkg.get("exports") else {
        return false;
    };
    let leaves = exports_leaves(exports, sub);
    let leaves: Vec<String> = leaves.iter().filter_map(|l| norm(own, l)).collect();
    q.participants.iter().any(|(path, e)| {
        (dir(path) == own || inside(dir(path), own))
            && [&e.out_dir, &e.declaration_dir]
                .into_iter()
                .flatten()
                .any(|out| leaves.iter().any(|l| inside(l, out)))
    })
}
