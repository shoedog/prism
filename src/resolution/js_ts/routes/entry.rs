//! Certificate E, slice 2a: the plain subpath of an in-repo workspace package without
//! `exports` (`DESIGN-slice2-narrow.md` section 2 and the round-2 review refusals).
//!
//! For importer `f` and `s = N/sub` with certificate P holding for package directory `D`,
//! the subpath names one file when: `D`'s `package.json` has no `exports`, no
//! `typesVersions` and no object `browser`; `sub` has no empty, `.`, `..` or `node_modules`
//! segment, no trailing `/` and none of `%`, `?`, `#`, `\` (Node resolves a subpath as a URL);
//! no config on `f`'s chain sets `moduleSuffixes`; rule F names one file `w` for `D/sub`; `w`
//! is not an implicit `.mjs`/`.cjs`/`.mts`/`.cts` candidate (Node's CommonJS lookup and tsc
//! `node10` do not try those extensions); Node's CommonJS lookup has no competitor
//! (`D/sub.json`, `D/sub.node`, an extension-less file `D/sub`, `D/sub/index.json`,
//! `D/sub/index.node`); a JavaScript `w` has no declaration beside it (tsc takes the
//! declaration); and no bundler configuration on `f`'s chain can alias the specifier.
//!
//! Profiles (owner-conservative choice): every profile of the design's list must name `w`.
//! Rule F removes the extension-order differences, so only three can name nothing:
//! `node_esm` (Node `import`: no extension or index search, and it executes no TypeScript
//! file), `node_cjs` (Node `require`: `X`, `X.js`, `X/index.js` and the spelled file, no
//! TypeScript file) and `ts_node16` for an ES-format importer (no extension or index search).
//! A binding with such a cell is refused (`profile_cell`) and the cells are counted.
use super::manifest::RouteInventory;
use super::rule_f::RuleF;
use super::{PackageReason, UnknownReason};

/// A resolution profile of the design's closed list that can name nothing for a subpath.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    NodeEsm,
    NodeCjs,
    TsNode16,
}

/// How rule F reached the winner from the path `p`.
#[derive(PartialEq, Eq)]
enum Found {
    Spelled,
    Substituted,
    Appended,
    Index,
}

fn ext(p: &str) -> &str {
    let name = p.rsplit('/').next().unwrap_or(p);
    name.rfind('.').map_or("", |i| &name[i..])
}

fn found(p: &str, w: &str) -> Found {
    if w == p {
        Found::Spelled
    } else if w.starts_with(&format!("{p}/index.")) {
        Found::Index
    } else if w
        .strip_prefix(p)
        .is_some_and(|rest| rest.starts_with('.') && !rest[1..].contains('.'))
    {
        Found::Appended
    } else {
        Found::Substituted
    }
}

fn subpath_valid(sub: &str) -> bool {
    !sub.ends_with('/')
        && !sub.contains(['%', '?', '#', '\\'])
        && sub
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && s != "node_modules")
}

/// ES format of the importer as TypeScript `node16` reads it: `.mts`/`.mjs`, or a `.ts`,
/// `.tsx`, `.js`, `.jsx` file whose nearest `package.json` has `"type": "module"`.
pub(super) fn importer_is_esm(inv: &RouteInventory, importer: &str) -> bool {
    use super::super::paths_syntax::dir;
    match ext(importer) {
        ".mts" | ".mjs" => return true,
        ".cts" | ".cjs" => return false,
        _ => {}
    }
    let mut d = dir(importer);
    loop {
        if inv.packages.contains_key(d) {
            return inv
                .pkg(d)
                .and_then(|p| p.get("type"))
                .is_some_and(|t| t == "module");
        }
        if d.is_empty() {
            return false;
        }
        d = dir(d);
    }
}

/// What certificate E needs besides the package directory and the subpath.
pub(super) struct Inputs<'a> {
    pub(super) f: &'a RuleF<'a>,
    pub(super) inv: &'a RouteInventory,
    pub(super) importer: &'a str,
    pub(super) module_suffixes: bool,
    pub(super) bundler_config: bool,
    pub(super) esm_entry: Option<&'a dyn Fn(&str) -> bool>,
}

/// The entry decision: the file rule F named (when it named one) and either the cells that
/// refuse it or the refusal.
pub(super) struct Entry {
    pub(super) file: Option<String>,
    /// The profiles naming nothing for the file rule F named (also on a late refusal).
    pub(super) cells: Vec<Profile>,
    pub(super) outcome: Result<Vec<Profile>, PackageReason>,
}

fn refuse(reason: PackageReason) -> Entry {
    Entry {
        file: None,
        cells: Vec::new(),
        outcome: Err(reason),
    }
}

