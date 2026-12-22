//! Specifier syntax and certificate N: a specifier that names nothing in the repository.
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

const DEP_MAPS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

/// The declaration of `name` in one `package.json`, first dependency map first.
pub(super) fn declared<'v>(pkg: &'v serde_json::Value, name: &str) -> Vec<&'v serde_json::Value> {
    DEP_MAPS
        .iter()
        .filter_map(|m| pkg.get(*m)?.get(name))
        .collect()
}

/// A version a registry serves: not a workspace, path, git or URL reference.
fn registry_range(v: &serde_json::Value) -> bool {
    let Some(s) = v.as_str() else { return false };
    let s = s.trim();
    let path_or_url = [
        "workspace:",
        "link:",
        "file:",
        "portal:",
        "git",
        "http:",
        "https:",
        "ssh:",
        ".",
        "/",
    ]
    .iter()
    .any(|p| s.starts_with(p));
    // `user/repo` is a GitHub shorthand; `npm:` aliases and pnpm `catalog:` stay registry.
    let shorthand = s.contains('/') && !s.starts_with("npm:") && !s.starts_with("catalog:");
    !path_or_url && !shorthand
}

/// Certificate N for a package specifier whose name has no in-repo `package.json` (the
/// caller checked the inventory and the configs): the name, or `@types/<name>`, is declared
/// with a registry range in the importer's nearest or an ancestor `package.json`.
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
    let mut found_other = false;
    let mut d = dir(importer);
    loop {
        if let Some(pkg) = inv.pkg(d) {
            for v in declared(pkg, name).into_iter().chain(declared(pkg, &types)) {
                if registry_range(v) {
                    return Ok(ExternalKind::Dependency);
                }
                found_other = true;
            }
        }
        if d.is_empty() {
            break;
        }
        d = dir(d);
    }
    Err(if found_other {
        UnknownReason::DependencyNotRegistry
    } else {
        UnknownReason::Undeclared
    })
}

/// TypeScript's Classic resolution (the default for `module` `esnext`/`es2015` without
/// `moduleResolution`) walks up from the importer and binds `<dir>/<specifier>.ts` (and
/// `.tsx`, `.d.ts`; `.js`/`.jsx` under `allowJs`) before any package: such a file makes a
/// package specifier unproven, never external.
pub(super) fn classic_candidate(
    importer: &str,
    spec: &str,
    present: &dyn Fn(&str) -> bool,
) -> bool {
    use super::super::paths_syntax::{dir, norm};
    let mut d = dir(importer);
    loop {
        if let Some(base) = norm(d, spec) {
            // Classic appends its extensions and, for a spelled emitted extension, also
            // substitutes the source ones (`x.js` -> `x.ts`, `x.tsx`, `x.d.ts`: round-2 review).
            let stem = [".js", ".jsx", ".mjs", ".cjs"]
                .iter()
                .find_map(|e| base.strip_suffix(e));
            if [".ts", ".tsx", ".d.ts", ".js", ".jsx"]
                .iter()
                .any(|e| present(&format!("{base}{e}")))
                || stem.is_some_and(|s| {
                    [".ts", ".tsx", ".d.ts", ".mts", ".d.mts", ".cts", ".d.cts"]
                        .iter()
                        .any(|e| present(&format!("{s}{e}")))
                })
            {
                return true;
            }
        }
        if d.is_empty() {
            return false;
        }
        d = dir(d);
    }
}
