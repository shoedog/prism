//! The package manager that installs a workspace, and the settings of it that certificate
//! P's link table reads, from the files beside the workspace manifest (no installer runs):
//! - `packageManager` names the manager (`npm`, `pnpm`, `yarn@1`, `yarn@>=2`); with none,
//!   exactly one of `package-lock.json`/`npm-shrinkwrap.json` (npm), a v1 `yarn.lock` without
//!   `.yarnrc.yml` (yarn 1), a `yarn.lock` holding `__metadata:` in its first 512 bytes beside
//!   a `.yarnrc.yml` (yarn 2+), `pnpm-lock.yaml` or `pnpm-workspace.yaml` (pnpm).
//! - Another manager's files beside the named one, two candidates, a bun lock file, or an
//!   input that could not be read give `Unknown`.
//! - Settings of the user's home directory or environment are not in the repository and not
//!   modelled.
//!
//! npm's `$name` override ("a reference to a spec for a direct dependency", npm docs,
//! `package.json`, `overrides`) is read at the install root of an npm workspace. npm 12.0.2
//! (`@npmcli/arborist` 10.0.2, `lib/edge.js`, `#calculateReferentialOverrideSpec`) takes the
//! first of the root manifest's `devDependencies`, `optionalDependencies`, `dependencies` and
//! `peerDependencies` that holds `name`, then falls back to the manifest of the package whose
//! dependency is replaced. Here every one of the four that holds it must agree, and the
//! fallback is not read.
use super::external::package_name;
use super::manifest::{join, ManifestError, RouteInventory};
use super::UnknownReason;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Manager {
    Npm,
    Yarn1,
    YarnPnp,
    YarnNodeModules,
    YarnPnpm,
    Pnpm,
    Unknown,
}

/// What the manager does with a workspace member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Install {
    pub(super) manager: Manager,
    /// A plain range the member's version satisfies links the member.
    pub(super) links_ranges: bool,
    /// Every member is linked in the `node_modules` of the workspace root.
    pub(super) hoists_members: bool,
}

/// Files the inventory captures: lock files to their first [`LOCK_HEAD`] bytes, `.npmrc`
/// reduced to the settings read here (it can hold credentials).
pub(super) const MANAGER_FILES: [&str; 8] = [
    ".yarnrc.yml",
    "yarn.lock",
    "pnpm-lock.yaml",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "bun.lock",
    "bun.lockb",
    ".npmrc",
];
/// Bytes kept of a lock file: its header says which format it is.
pub(super) const LOCK_HEAD: usize = 512;

const NPMRC_KEYS: [&str; 5] = [
    "link-workspace-packages",
    "install-strategy",
    "global-style",
    "legacy-bundling",
    "node-linker",
];

/// The lines of an `.npmrc` that set a key this module reads.
pub(super) fn npmrc_settings(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if NPMRC_KEYS.contains(&k.trim()) {
                out.push_str(&format!("{}={}\n", k.trim(), v.trim()));
            }
        }
    }
    out.into_bytes()
}

enum File<'a> {
    Absent,
    Unread,
    Bytes(&'a [u8]),
}

fn file<'a>(inv: &'a RouteInventory, dir: &str, name: &str) -> File<'a> {
    match inv.manager_files.get(&join(dir, name)) {
        None => File::Absent,
        Some(None) => File::Unread,
        Some(Some(b)) => File::Bytes(b),
    }
}

/// The value of top-level `key: scalar` of a YAML settings file: `Ok(None)` when absent,
/// `Err` when a top-level line is not `key: ...` or the key is set twice or to no scalar.
fn yaml_scalar(bytes: &[u8], key: &str) -> Result<Option<String>, ()> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| ())?;
    let mut out = None;
    for line in text.lines() {
        let t = line.trim_end();
        if t.is_empty() || t.trim_start().starts_with('#') || t.starts_with([' ', '\t', '-']) {
            continue;
        }
        let (k, value) = t.split_once(':').ok_or(())?;
        if k.trim_matches(['"', '\'', ' ']) == key {
            let v = value.split(" #").next().unwrap_or("").trim();
            let v = v.trim_matches(['"', '\'']);
            if v.is_empty() || out.is_some() {
                return Err(());
            }
            out = Some(v.to_owned());
        }
    }
    Ok(out)
}

fn berry(inv: &RouteInventory, dir: &str) -> Manager {
    match file(inv, dir, ".yarnrc.yml") {
        File::Absent => Manager::YarnPnp,
        File::Unread => Manager::Unknown,
        File::Bytes(b) => match yaml_scalar(b, "nodeLinker").as_ref().map(Option::as_deref) {
            Ok(None | Some("pnp")) => Manager::YarnPnp,
            Ok(Some("node-modules")) => Manager::YarnNodeModules,
            Ok(Some("pnpm")) => Manager::YarnPnpm,
            _ => Manager::Unknown,
        },
    }
}

