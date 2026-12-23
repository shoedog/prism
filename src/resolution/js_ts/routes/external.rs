//! Specifier syntax and certificate N: a specifier that names nothing in the repository.
use super::manager::{override_conflicts, override_spec, overrides};
use super::manifest::RouteInventory;
use super::{ExternalKind, UnknownReason};

/// Node's builtin modules, importable bare or with the `node:` prefix.
const BUILTINS: &[&str] = &[
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "domain",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "inspector/promises",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "timers",
    "timers/promises",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];
/// Builtins that exist only under the `node:` prefix.
const PREFIX_ONLY: &[&str] = &["sea", "sqlite", "test", "test/reporters"];

/// `node:` specifier, or a bare builtin name.
pub(super) fn builtin(spec: &str) -> bool {
    match spec.strip_prefix("node:") {
        Some(rest) => BUILTINS.contains(&rest) || PREFIX_ONLY.contains(&rest),
        None => BUILTINS.contains(&spec),
    }
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-')
}

/// Package name and subpath (`""` for the root) of a package-style specifier:
/// `@scope/name[/sub]` or `name[/sub]` with npm name characters.
pub(crate) fn package_name(spec: &str) -> Option<(&str, &str)> {
    let (name_len, rest_start) = if let Some(scoped) = spec.strip_prefix('@') {
        let slash = scoped.find('/')?;
        let after = &scoped[slash + 1..];
        let end = after.find('/').unwrap_or(after.len());
        if slash == 0 || end == 0 {
            return None;
        }
        (1 + slash + 1 + end, 1 + slash + 1 + end)
    } else {
        let end = spec.find('/').unwrap_or(spec.len());
        if end == 0 {
            return None;
        }
        (end, end)
    };
    let name = &spec[..name_len];
    if !name
        .trim_start_matches('@')
        .chars()
        .all(|c| name_char(c) || c == '/')
    {
        return None;
    }
    let rest = spec[rest_start..].strip_prefix('/').unwrap_or("");
    Some((name, rest))
}

/// The syntactic npm-specifier test of the census (`npm` flag): package-style name, no
/// `:` or `!` anywhere.
pub(super) fn npm_specifier(spec: &str) -> bool {
    !spec.contains([':', '!']) && package_name(spec).is_some()
}

/// The dependency maps of a `package.json` that install a package.
const INSTALLED_MAPS: [&str; 3] = ["dependencies", "devDependencies", "optionalDependencies"];

/// The installed declarations of `name` in one `package.json`, first dependency map first.
pub(super) fn installed<'v>(
    pkg: &'v serde_json::Value,
    name: &'v str,
) -> impl Iterator<Item = &'v serde_json::Value> {
    INSTALLED_MAPS
        .iter()
        .filter_map(move |m| pkg.get(*m)?.get(name))
}

/// Comparators of an npm semver range: `^1.2`, `>=1 <3 || ~4.1`, `1.x`, `1.0.0 - 2`, `*`.
pub(super) fn semver_range(s: &str) -> bool {
    s.split("||").all(|part| {
        part.split_whitespace().all(|t| {
            let v = t.trim_start_matches(['^', '~', '>', '<', '=']);
            let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
            // An operator may stand apart from its version, and `-` joins a hyphen range.
            v.is_empty()
                || t == "-"
                || (v.starts_with(|c: char| c.is_ascii_digit() || matches!(c, 'x' | 'X' | '*'))
                    && v.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '*')))
        })
    })
}

/// A version the registry serves, as a closed list: a semver range, a dist-tag, an `npm:`
/// alias, a pnpm `catalog:` entry, or a yarn `patch:` of such a version. Paths, URLs, git
/// references, `workspace:` and every other protocol are not on it.
fn registry_range(s: &str) -> bool {
    let s = s.trim();
    let tag = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    if let Some(rest) = s.strip_prefix("npm:") {
        let version = rest
            .get(1..)
            .and_then(|r| r.split_once('@'))
            .map(|(_, v)| v);
        return package_name(rest.split('@').next().unwrap_or("")).is_some() && version.is_none()
            || version.is_some_and(|v| semver_range(v) || tag(v));
    }
    if let Some(rest) = s.strip_prefix("patch:") {
        let version = rest.get(1..).and_then(|r| r.split_once('@'));
        let version = version
            .and_then(|(_, v)| v.split('#').next())
            .unwrap_or(".");
        let version = version.strip_prefix("npm%3A").unwrap_or(version);
        let version = version.replace("%5E", "^");
        return semver_range(&version) || tag(&version);
    }
    s.starts_with("catalog:") || semver_range(s) || tag(s)
}

