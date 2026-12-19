//! Certificate P (package identity): "this specifier names the in-repo workspace package at
//! directory D". Unique name in a complete inventory, D matched by the workspace manifest
//! that governs the importer, and a link proof from the importer's declaration.
use super::external::declared;
use super::manifest::{glob_matches, Manifest, ManifestError, RouteInventory};
use super::{LinkProof, UnknownReason};

fn inside(file: &str, dir: &str) -> bool {
    dir.is_empty() || file.starts_with(&format!("{dir}/"))
}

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

fn links(
    decl: &str,
    declaring_dir: &str,
    pkg_dir: &str,
    version: Option<&str>,
) -> Option<LinkProof> {
    use super::super::paths_syntax::norm;
    let decl = decl.trim();
    if decl.starts_with("workspace:") {
        return Some(LinkProof::WorkspaceProtocol);
    }
    if decl == "*" {
        return Some(LinkProof::Star);
    }
    for prefix in ["link:", "file:", "portal:"] {
        if let Some(path) = decl.strip_prefix(prefix) {
            return (norm(declaring_dir, path).as_deref() == Some(pkg_dir))
                .then_some(LinkProof::Path);
        }
    }
    let v = version?;
    let bare = decl
        .strip_prefix('^')
        .or_else(|| decl.strip_prefix('~'))
        .unwrap_or(decl);
    (!v.is_empty() && bare == v).then_some(LinkProof::Version)
}

/// Certificate P for package `name`, imported by `importer`.
pub(super) fn certificate_p(
    inv: &RouteInventory,
    importer: &str,
    name: &str,
    pkg_dir: &str,
) -> Result<LinkProof, UnknownReason> {
    let manifest = inv.manifest_for(importer).map_err(|e| match e {
        ManifestError::None => UnknownReason::PkgNoManifest,
        ManifestError::Ambiguous => UnknownReason::ManifestAmbiguous,
        ManifestError::Unreadable => UnknownReason::ManifestUnreadable,
    })?;
    if !member(&manifest, pkg_dir)? {
        return Err(UnknownReason::PkgNotMember);
    }
    let pkg = inv.pkg(pkg_dir);
    let has_exports = pkg.as_ref().is_some_and(|p| p.get("exports").is_some());
    if inside(importer, pkg_dir) && has_exports {
        return Ok(LinkProof::SelfReference);
    }
    let version = pkg
        .as_ref()
        .and_then(|p| p.get("version")?.as_str().map(str::to_owned));
    let Some(near) = nearest_package(inv, importer) else {
        return if manifest.pnpm {
            Err(UnknownReason::PkgUndeclaredPnpm)
        } else {
            Ok(LinkProof::Hoisted)
        };
    };
    let near_pkg = inv.pkg(&near);
    let decls: Vec<String> = near_pkg
        .as_ref()
        .map(|p| {
            declared(p, name)
                .into_iter()
                .map(|v| v.as_str().unwrap_or("\u{0}").to_owned())
                .collect()
        })
        .unwrap_or_default();
    if decls.is_empty() {
        return if manifest.pnpm {
            Err(UnknownReason::PkgUndeclaredPnpm)
        } else {
            Ok(LinkProof::Hoisted)
        };
    }
    let mut proof = None;
    for d in &decls {
        match links(d, &near, pkg_dir, version.as_deref()) {
            Some(p) => proof = proof.or(Some(p)),
            None => return Err(UnknownReason::PkgDeclaredElsewhere),
        }
    }
    Ok(proof.expect("non-empty declarations"))
}