/// The manager named or implied at `dir`, the directory of the workspace manifest.
fn manager(inv: &RouteInventory, dir: &str) -> Manager {
    if MANAGER_FILES
        .iter()
        .any(|n| matches!(file(inv, dir, n), File::Unread))
    {
        return Manager::Unknown;
    }
    let has = |n: &str| matches!(file(inv, dir, n), File::Bytes(_));
    let (yarnrc, ylock) = (has(".yarnrc.yml"), has("yarn.lock"));
    let pnpm = has("pnpm-lock.yaml") || inv.pnpm.contains_key(dir);
    let npm = has("package-lock.json") || has("npm-shrinkwrap.json");
    if has("bun.lock") || has("bun.lockb") {
        return Manager::Unknown;
    }
    let declared = inv.pkg(dir).and_then(|p| p.get("packageManager"));
    if let Some(declared) = declared {
        let pm = declared.as_str().unwrap_or("");
        let (name, version) = pm.split_once('@').unwrap_or((pm, ""));
        let major: Option<u32> = version.split('.').next().and_then(|m| m.parse().ok());
        return match (name, major) {
            ("npm", _) if !(ylock || pnpm || yarnrc) => Manager::Npm,
            ("pnpm", _) if !(ylock || npm || yarnrc) => Manager::Pnpm,
            ("yarn", Some(1)) if !(npm || pnpm || yarnrc) => Manager::Yarn1,
            ("yarn", Some(m)) if m >= 2 && !(npm || pnpm) => berry(inv, dir),
            _ => Manager::Unknown,
        };
    }
    let mut found = Vec::new();
    if npm {
        found.push(Manager::Npm);
    }
    if let File::Bytes(head) = file(inv, dir, "yarn.lock") {
        let head = String::from_utf8_lossy(head);
        found.push(if head.contains("__metadata:") && yarnrc {
            berry(inv, dir)
        } else if head.contains("yarn lockfile v1") && !yarnrc {
            Manager::Yarn1
        } else {
            Manager::Unknown
        });
    } else if yarnrc {
        found.push(Manager::Unknown);
    }
    if pnpm {
        found.push(Manager::Pnpm);
    }
    match found.as_slice() {
        [one] => *one,
        _ => Manager::Unknown,
    }
}

/// The install model of the workspace whose manifest is at `dir`.
pub(super) fn install(inv: &RouteInventory, dir: &str) -> Install {
    let manager = manager(inv, dir);
    let yarnrc = |key: &str| match file(inv, dir, ".yarnrc.yml") {
        File::Bytes(b) => yaml_scalar(b, key),
        _ => Ok(None),
    };
    let npmrc = |key: &str| -> Option<String> {
        let File::Bytes(b) = file(inv, dir, ".npmrc") else {
            return None;
        };
        let text = String::from_utf8_lossy(b);
        let v = text
            .lines()
            .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .last()?;
        Some(v.trim_matches(['"', '\'']).to_owned())
    };
    let transparent = yarnrc("enableTransparentWorkspaces") == Ok(None)
        || yarnrc("enableTransparentWorkspaces") == Ok(Some("true".into()));
    let links_ranges = match manager {
        Manager::Npm | Manager::Yarn1 => true,
        Manager::YarnPnp | Manager::YarnNodeModules | Manager::YarnPnpm => transparent,
        Manager::Pnpm => {
            let yaml = match inv.pnpm.get(dir) {
                Some(Some(b)) => yaml_scalar(b, "linkWorkspacePackages").unwrap_or(None),
                _ => None,
            };
            let on = |v: &String| v == "true" || v == "deep";
            let set: Vec<String> = [yaml, npmrc("link-workspace-packages")]
                .into_iter()
                .flatten()
                .collect();
            !set.is_empty() && set.iter().all(on)
        }
        Manager::Unknown => false,
    };
    let root = inv.pkg(dir);
    let hoists_members = match manager {
        Manager::Npm => ["install-strategy", "global-style", "legacy-bundling"]
            .iter()
            .all(|k| npmrc(k).is_none_or(|v| v == "hoisted" || v == "false")),
        Manager::Yarn1 => root.is_none_or(|p| p.pointer("/workspaces/nohoist").is_none()),
        Manager::YarnNodeModules => {
            yarnrc("nmHoistingLimits") == Ok(None)
                && root.is_none_or(|p| p.get("installConfig").is_none())
        }
        _ => false,
    };
    Install {
        manager,
        links_ranges,
        hoists_members,
    }
}

/// One replacement of a package's version.
pub(super) struct Override {
    /// The value as written; `"\0"`, no version of anything, when it is no string.
    value: String,
    /// Written in the `overrides` field of `package.json`, the one npm reads.
    npm_field: bool,
}

/// The maps of the root manifest npm looks a `$name` up in, in its order.
const NPM_REFERENCE_MAPS: [&str; 4] = [
    "devDependencies",
    "optionalDependencies",
    "dependencies",
    "peerDependencies",
];