/// Certificate N for a package specifier whose name has no in-repo `package.json` (the
/// caller checked the inventory and the configs). The nearest `package.json` above the
/// importer that declares the name governs, and all its declarations must be registry
/// ranges; `@types/<name>` stands in only when no ancestor declares the name itself. A root
/// override of the name must be a registry range, and npm's `$name` counts as the spec it
/// references ([`override_spec`]); one npm refuses to install proves nothing.
pub(super) fn certificate_n(
    inv: &RouteInventory,
    importer: &str,
    name: &str,
) -> Result<ExternalKind, UnknownReason> {
    use super::super::paths_syntax::dir;
    let types = format!(
        "@types/{}",
        name.strip_prefix('@')
            .map(|s| s.replacen('/', "__", 1))
            .unwrap_or_else(|| name.to_owned())
    );
    let governing = |name: &str| {
        let mut d = dir(importer);
        loop {
            if let Some(pkg) = inv.pkg(d) {
                let peer = pkg.get("peerDependencies").and_then(|m| m.get(name));
                let mut all = installed(pkg, name).chain(peer).peekable();
                if all.peek().is_some() {
                    return Some(all.all(|v| v.as_str().is_some_and(registry_range)));
                }
            }
            if d.is_empty() {
                return None;
            }
            d = dir(d);
        }
    };
    match governing(name).or_else(|| governing(&types)) {
        None => return Err(UnknownReason::Undeclared),
        Some(false) => return Err(UnknownReason::DependencyNotRegistry),
        Some(true) => {}
    }
    let mut d = dir(importer);
    loop {
        let replaced = overrides(inv, d, name)?;
        for r in &replaced {
            let spec = override_spec(inv, importer, d, r).ok_or(UnknownReason::OverrideUnread)?;
            if !registry_range(spec) {
                return Err(UnknownReason::DependencyNotRegistry);
            }
            if override_conflicts(inv, d, name, r, spec) {
                return Err(UnknownReason::OverrideUnread);
            }
        }
        if d.is_empty() {
            return Ok(ExternalKind::Dependency);
        }
        d = dir(d);
    }
}

/// TypeScript's Classic resolution (the default for `module` `esnext`/`es2015` without
/// `moduleResolution`) walks up from the importer and binds `<dir>/<specifier>` with a
/// source or declaration extension added, or put in place of an emitted one (`.js` to
/// `.ts`, `.tsx`, `.d.ts`), before any package: such a file makes a package specifier
/// unproven, never external and never the workspace package. Classic reads no directory
/// index.
pub(super) fn classic_candidate(
    importer: &str,
    spec: &str,
    present: &dyn Fn(&str) -> bool,
) -> bool {
    use super::super::paths_syntax::{dir, norm};
    let mut names: Vec<String> = [".ts", ".tsx", ".d.ts", ".js", ".jsx"]
        .iter()
        .map(|e| format!("{spec}{e}"))
        .collect();
    for (emitted, sources) in [
        (".js", &[".ts", ".tsx", ".d.ts"][..]),
        (".jsx", &[".tsx", ".ts", ".d.ts"][..]),
        (".mjs", &[".mts", ".d.mts"][..]),
        (".cjs", &[".cts", ".d.cts"][..]),
    ] {
        if let Some(stem) = spec.strip_suffix(emitted) {
            names.extend(sources.iter().map(|s| format!("{stem}{s}")));
        }
    }
    let spelled = [
        ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json",
    ];
    if spelled.iter().any(|e| spec.ends_with(e)) {
        names.push(spec.to_owned());
    }
    let mut d = dir(importer);
    loop {
        if names
            .iter()
            .any(|n| norm(d, n).is_some_and(|p| present(&p)))
        {
            return true;
        }
        if d.is_empty() {
            return false;
        }
        d = dir(d);
    }
}

#[cfg(test)]
mod tests {
    use super::registry_range;

    #[test]
    fn registry_ranges_are_a_closed_list() {
        for yes in [
            "",
            "*",
            "^1.2.3",
            ">= 1.2 <3",
            "1.x || 2",
            "1.0.0 - 2.0.0",
            "v1.2.3-rc.1+b",
            "next",
            "npm:@a/b@^1.0.0",
            "npm:b",
            "catalog:react18",
            "patch:@a/b@npm%3A1.2.3#~/p.patch",
        ] {
            assert!(registry_range(yes), "{yes}");
        }
        for no in [
            "workspace:*",
            "file:x",
            "user/repo",
            "git+ssh://h/r",
            "https://h/x.tgz",
            "../x",
            "C:\\x",
            "npm:b@file:x",
            "patch:b@workspace%3A.#p",
            "jsr:^1",
            "1.0.0/x",
        ] {
            assert!(!registry_range(no), "{no}");
        }
    }
}
