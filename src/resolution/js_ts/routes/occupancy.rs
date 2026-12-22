//! The non-source files certificate E of slice 2a reads (they are not indexed, so a change
//! to them reaches no file hash): Node competitors inside workspace packages (`*.json`,
//! `*.node`, extension-less files) and the bundler configurations that refuse a package
//! route (`BUNDLER_CONFIGS`). Their occupancy joins the snapshot topology.
use super::manifest::RouteInventory;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Bundler, test-runner and transpiler configurations whose module aliases prism does not
/// read (webpack `resolve.alias`, vite `resolve.alias`, jest `moduleNameMapper`, babel
/// `module-resolver`, ...). A file with one of these stems and a JS/TS/JSON extension.
const BUNDLER_STEMS: [&str; 19] = [
    "webpack.config",
    "vite.config",
    "vitest.config",
    "next.config",
    "rollup.config",
    "rspack.config",
    "rsbuild.config",
    "craco.config",
    "babel.config",
    "metro.config",
    "nuxt.config",
    "svelte.config",
    "astro.config",
    "remix.config",
    "docusaurus.config",
    "jest.config",
    "esbuild.config",
    "tsup.config",
    "electron.vite.config",
];
const BUNDLER_EXTS: [&str; 7] = [".js", ".cjs", ".mjs", ".ts", ".cts", ".mts", ".json"];
const BUNDLER_FILES: [&str; 5] = [
    ".babelrc",
    ".babelrc.js",
    ".babelrc.cjs",
    ".babelrc.json",
    ".parcelrc",
];
/// `package.json` keys that configure module aliases (parcel `alias`, jest, babel).
pub(super) const BUNDLER_PACKAGE_KEYS: [&str; 3] = ["alias", "jest", "babel"];

pub(super) fn bundler_config_name(name: &str) -> bool {
    BUNDLER_FILES.contains(&name)
        || BUNDLER_STEMS.iter().any(|stem| {
            name.strip_prefix(stem)
                .is_some_and(|ext| BUNDLER_EXTS.contains(&ext))
        })
}

fn competitor_name(name: &str) -> bool {
    name.ends_with(".json") || name.ends_with(".node") || !name.contains('.')
}

/// The topology entry: `None` when the inventory contributes none (no JS-family sources).
pub(crate) fn topology(
    inv: &RouteInventory,
    entries: &BTreeMap<String, u8>,
) -> Option<(String, String)> {
    inv.topology()?;
    let members: BTreeSet<&str> = inv
        .packages
        .keys()
        .map(String::as_str)
        .filter(|d| !d.is_empty())
        .collect();
    let in_member = |p: &str| {
        let mut d = super::super::paths_syntax::dir(p);
        loop {
            if d.is_empty() {
                return false;
            }
            if members.contains(d) {
                return true;
            }
            d = super::super::paths_syntax::dir(d);
        }
    };
    let mut h = Sha256::new();
    h.update(b"js-module-routes-occupancy-v1");
    for (p, kind) in entries {
        let name = p.rsplit('/').next().unwrap_or(p);
        if *kind != 1 && (bundler_config_name(name) || (competitor_name(name) && in_member(p))) {
            h.update(p.as_bytes());
            h.update([0, *kind]);
        }
    }
    Some((
        "js_paths_module_routes_occupancy".into(),
        format!("{:x}", h.finalize()),
    ))
}