/// Certificate E for `(D, sub)`; `sub` empty is the bare package name.
pub(super) fn subpath(x: &Inputs<'_>, pkg_dir: &str, sub: &str) -> Entry {
    let pkg = x.inv.pkg(pkg_dir);
    let field = |k: &str| pkg.and_then(|p| p.get(k));
    if field("exports").is_some() {
        return refuse(PackageReason::EntryExportsUnmodelled);
    }
    if sub.is_empty() {
        return refuse(PackageReason::EntryRootUnmodelled);
    }
    if field("typesVersions").is_some() {
        return refuse(PackageReason::EntryTypesVersions);
    }
    if field("browser").is_some_and(|b| b.is_object()) {
        return refuse(PackageReason::EntryBrowserMap);
    }
    if !subpath_valid(sub) {
        return refuse(PackageReason::EntrySubpathInvalid);
    }
    if x.module_suffixes {
        return refuse(PackageReason::EntryModuleSuffixes);
    }
    let p = if pkg_dir.is_empty() {
        sub.to_owned()
    } else {
        format!("{pkg_dir}/{sub}")
    };
    // Node's CommonJS lookup and tsc `node10` never try these extensions implicitly, and
    // prism does not index them: a present candidate refuses before rule F (round-2 review).
    let implicit = [".mjs", ".cjs", ".mts", ".cts"]
        .iter()
        .flat_map(|e| [format!("{p}{e}"), format!("{p}/index{e}")]);
    if implicit.into_iter().any(|c| x.f.present(&c)) {
        return refuse(PackageReason::EntryImplicitExtension);
    }
    let w = match x.f.path(&p) {
        Ok(w) => w,
        Err(r) => {
            return refuse(match r {
                UnknownReason::RouteAmbiguous => PackageReason::EntryAmbiguous,
                UnknownReason::DeclarationOnly => PackageReason::EntryDeclarationOnly,
                UnknownReason::DirectoryPackage => PackageReason::EntryDirManifest,
                _ => PackageReason::EntryNoFile,
            })
        }
    };
    let how = found(&p, &w);
    let e = ext(&w);
    let implicit = matches!(how, Found::Appended | Found::Index);
    let with_file = |outcome| Entry {
        file: Some(w.clone()),
        cells: Vec::new(),
        outcome,
    };
    if implicit && matches!(e, ".mjs" | ".cjs" | ".mts" | ".cts") {
        return with_file(Err(PackageReason::EntryImplicitExtension));
    }
    let competitors = [
        format!("{p}.json"),
        format!("{p}.node"),
        format!("{p}/index.json"),
        format!("{p}/index.node"),
    ];
    if (how != Found::Spelled && x.f.present(&p)) || competitors.iter().any(|c| x.f.present(c)) {
        return with_file(Err(PackageReason::EntryNodeCompetitor));
    }
    if matches!(e, ".js" | ".jsx" | ".mjs" | ".cjs") {
        let stem = &w[..w.len() - e.len()];
        let declarations = [".d.ts", ".d.mts", ".d.cts"].map(|d| format!("{stem}{d}"));
        if x.f.declaration_exists(&p) || declarations.iter().any(|d| x.f.present(d)) {
            return with_file(Err(PackageReason::EntryDeclarationCompetitor));
        }
    }
    let executable = matches!(e, ".js" | ".mjs" | ".cjs");
    let mut cells = Vec::new();
    if !(executable && how == Found::Spelled) {
        cells.push(Profile::NodeEsm);
    }
    let cjs_found = how == Found::Spelled
        || (how == Found::Appended && e == ".js")
        || (how == Found::Index && e == ".js");
    if !(executable && cjs_found) {
        cells.push(Profile::NodeCjs);
    }
    if importer_is_esm(x.inv, x.importer) && matches!(how, Found::Appended | Found::Index) {
        cells.push(Profile::TsNode16);
    }
    // The cells are computed before the two late refusals so the counters show what the
    // wider decision-4 choice would face on every row rule F named a file for.
    let late = if x.bundler_config {
        Some(PackageReason::BundlerConfigUninspected)
    } else if x.esm_entry.is_some_and(|esm| !esm(&w)) {
        Some(PackageReason::EntryNotEsm)
    } else {
        None
    };
    Entry {
        file: Some(w.clone()),
        cells: cells.clone(),
        outcome: match late {
            Some(reason) => Err(reason),
            None => Ok(cells),
        },
    }
}

/// The directories holding a bundler configuration file (computed once per router).
pub(super) fn bundler_dirs(
    entries: &std::collections::BTreeMap<String, u8>,
) -> std::collections::BTreeSet<String> {
    entries
        .iter()
        .filter(|(p, kind)| {
            **kind != 1 && super::occupancy::bundler_config_name(p.rsplit('/').next().unwrap_or(p))
        })
        .map(|(p, _)| super::super::paths_syntax::dir(p).to_owned())
        .collect()
}

/// Whether a bundler configuration on the importer's chain (or a `package.json` alias key
/// there) could alias the specifier: such a configuration is not read (round-2 review).
pub(super) fn bundler_config(
    dirs: &std::collections::BTreeSet<String>,
    inv: &RouteInventory,
    importer: &str,
) -> bool {
    use super::super::paths_syntax::dir;
    let mut d = dir(importer);
    loop {
        if dirs.contains(d)
            || inv.pkg(d).is_some_and(|p| {
                super::occupancy::BUNDLER_PACKAGE_KEYS
                    .iter()
                    .any(|k| p.get(*k).is_some())
            })
        {
            return true;
        }
        if d.is_empty() {
            return false;
        }
        d = dir(d);
    }
}
