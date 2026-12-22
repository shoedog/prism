//! The package manager that installs the checkout, read at the workspace manifest's
//! directory (js-modules slice 2a, certificate P). Read from the managers' documentation, no
//! installer was run:
//! - `packageManager` names the manager (`npm`, `pnpm`, `yarn@1`, `yarn@>=2`); with none,
//!   exactly one of `package-lock.json` (npm), a v1 `yarn.lock` without `.yarnrc.yml`
//!   (yarn 1), a `yarn.lock` holding `__metadata:` in its first 512 bytes beside a
//!   `.yarnrc.yml` (yarn 2+), `pnpm-lock.yaml` or `pnpm-workspace.yaml` (pnpm).
//! - Lock files of another manager beside the named one, two candidates, or an input that
//!   could not be read give `Unknown`.
//! - Yarn 2+'s linker is the top-level `nodeLinker:` scalar of `.yarnrc.yml` (`pnp` when
//!   absent); a line the scanner cannot read gives `Unknown`.
use super::manifest::RouteInventory;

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

impl Manager {
    /// Whether the manager installs the `workspace:` protocol by linking the member named
    /// by the key (pnpm and yarn 2+; npm and yarn 1 reject the protocol).
    pub(super) fn links_workspace_protocol(self) -> bool {
        matches!(
            self,
            Manager::YarnPnp | Manager::YarnNodeModules | Manager::YarnPnpm | Manager::Pnpm
        )
    }
}

/// The manager files the inventory captures (bytes; lock files to their first 512 bytes).
pub(crate) const MANAGER_FILES: [&str; 4] = [
    ".yarnrc.yml",
    "yarn.lock",
    "pnpm-lock.yaml",
    "package-lock.json",
];

/// Bytes kept of a lock file: its header says which format it is.
pub(crate) const LOCK_HEAD: usize = 512;

enum File<'a> {
    Absent,
    Unread,
    Bytes(&'a [u8]),
}

fn file<'a>(inv: &'a RouteInventory, dir: &str, name: &str) -> File<'a> {
    let path = if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    };
    match inv.manager_files.get(&path) {
        None => File::Absent,
        Some(None) => File::Unread,
        Some(Some(b)) => File::Bytes(b),
    }
}

/// `nodeLinker` of a `.yarnrc.yml`: `Ok(None)` when absent, `Err` when a top-level line is
/// not a `key: scalar` (or a comment, a blank or an indented continuation of a map).
fn node_linker(bytes: &[u8]) -> Result<Option<String>, ()> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| ())?;
    let mut out = None;
    for line in text.lines() {
        let t = line.trim_end();
        if t.trim().is_empty() || t.trim_start().starts_with('#') || t.starts_with([' ', '\t']) {
            continue;
        }
        let (key, value) = t.split_once(':').ok_or(())?;
        if key.trim() == "nodeLinker" {
            let v = value.split(" #").next().unwrap_or("").trim();
            let v = v.trim_matches(|c| c == '"' || c == '\'');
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
        File::Bytes(b) => match node_linker(b) {
            Ok(None) => Manager::YarnPnp,
            Ok(Some(l)) if l == "pnp" => Manager::YarnPnp,
            Ok(Some(l)) if l == "node-modules" => Manager::YarnNodeModules,
            Ok(Some(l)) if l == "pnpm" => Manager::YarnPnpm,
            _ => Manager::Unknown,
        },
    }
}

/// The manager installing the workspace whose manifest is at `dir`.
pub(super) fn identify(inv: &RouteInventory, dir: &str) -> Manager {
    let files: Vec<File<'_>> = MANAGER_FILES.iter().map(|n| file(inv, dir, n)).collect();
    if files.iter().any(|f| matches!(f, File::Unread)) {
        return Manager::Unknown;
    }
    let present = |i: usize| matches!(files[i], File::Bytes(_));
    let (yarnrc, ylock, plock, nlock) = (present(0), present(1), present(2), present(3));
    let pws = inv.pnpm.contains_key(dir);
    let head = |i: usize| match files[i] {
        File::Bytes(b) => String::from_utf8_lossy(&b[..b.len().min(LOCK_HEAD)]).into_owned(),
        _ => String::new(),
    };
    let declared = inv
        .pkg(dir)
        .and_then(|p| p.get("packageManager"))
        .map(|v| v.as_str().map(str::to_owned));
    match declared {
        Some(None) => Manager::Unknown,
        Some(Some(pm)) => {
            let (name, version) = pm.split_once('@').unwrap_or((pm.as_str(), ""));
            let major: Option<u32> = version.split('.').next().and_then(|m| m.parse().ok());
            match (name, major) {
                ("npm", _) if !(ylock || plock || pws || yarnrc) => Manager::Npm,
                ("pnpm", _) if !(ylock || nlock || yarnrc) => Manager::Pnpm,
                ("yarn", Some(m)) if m >= 2 && !(plock || nlock || pws) => berry(inv, dir),
                ("yarn", Some(1)) if !(plock || nlock || pws || yarnrc) => Manager::Yarn1,
                _ => Manager::Unknown,
            }
        }
        None => {
            let mut found = Vec::new();
            if nlock {
                found.push(Manager::Npm);
            }
            if ylock {
                let h = head(1);
                if h.contains("__metadata:") && yarnrc {
                    found.push(berry(inv, dir));
                } else if h.contains("yarn lockfile v1") && !yarnrc {
                    found.push(Manager::Yarn1);
                } else {
                    found.push(Manager::Unknown);
                }
            } else if yarnrc {
                found.push(Manager::Unknown);
            }
            if plock || pws {
                found.push(Manager::Pnpm);
            }
            match found.as_slice() {
                [one] => *one,
                _ => Manager::Unknown,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::node_linker;

    #[test]
    fn yarnrc_node_linker_scanner() {
        assert_eq!(
            node_linker(b"nodeLinker: node-modules\n"),
            Ok(Some("node-modules".into()))
        );
        assert_eq!(
            node_linker(b"nodeLinker: \"pnpm\" # c\n"),
            Ok(Some("pnpm".into()))
        );
        assert_eq!(node_linker(b"# c\nenableGlobalCache: true\n"), Ok(None));
        assert_eq!(
            node_linker(b"packageExtensions:\n  x@*:\n    dependencies: {}\n"),
            Ok(None)
        );
        assert_eq!(node_linker(b"- a\n"), Err(()));
        assert_eq!(node_linker(b"nodeLinker: a\nnodeLinker: b\n"), Err(()));
    }
}
