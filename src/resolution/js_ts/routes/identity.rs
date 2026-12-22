//! Certificate P (package identity): "this specifier names the in-repo workspace package at
//! directory D". Unique name in a complete inventory, D matched by the workspace manifest
//! that governs the importer, and a link proof from the importer's declaration.
//!
//! Slice 2a (owner-conservative): the declarer is the importer's nearest `package.json`
//! with a name or a dependency map, and must be a member of the governing manifest or its
//! own directory (`link_declarer_not_member`). A root `resolutions`/`overrides` key or a
//! `pnpm-workspace.yaml` `overrides:` line containing the name refuses
//! (`pkg_declared_elsewhere`). Every declaration of the name must be `workspace:*`,
//! `workspace:^` or `workspace:~` (`link_form_unmodelled`), one must be in `dependencies`
//! (`link_dev_only`, `link_map_unmodelled`: a production install omits the others), and the
//! manager must be pnpm or yarn 2+ (`link_manager_unproven`: npm and yarn 1 cannot install
//! the protocol). An undeclared import is never a link (`link_undeclared_unproven`, counted
//! by manager).
use super::manager::Manager;
use super::manifest::{glob_matches, Manifest, ManifestError, RouteInventory};
use super::{LinkProof, UnknownReason};

/// Whether the manifest's globs match package directory `d` (`Err` for glob syntax the
/// reader does not model). The manifest's own directory is never a member.
fn member(m: &Manifest, d: &str) -> Result<bool, UnknownReason> {
    let rel = if m.dir.is_empty() {
        d
    } else {
        match d.strip_prefix(&format!("{}/", m.dir)) {
            Some(rel) => rel,
            None => return Ok(false),
        }
    };
    if rel.is_empty() || d == m.dir {
        return Ok(false);
    }
    let (mut yes, mut no) = (false, false);
    for g in &m.globs {
        let (neg, g) = match g.strip_prefix('!') {
            Some(g) => (true, g),
            None => (false, g.as_str()),
        };
        let hit = glob_matches(g, rel).map_err(|()| UnknownReason::ManifestGlobUnsupported)?;
        if hit && neg {
            no = true;
        } else if hit {
            yes = true;
        }
    }
    Ok(yes && !no)
}

/// The importer's nearest `package.json` that names a package or declares dependencies
/// (an inner `{"type":"module"}` marker is skipped), else the nearest one at all.
fn nearest_package(inv: &RouteInventory, importer: &str) -> Option<String> {
    use super::super::paths_syntax::dir;
    let mut first = None;
    let mut d = dir(importer);
    loop {
        if inv.packages.contains_key(d) {
            first.get_or_insert_with(|| d.to_owned());
            if let Some(v) = inv.pkg(d) {
                if v.get("name").is_some_and(|n| n.is_string())
                    || [
                        "dependencies",
                        "devDependencies",
                        "peerDependencies",
                        "optionalDependencies",
                    ]
                    .iter()
                    .any(|k| v.get(*k).is_some_and(|m| m.is_object()))
                {
                    return Some(d.to_owned());
                }
            }
        }
        if d.is_empty() {
            return first;
        }
        d = dir(d);
    }
}

/// The dependency maps a declaration can sit in; only `dependencies` is materialized by
/// every install profile (a production install omits `devDependencies`).
const MAPS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

/// The link forms slice 2a admits: `workspace:*`, `workspace:^`, `workspace:~`.
fn workspace_link(decl: &serde_json::Value) -> bool {
    matches!(
        decl.as_str().map(str::trim),
        Some("workspace:*" | "workspace:^" | "workspace:~")
    )
}

/// A root `resolutions`/`overrides`/`pnpm.overrides` key, or a line of the `overrides:`
/// block of `pnpm-workspace.yaml`, that contains the name (substring test: may over-refuse).
fn declared_elsewhere(inv: &RouteInventory, root: &str, name: &str) -> bool {
    let keys = |v: Option<&serde_json::Value>| {
        v.and_then(|v| v.as_object())
            .is_some_and(|o| o.keys().any(|k| k.contains(name)))
    };
    let pkg = inv.pkg(root);
    if pkg.is_some_and(|p| {
        keys(p.get("resolutions"))
            || keys(p.get("overrides"))
            || keys(p.get("pnpm").and_then(|v| v.get("overrides")))
    }) {
        return true;
    }
    let Some(Some(yaml)) = inv.pnpm.get(root) else {
        return false;
    };
    let text = String::from_utf8_lossy(yaml);
    let mut inside = false;
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) && !line.trim().is_empty() {
            inside = line.trim_end().starts_with("overrides:");
            if inside && line.contains(name) {
                return true;
            }
        } else if inside && line.contains(name) {
            return true;
        }
    }
    false
}

/// Certificate P for package `name`, imported by `importer`, with the manager it read.
pub(super) fn certificate_p(
    inv: &RouteInventory,
    importer: &str,
    name: &str,
    pkg_dir: &str,
) -> (Result<LinkProof, UnknownReason>, Option<Manager>) {
    let manifest = match inv.manifest_for(importer) {
        Ok(m) => m,
        Err(e) => {
            let reason = match e {
                ManifestError::None => UnknownReason::PkgNoManifest,
                ManifestError::Ambiguous => UnknownReason::ManifestAmbiguous,
                ManifestError::Unreadable => UnknownReason::ManifestUnreadable,
            };
            return (Err(reason), None);
        }
    };
    let manager = super::manager::identify(inv, &manifest.dir);
    let proof = (|| {
        if !member(&manifest, pkg_dir)? {
            return Err(UnknownReason::PkgNotMember);
        }
        let Some(near) = nearest_package(inv, importer) else {
            return Err(UnknownReason::LinkUndeclaredUnproven);
        };
        if near != manifest.dir && !member(&manifest, &near)? {
            return Err(UnknownReason::LinkDeclarerNotMember);
        }
        if declared_elsewhere(inv, &manifest.dir, name) {
            return Err(UnknownReason::PkgDeclaredElsewhere);
        }
        let near_pkg = inv.pkg(&near);
        let decls: Vec<(&str, &serde_json::Value)> = MAPS
            .iter()
            .filter_map(|m| Some((*m, near_pkg?.get(*m)?.get(name)?)))
            .collect();
        if decls.is_empty() {
            return Err(UnknownReason::LinkUndeclaredUnproven);
        }
        if !decls.iter().all(|(_, d)| workspace_link(d)) {
            return Err(UnknownReason::LinkFormUnmodelled);
        }
        if !decls.iter().any(|(m, _)| *m == "dependencies") {
            return Err(if decls.iter().any(|(m, _)| *m == "devDependencies") {
                UnknownReason::LinkDevOnly
            } else {
                UnknownReason::LinkMapUnmodelled
            });
        }
        if !manager.links_workspace_protocol() {
            return Err(UnknownReason::LinkManagerUnproven);
        }
        Ok(LinkProof::WorkspaceProtocol)
    })();
    (proof, Some(manager))
}
