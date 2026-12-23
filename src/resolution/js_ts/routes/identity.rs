//! Certificate P (package identity): "this specifier names the in-repo workspace package at
//! directory D". Unique name in a complete inventory, D matched by the workspace manifest
//! that governs the importer, and a link proof from the importer's declaration.
use super::external::installed;
use super::manager::{install, overrides, Install, Manager};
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

/// Certificate P's link table: how `decl`, written in the `package.json` of `declaring_dir`,
/// installs the member at `pkg_dir` under the name it declares.
fn links(
    decl: &str,
    declaring_dir: &str,
    pkg_dir: &str,
    version: Option<&str>,
    install: &Install,
) -> Result<LinkProof, UnknownReason> {
    use super::super::paths_syntax::norm;
    let decl = decl.trim();
    let elsewhere = Err(UnknownReason::PkgDeclaredElsewhere);
    if let Some(rest) = decl.strip_prefix("workspace:") {
        // npm and yarn 1 reject the protocol.
        if matches!(install.manager, Manager::Npm | Manager::Yarn1) {
            return Err(UnknownReason::LinkUnproven);
        }
        if matches!(rest, "*" | "^" | "~") {
            return Ok(LinkProof::WorkspaceProtocol);
        }
        if rest.get(1..).is_some_and(|r| r.contains('@')) {
            return Err(UnknownReason::LinkAlias);
        }
        if rest.contains('/') {
            // Yarn reads the path from the project root, pnpm from the declaring package.
            if install.manager != Manager::Pnpm {
                return Err(UnknownReason::LinkUnproven);
            }
            return match norm(declaring_dir, rest) {
                Some(d) if d == pkg_dir => Ok(LinkProof::WorkspaceProtocol),
                _ => elsewhere,
            };
        }
        return if !rest.is_empty() && super::external::semver_range(rest) {
            Ok(LinkProof::WorkspaceProtocol)
        } else {
            Err(UnknownReason::LinkUnproven)
        };
    }
    // A path protocol makes a link only where the manager says so. npm links `file:` (and
    // `install-links` has no effect on workspaces); yarn 1 and Yarn 2+ copy the folder and
    // pnpm hard-links its files, so what is installed is not the member's directory.
    let m = install.manager;
    let berry = matches!(
        m,
        Manager::YarnPnp | Manager::YarnNodeModules | Manager::YarnPnpm
    );
    for (prefix, linked) in [
        ("file:", m == Manager::Npm),
        (
            "link:",
            berry || matches!(m, Manager::Yarn1 | Manager::Pnpm),
        ),
        ("portal:", berry),
    ] {
        if let Some(path) = decl.strip_prefix(prefix) {
            return if norm(declaring_dir, path).as_deref() != Some(pkg_dir) {
                elsewhere
            } else if linked {
                Ok(LinkProof::Path)
            } else {
                Err(UnknownReason::LinkUnproven)
            };
        }
    }
    let Some(v) = version.filter(|v| !v.is_empty()) else {
        return elsewhere;
    };
    let proof = if decl == "*" {
        // `*` admits no prerelease.
        if v.contains('-') {
            return elsewhere;
        }
        LinkProof::Star
    } else if decl.strip_prefix(['^', '~']).unwrap_or(decl) == v {
        LinkProof::Version
    } else {
        return elsewhere;
    };
    if install.links_ranges {
        Ok(proof)
    } else {
        Err(UnknownReason::LinkUnproven)
    }
}

/// Certificate P for package `name`, imported by `importer`.
///
/// The nearest `package.json` between the importer and the workspace root that declares the
/// name (peer declarations install nothing) governs: Node's walk up `node_modules` finds the
/// link of that package first. Out of contract, because the installed tree is not read: a
/// registry copy nested in a closer `node_modules` than the root's link.
pub(super) fn certificate_p(
    inv: &RouteInventory,
    importer: &str,
    name: &str,
    pkg_dir: &str,
) -> Result<(LinkProof, Manager), UnknownReason> {
    use super::super::paths_syntax::dir;
    let manifest = inv.manifest_for(importer).map_err(|e| match e {
        ManifestError::None => UnknownReason::PkgNoManifest,
        ManifestError::Ambiguous => UnknownReason::ManifestAmbiguous,
        ManifestError::Unreadable => UnknownReason::ManifestUnreadable,
    })?;
    if !member(&manifest, pkg_dir)? {
        return Err(UnknownReason::PkgNotMember);
    }
    let install = install(inv, &manifest.dir);
    let pkg = inv.pkg(pkg_dir);
    let mut nearest = dir(importer);
    while !nearest.is_empty() && !inv.packages.contains_key(nearest) {
        nearest = dir(nearest);
    }
    if nearest == pkg_dir && pkg.is_some_and(|p| p.get("exports").is_some()) {
        return Ok((LinkProof::SelfReference, install.manager));
    }
    if !overrides(inv, &manifest.dir, name)?.is_empty() {
        return Err(UnknownReason::PkgDeclaredElsewhere);
    }
    let version = pkg.and_then(|p| p.get("version")?.as_str());
    let own = nearest_package(inv, importer);
    let mut d = dir(importer);
    loop {
        let decls: Vec<&serde_json::Value> = inv
            .pkg(d)
            .map(|p| installed(p, name).collect())
            .unwrap_or_default();
        if !decls.is_empty() {
            if d != manifest.dir && !member(&manifest, d)? {
                return Err(UnknownReason::LinkDeclarerNotMember);
            }
            // Plug'n'Play gives a package its own declarations only.
            let walks_up = !matches!(install.manager, Manager::YarnPnp | Manager::Unknown);
            if own.as_deref() != Some(d) && !walks_up {
                return Err(UnknownReason::LinkUnproven);
            }
            let mut proof = None;
            for decl in decls {
                let decl = decl.as_str().unwrap_or("\0");
                let link = links(decl, d, pkg_dir, version, &install)?;
                proof = proof.or(Some(link));
            }
            return Ok((proof.expect("non-empty declarations"), install.manager));
        }
        if d == manifest.dir {
            break;
        }
        d = dir(d);
    }
    if install.manager == Manager::Pnpm {
        Err(UnknownReason::PkgUndeclaredPnpm)
    } else if install.hoists_members {
        Ok((LinkProof::Hoisted, install.manager))
    } else {
        Err(UnknownReason::LinkUnproven)
    }
}