/// Whether the workspace root replaces package `name` through `overrides`, `resolutions`,
/// `pnpm.overrides` or the `overrides:` block of `pnpm-workspace.yaml`; the replacing values.
/// An `overrides:` this module does not read is an error whatever it names.
pub(super) fn overrides(
    inv: &RouteInventory,
    dir: &str,
    name: &str,
) -> Result<Vec<Override>, UnknownReason> {
    // `a>b`, `a/b` and `**/b` select `b`; `b@^1` selects some versions of `b`.
    let selects = |key: &str| {
        let key = key.rsplit('>').next().unwrap_or(key).trim();
        let at = key
            .rfind('@')
            .filter(|i| *i > key.rfind('/').map_or(0, |s| s + 1));
        let key = &key[..at.unwrap_or(key.len())];
        key == name || key.ends_with(&format!("/{name}"))
    };
    let mut out = Vec::new();
    let mut pending: Vec<(bool, &serde_json::Value)> = Vec::new();
    if let Some(p) = inv.pkg(dir) {
        for at in ["/overrides", "/resolutions", "/pnpm/overrides"] {
            pending.extend(p.pointer(at).map(|v| (at == "/overrides", v)));
        }
    }
    while let Some((npm_field, v)) = pending.pop() {
        for (k, v) in v.as_object().into_iter().flatten() {
            if v.is_object() {
                pending.push((npm_field, v));
            }
            if selects(k) {
                let v = v.get(".").unwrap_or(v);
                out.push(Override {
                    value: v.as_str().unwrap_or("\0").to_owned(),
                    npm_field,
                });
            }
        }
    }
    if let Some(Some(b)) = inv.pnpm.get(dir) {
        let entries =
            pnpm_overrides(&String::from_utf8_lossy(b)).ok_or(UnknownReason::OverrideUnread)?;
        let selected = entries.into_iter().filter(|(k, _)| selects(k));
        out.extend(selected.map(|(_, value)| Override {
            value,
            npm_field: false,
        }));
    }
    Ok(out)
}

/// The version `replaced`, an override found at `dir`, puts in place: its own value, or for
/// npm's `$name` the spec the install root declares for `name` (module doc). `None` for any
/// other `$`: not npm's `overrides` field, a directory that is not the npm install root of
/// `importer`, no entry, entries that disagree, or an entry that is itself a reference.
pub(super) fn override_spec<'a>(
    inv: &'a RouteInventory,
    importer: &str,
    dir: &str,
    replaced: &'a Override,
) -> Option<&'a str> {
    let Some(name) = replaced.value.strip_prefix('$') else {
        return Some(&replaced.value);
    };
    // Without a workspace, the npm lock file or `packageManager` at `dir` marks the root.
    let root = match inv.manifest_for(importer) {
        Ok(m) => m.dir == dir,
        Err(e) => e == ManifestError::None,
    };
    let npm = replaced.npm_field && manager(inv, dir) == Manager::Npm;
    if !root || !npm || package_name(name) != Some((name, "")) {
        return None;
    }
    let pkg = inv.pkg(dir)?;
    let mut found = NPM_REFERENCE_MAPS
        .iter()
        .filter_map(|m| pkg.get(*m)?.get(name));
    let spec = found.next()?;
    let agree = found.all(|other| other == spec);
    let spec = spec.as_str().filter(|s| !s.trim().is_empty())?;
    (agree && !spec.starts_with('$')).then_some(spec)
}

/// The `overrides:` block map of a `pnpm-workspace.yaml`: `None` for any other shape of it (a
/// flow map, an alias, a nested value).
fn pnpm_overrides(text: &str) -> Option<Vec<(String, String)>> {
    let scalar = |s: &str| s.trim().trim_matches(['"', '\'']).to_owned();
    let (mut out, mut inside) = (Vec::new(), false);
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split(" #").next().unwrap_or("").trim_end();
        if line.is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let entry = line.split_once(": ").or_else(|| {
            let key = line.strip_suffix(':')?;
            Some((key, ""))
        });
        if !line.starts_with([' ', '\t']) {
            inside = entry.is_some_and(|(k, _)| scalar(k) == "overrides");
            let other = entry.is_some_and(|(k, v)| inside && !v.is_empty() || k == "<<");
            if other || line.starts_with('{') {
                return None;
            }
        } else if inside {
            let (k, v) = entry.map(|(k, v)| (scalar(k), v.trim()))?;
            if v.is_empty() || v.starts_with(['{', '[', '&', '*', '|', '>', '!']) {
                return None;
            }
            out.push((k, scalar(v)));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{npmrc_settings, yaml_scalar};

    #[test]
    fn yaml_scalar_shapes() {
        let linker = |b: &[u8]| yaml_scalar(b, "nodeLinker");
        assert_eq!(
            linker(b"nodeLinker: \"pnpm\" # c\n"),
            Ok(Some("pnpm".into()))
        );
        assert_eq!(linker(b"# c\nenableGlobalCache: true\n"), Ok(None));
        assert_eq!(linker(b"plugins:\n  - a\n- b\n"), Ok(None));
        assert_eq!(linker(b"nodeLinker a\n"), Err(()));
        assert_eq!(linker(b"nodeLinker: a\nnodeLinker: b\n"), Err(()));
    }

    #[test]
    fn an_npmrc_keeps_only_the_settings_read() {
        assert_eq!(
            npmrc_settings(b"//r/:_authToken=secret\nlink-workspace-packages = deep\n"),
            b"link-workspace-packages=deep\n"
        );
    }
}
