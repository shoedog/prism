//! js-modules (#352): the module route of a JS/TS import specifier.
//!
//! Contract. [`JsModuleRouter::js_module_route`]`(importer, specifier)` answers, for one
//! importer file and one specifier, one of the four classes below. The table is POSITIVE: it
//! lists what is proven to resolve, and every other shape is `Unknown` with a named reason.
//! - `File { file, proof }`: exactly one in-repo source file (rule F, `routes/rule_f.rs`).
//!   `File` names the file that runs; a `.d.ts` describes it and never competes. Proofs: the
//!   relative form; `Alias`, certificate A (`routes/alias.rs`) for a specifier a tsconfig
//!   `paths` key claims; and `PackageSource`, certificate E (`routes/entry.rs`) for an exact
//!   `exports` key of a workspace package that names a source file. The other forms of a
//!   package entry are not read.
//! - `InRepoPackage { dir, reason }`: certificate P (`routes/identity.rs`): the specifier names
//!   the in-repo workspace package at `dir`; certificate E names no file, for `reason`.
//! - `External { kind }`: certificate N (`routes/external.rs`): `Builtin` (a `node:` specifier or
//!   a Node builtin name nothing in the repository claims) or `Dependency` (the nearest
//!   `package.json` that declares the name does so only with registry versions).
//! - `Unknown { reason }`: unproven, never external.
//!
//! Resolver profiles covered: Node ESM and CommonJS, TypeScript `node10`, `node16`, `bundler`
//! and Classic. Two profiles that name different files refuse; a profile that names nothing
//! does not (owner decision D4 of 2026-12-22; no profile is recorded).
//!
//! Rule F: the candidates are the path itself with a source extension, its emitted-name
//! substitution (`.js` to `.ts`/`.tsx`, ..) and the path plus an extension some profile adds
//! (never `.cjs`/`.cts`; `.mjs`, `.mts` and `.jsx` only without a directory index). A file on
//! disk that is not indexed competes, as do `x.json`, `x.node` and an extension-less `x` where
//! Node reads them first, and platform variants (`x.native.ts`). A file candidate wins over the
//! directory of the same path only when that holds no `package.json` and no index of the other
//! family (TypeScript against JavaScript). `.`, `..` and a trailing `/` read the directory only.
//! Two candidates refuse; a declaration file alone refuses.
//!
//! Certificate P: one `package.json` of that name in a complete inventory, its directory
//! matched by the nearest workspace manifest, and a link: a declared member counts as linked
//! (owner decision D2) exactly where the package manager's own table says so
//! (`identity::links`, `routes/manager.rs`).
//!
//! A specifier that a TypeScript config which can govern the importer (`routes/configs.rs`)
//! claims, or may claim because it cannot be read, is certificate A's alone: its file or one of
//! its reasons (`alias_*`, `no_file`, `ambient_claim`, `ambient_unread`, `browser_map`), never a
//! package or external route.
//!
//! Certificates P and E are asked first for a specifier that no config claims and no bundler or
//! test-runner table above the importer names or may name. Where E names no file, the claims on
//! every specifier no config claims are asked, in this order (`decide`): `#` imports; an exact
//! `declare module`; a bundler, jest or
//! babel configuration on the chain whose text declares, in a table `routes/bundler.rs` reads,
//! an entry naming the package, or that cannot be read (option (b)); a `browser` map; TypeScript's Classic walk;
//! then P; then, for N only, a `declare module` pattern with `*` and an in-repo package of a
//! builtin's name.
//!
//! Assumed and not refused (known limits): a base config outside the repository claims nothing
//! (counted, `alias_external_parent`); a bundler entry whose name is computed (counted,
//! `bundler_computed_alias`), added by a plugin or an imported file, mapping a relative
//! specifier, or written in a form or a file `routes/bundler.rs` lists as not read;
//! TypeScript's substitutions `x.jsx` to `x.ts` and `x.css` to `x.d.css.ts`; the installed tree (a registry copy nested below the root link, a package manager
//! setting of the home directory or environment); `.mts`/`.cts` files (not indexed, they only
//! compete); other extensions (`.vue`, `.css`) and case-folded names. A specifier prism records
//! no import binding for (a side-effect or dynamic import) has no row.
//!
//! One resolution decision depends on this table: an ESM named or default import binds through
//! its `Alias` and `PackageSource` rows where the merged paths lane has none
//! (`path_modules.rs`); the walk from `super.m()` does not take a `PackageSource` row. The props
//! of a JSX element through such an import also read the row's `limits.bundler_elsewhere`
//! (`certified_props.rs`, #1256). The call-graph
//! build computes it after `apply_js_paths` (`CallGraph::apply_js_module_routes`) and keeps it as
//! `CallGraph::js_module_routes` (read with
//! [`CallGraph::js_module_route`](crate::call_graph::CallGraph::js_module_route)); `nav
//! call-stats` counts it per import binding (`js_module_routes`). Consumers: track js-calls
//! (non-relative module step, `iq_external_specifier`), lane 9 argument following.
mod alias;
#[cfg(test)]
mod alias_reader_tests;
#[cfg(test)]
mod alias_review_tests;
#[cfg(test)]
mod alias_round2_tests;
#[cfg(test)]
pub(crate) mod alias_tests;
mod bundler;
mod configs;
#[cfg(test)]
mod coverage_tests;
mod entry;
#[cfg(test)]
mod entry_store_tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod entry_use_tests;
mod external;
mod identity;
mod manager;
pub(crate) mod manifest;
mod pnpm_overrides;
#[cfg(test)]
mod round1_tests;
#[cfg(test)]
mod round2_tests;
#[cfg(test)]
mod round3_tests;
mod rule_f;
mod stats;
#[cfg(test)]
mod tests;

use super::path_modules::PathVia;
use super::paths::Resolver;
use crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot;
use std::collections::{BTreeMap, BTreeSet};

pub use alias::AliasLimits;
pub use manager::Manager;
pub(in crate::resolution) use rule_f::ts_source;
pub(crate) use stats::route_stats;

/// Where a JS/TS import specifier leads, for one importer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JsModuleRoute {
    File { file: String, proof: RouteProof },
    InRepoPackage { dir: String, reason: PackageReason },
    External { kind: ExternalKind },
    Unknown { reason: UnknownReason },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteProof {
    Relative,
    Alias,
    PackageSource,
    PackageTwinTsc,
    PackageTwinLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalKind {
    Builtin,
    Dependency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageReason {
    /// A form of the package entry that certificate E (`routes/entry.rs`) does not read.
    EntryUncertified,
    /// The `exports` value is no indexed `.ts`/`.tsx` file as written (a build output, usually).
    EntryNoSource,
    /// The plain subpath, which tools without `exports` read, names something else.
    EntryAmbiguous,
    /// Another route may name another file (E4 of `routes/entry.rs`).
    EntryConflict,
    /// `moduleSuffixes` or `rootDirs` in a config of the importer.
    EntryConfigOption,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    RouteAmbiguous,
    DeclarationOnly,
    NoFile,
    DirectoryPackage,
    OutsideRoot,
    /// A config on the importer's chain claims the specifier, or a config on it (or a
    /// parent it extends) could not be read; certificate A is slice 1.
    AliasMayClaim,
    /// A TypeScript file declares `declare module '<specifier>'` exactly, or (certificate N
    /// only) a `*` pattern that matches it.
    AmbientClaim,
    /// A bare Node builtin name that an in-repo package also carries.
    BuiltinCollision,
    /// TypeScript's Classic walk finds `<dir>/<specifier>.ts` (or `.tsx`, `.d.ts`, `.js`,
    /// `.jsx`) above the importer.
    ClassicCandidate,
    PkgNameDuplicate,
    PkgNoManifest,
    PkgNotMember,
    ManifestGlobUnsupported,
    ManifestAmbiguous,
    ManifestUnreadable,
    PkgDeclaredElsewhere,
    PkgUndeclaredPnpm,
    /// The package manager, or its settings, do not show that the member is linked.
    LinkUnproven,
    /// `workspace:<other>@<range>` installs another member under this name.
    LinkAlias,
    /// The declaring `package.json` is neither a workspace member nor the root.
    LinkDeclarerNotMember,
    /// `moduleSuffixes` in a config of the importer.
    ModuleSuffixes,
    /// `rootDirs` in a config of the importer: a relative specifier may name a file under
    /// another root.
    RootDirs,
    /// A `browser` map in `package.json` replaces the module in some bundles.
    BrowserMap,
    /// A bundler configuration on the importer's chain spells an alias of the specifier.
    BundlerAlias,
    /// A bundler configuration on the importer's chain could not be read or parsed.
    BundlerConfigUnread,
    InventoryIncomplete,
    Undeclared,
    DependencyNotRegistry,
    /// An override this module does not read: a `$name` of the package that names no single
    /// spec of the npm install root, an npm override of the root's own dependency to another
    /// spec (npm refuses the install), or a `pnpm-workspace.yaml` outside the subset of
    /// `routes/pnpm_overrides.rs`.
    OverrideUnread,
    PackageImports,
    SpecifierOther,
    // Certificate A (`routes/alias.rs`), the closed list of slice 1a.
    /// `#..`, `node:..` or a Node builtin that a config also claims.
    AliasSpecifierForm,
    /// A config above the importer, or a parent of it, is missing, malformed or outside what
    /// certificate A reads.
    AliasConfigUnread,
    AliasConfigExternalParent,
    /// `moduleSuffixes`, `rootDirs` or `customConditions`.
    AliasConfigOption,
    AliasTargetList,
    AliasKeyTie,
    /// Claimed through `baseUrl` alone.
    AliasBaseUrl,
    /// No config in the nearest directory that has one claims the specifier.
    AliasNearestSilent,
    AliasConfigsDisagree,
    AliasCandidateUncertifiable,
    AliasCandidateAmbiguous,
    AliasTargetDirManifest,
    AliasDeclaredDependency,
    AliasClassicCandidate,
    AliasPackageConflict,
    /// A type input or a `node_modules` above the checkout may declare the specifier.
    AmbientUnread,
    AliasBundlerConflict,
    AliasBundlerUnread,
}

/// How certificate P linked the package to the importer (counted, not part of the route).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkProof {
    WorkspaceProtocol,
    Star,
    Path,
    Version,
    Hoisted,
    SelfReference,
}

/// The specifier class of the design's census (`census/A-CLASSES.md`, first match of
/// relative, builtin, alias, workspace, npm, other), kept beside the route for comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecClass {
    Relative,
    Builtin,
    Alias,
    Workspace,
    Npm,
    Other,
}

/// One row of the route table.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RouteRecord {
    pub route: JsModuleRoute,
    pub class: SpecClass,
    pub link: Option<LinkProof>,
    /// The importer's config chain passes a base config from outside the repository,
    /// assumed to claim nothing (counted as `alias_external_parent`).
    #[serde(default)]
    pub external_parent: bool,
    /// The manager that installs the workspace of a proven link.
    #[serde(default)]
    pub manager: Option<Manager>,
    /// A bundler configuration on the chain computes an alias whose name it does not spell
    /// (counted as `bundler_computed_alias` for a proven route).
    #[serde(default)]
    pub computed_alias: bool,
    /// The known limits an alias route touches.
    #[serde(default)]
    pub limits: AliasLimits,
}

/// The route table of a call graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JsModuleRoutes {
    pub rows: BTreeMap<(String, String), RouteRecord>,
    /// The file and directory names the rows were computed over
    /// (`JsPathsSnapshot::entry_names`): the names no topology entry holds.
    names: Option<String>,
    /// Alias rows whose exported callable lies in a referenced project although the row's
    /// file does not (counted in `alias_reference_output`).
    #[serde(default)]
    terminal_referenced: BTreeSet<(String, String)>,
}

/// Answers routes over one snapshot and one indexed file set; memoizes config reads.
pub struct JsModuleRouter<'a> {
    snapshot: &'a JsPathsSnapshot,
    indexed: &'a BTreeSet<String>,
    configs: configs::Configs<'a>,
    bundlers: bundler::Bundlers<'a>,
    ambient: BTreeSet<String>,
    /// `ambient` with the declarations installed packages carry (certificate A only).
    ambient_anywhere: BTreeSet<String>,
    alias_memo: alias::Memo,
}

/// The names of `declare module '<name>'` in indexed TS files, `*` patterns included.
pub fn ambient_names<'f>(
    files: impl IntoIterator<Item = (&'f String, &'f crate::ast::ParsedFile)>,
) -> BTreeSet<String> {
    use crate::resolution::js_ts::paths_snapshot::{ambient_candidate, ambient_patterns};
    let mut out = BTreeSet::new();
    for (_, parsed) in files {
        if matches!(
            parsed.language,
            crate::languages::Language::TypeScript | crate::languages::Language::Tsx
        ) && ambient_candidate(&parsed.source)
        {
            out.extend(ambient_patterns(&parsed.source).0);
        }
    }
    out
}

/// Whether `file` is all that a resolver could take for the path `p`.
pub(crate) fn sole_occupant(snapshot: &JsPathsSnapshot, p: &str, file: &str) -> bool {
    alias::candidate::sole(p, file, &|n| snapshot.occupancy(n)) && !browser_swaps(snapshot, file)
}

pub(crate) fn is_relative(spec: &str) -> bool {
    spec == "." || spec == ".." || spec.starts_with("./") || spec.starts_with("../")
}

impl<'a> JsModuleRouter<'a> {
    pub fn new(snapshot: &'a JsPathsSnapshot, indexed: &'a BTreeSet<String>) -> Self {
        Self {
            snapshot,
            indexed,
            configs: configs::Configs::new(snapshot),
            bundlers: bundler::Bundlers::new(&snapshot.module_inventory),
            // The snapshot also scanned the directories the indexing walk skips.
            ambient: snapshot
                .ambient
                .iter()
                .filter(|(p, _)| !p.split('/').any(|s| s == "node_modules"))
                .flat_map(|(_, names)| names.iter().cloned())
                .collect(),
            ambient_anywhere: snapshot.ambient.values().flatten().cloned().collect(),
            alias_memo: alias::Memo::default(),
        }
    }

    /// Adds the ambient module names of the indexed files ([`ambient_names`]).
    pub fn with_ambient(mut self, ambient: BTreeSet<String>) -> Self {
        self.ambient_anywhere.extend(ambient.iter().cloned());
        self.ambient.extend(ambient);
        self
    }

    /// Whether a `*` pattern of an ambient module declaration matches `spec`.
    fn ambient_pattern(&self, spec: &str) -> bool {
        self.ambient.iter().any(|n| {
            n.split_once('*').is_some_and(|(pre, post)| {
                spec.len() >= pre.len() + post.len()
                    && spec.starts_with(pre)
                    && spec.ends_with(post)
            })
        })
    }

    /// The relative route: rule F, unless a setting of the importer or of the target's
    /// package makes some profile read another file.
    fn relative(&self, f: &rule_f::RuleF<'_>, importer: &str, spec: &str) -> JsModuleRoute {
        let route = f.relative(importer, spec);
        let JsModuleRoute::File { file, .. } = &route else {
            return route;
        };
        if let Some(reason) = self.configs.other_file(importer) {
            return JsModuleRoute::Unknown { reason };
        }
        if browser_swaps(self.snapshot, file) {
            return JsModuleRoute::Unknown {
                reason: UnknownReason::BrowserMap,
            };
        }
        route
    }

    fn rows(&self, keys: BTreeSet<(String, String)>) -> BTreeMap<(String, String), RouteRecord> {
        keys.into_iter()
            .map(|(file, spec)| {
                let record = self.record(&file, &spec);
                ((file, spec), record)
            })
            .collect()
    }

    /// The route of `specifier` imported by `importer` (repository-relative path).
    pub fn js_module_route(&self, importer: &str, specifier: &str) -> JsModuleRoute {
        self.record(importer, specifier).route
    }

    pub(super) fn strict_relative_file(&self, importer: &str, spec: &str) -> Option<String> {
        if !is_relative(spec) || spec.trim() != spec {
            return None;
        }
        let JsModuleRoute::File { file, .. } = self.js_module_route(importer, spec) else {
            return None;
        };
        let explicit_extension = [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"]
            .iter()
            .any(|ext| spec.ends_with(ext));
        let p = super::paths_syntax::norm(super::paths_syntax::dir(importer), spec)?;
        let index = file
            .strip_prefix(&p)
            .is_some_and(|rest| rest.starts_with('/'));
        if !self.configs.strict_relative_config(importer, index) {
            return None;
        }
        if (!explicit_extension || index) && self.requires_esm_extension(importer)? {
            return None;
        }
        Some(file)
    }

    fn requires_esm_extension(&self, importer: &str) -> Option<bool> {
        if importer.ends_with(".cjs") || importer.ends_with(".cts") {
            return Some(false);
        }
        if importer.ends_with(".mjs") || importer.ends_with(".mts") {
            return Some(true);
        }
        if !importer.ends_with(".js") && !self.configs.may_use_node_esm_rules() {
            return Some(false);
        }
        let mut dir = super::paths_syntax::dir(importer);
        loop {
            if let Some(bytes) = self.snapshot.module_inventory.packages.get(dir) {
                let package = manifest::package_json(bytes.as_deref())?;
                return Some(package.get("type").and_then(|v| v.as_str()) == Some("module"));
            }
            if dir.is_empty() {
                return Some(false);
            }
            dir = super::paths_syntax::dir(dir);
        }
    }

    /// The route with its census class and link proof.
    pub fn record(&self, importer: &str, spec: &str) -> RouteRecord {
        let f = rule_f::RuleF {
            indexed: self.indexed,
            entries: &self.snapshot.entries,
            inv: &self.snapshot.module_inventory,
        };
        if is_relative(spec) {
            return RouteRecord {
                route: self.relative(&f, importer, spec),
                class: SpecClass::Relative,
                link: None,
                external_parent: false,
                manager: None,
                computed_alias: false,
                limits: AliasLimits::default(),
            };
        }
        let inv = &self.snapshot.module_inventory;
        let builtin = external::builtin(spec);
        let npm = external::npm_specifier(spec);
        let named = external::package_name(spec)
            .filter(|_| npm)
            .map(|(n, _)| (n, inv.package_named(n)));
        let claim = self.configs.claim(importer, spec, &|p| f.exists(p));
        let in_repo = matches!(named, Some((_, Ok(Some(_)) | Err(()))));
        let class = if builtin {
            SpecClass::Builtin
        } else if claim.matched == configs::AliasMatch::Claimed {
            SpecClass::Alias
        } else if in_repo {
            SpecClass::Workspace
        } else if npm {
            SpecClass::Npm
        } else {
            SpecClass::Other
        };
        let bundler = self.bundlers.verdict(importer, spec);
        let mut limits = AliasLimits::default();
        // Certificates P and E, only where neither a config nor a table above the importer has
        // a say: those keep their answer. They come before `decide`, since E asks every rival
        // itself (a file for the Classic walk that is the entry's own file is none).
        let unclaimed = claim.matched == configs::AliasMatch::None;
        let silent = matches!(bundler, bundler::Verdict::Silent { .. });
        let package = (unclaimed && silent)
            .then(|| self.package(importer, spec, named.filter(|_| !builtin)))
            .flatten();
        let (route, link) = if let Some((link, Ok((file, l)))) = package {
            limits = l;
            let proof = RouteProof::PackageSource;
            (JsModuleRoute::File { file, proof }, Some(link))
        } else if unclaimed {
            let (mut route, link) = self.decide(importer, spec, &f, bundler, builtin, named);
            // Where E refused, its reason says why a package in the repository names no file.
            if let (JsModuleRoute::InRepoPackage { reason, .. }, Some((_, Err(why)))) =
                (&mut route, package)
            {
                *reason = why;
            }
            (route, link)
        } else {
            let answer = if builtin || spec.starts_with('#') {
                Err(UnknownReason::AliasSpecifierForm)
            } else {
                self.alias(importer, spec)
            };
            let route = match answer {
                Ok((file, l)) => {
                    limits = l;
                    let proof = RouteProof::Alias;
                    JsModuleRoute::File { file, proof }
                }
                Err(reason) => JsModuleRoute::Unknown { reason },
            };
            (route, None)
        };
        let proven = !matches!(route, JsModuleRoute::Unknown { .. });
        RouteRecord {
            route,
            class,
            link: link.map(|(l, _)| l),
            external_parent: claim.external_parent,
            manager: link.map(|(_, m)| m),
            computed_alias: limits.bundler_computed
                || proven && bundler == bundler::Verdict::Silent { computed: true },
            limits,
        }
    }

    /// The route of a specifier no TypeScript config claims.
    fn decide(
        &self,
        importer: &str,
        spec: &str,
        f: &rule_f::RuleF<'_>,
        bundler: bundler::Verdict,
        builtin: bool,
        named: Option<(&str, Result<Option<&str>, ()>)>,
    ) -> (JsModuleRoute, Option<(LinkProof, Manager)>) {
        let unknown = |reason| (JsModuleRoute::Unknown { reason }, None);
        let external = |kind| (JsModuleRoute::External { kind }, None);
        let inv = &self.snapshot.module_inventory;
        if spec.starts_with('#') {
            return unknown(UnknownReason::PackageImports);
        }
        if self.ambient.contains(spec) {
            return unknown(UnknownReason::AmbientClaim);
        }
        if builtin && spec.starts_with("node:") {
            return external(ExternalKind::Builtin);
        }
        let Some((name, identity)) = named else {
            return unknown(UnknownReason::SpecifierOther);
        };
        match bundler {
            bundler::Verdict::Alias => return unknown(UnknownReason::BundlerAlias),
            bundler::Verdict::Unread => return unknown(UnknownReason::BundlerConfigUnread),
            bundler::Verdict::Silent { .. } => {}
        }
        if browser_map(self.snapshot, importer, |_, key| key == name || key == spec) {
            return unknown(UnknownReason::BrowserMap);
        }
        if external::classic_candidate(importer, spec, &|p| f.present(p)) {
            return unknown(UnknownReason::ClassicCandidate);
        }
        match identity {
            Err(()) | Ok(Some(_)) if builtin => unknown(UnknownReason::BuiltinCollision),
            Err(()) => unknown(UnknownReason::PkgNameDuplicate),
            Ok(_) if !inv.complete => unknown(UnknownReason::InventoryIncomplete),
            Ok(Some(dir)) => match identity::certificate_p(inv, importer, name, dir) {
                Ok(link) => (
                    JsModuleRoute::InRepoPackage {
                        dir: dir.to_owned(),
                        reason: PackageReason::EntryUncertified,
                    },
                    Some(link),
                ),
                Err(reason) => unknown(reason),
            },
            Ok(None) if self.ambient_pattern(spec) => unknown(UnknownReason::AmbientClaim),
            Ok(None) if builtin => external(ExternalKind::Builtin),
            Ok(None) => match external::certificate_n(inv, importer, name) {
                Ok(kind) => external(kind),
                Err(reason) => unknown(reason),
            },
        }
    }
}

/// Whether a `browser` map in a `package.json` above `file` has a key `hit` accepts.
fn browser_map(snapshot: &JsPathsSnapshot, file: &str, hit: impl Fn(&str, &str) -> bool) -> bool {
    let dir = super::paths_syntax::dir;
    std::iter::successors(Some(dir(file)), |d| (!d.is_empty()).then(|| dir(d))).any(|d| {
        let map = snapshot.module_inventory.pkg(d);
        let map = map.and_then(|p| p.get("browser")?.as_object());
        map.is_some_and(|m| m.keys().any(|k| hit(d, k)))
    })
}

/// Whether a `browser` map replaces the repository file `file`.
fn browser_swaps(snapshot: &JsPathsSnapshot, file: &str) -> bool {
    let stem = |p: &str| p.rsplit_once('.').map_or(p, |(s, _)| s).to_owned();
    browser_map(snapshot, file, |dir, key| {
        let key = super::paths_syntax::norm(dir, key);
        key.is_some_and(|k| k == *file || k == stem(file) || stem(&k) == stem(file))
    })
}

impl crate::call_graph::CallGraph {
    /// The route table row of `(importer, specifier)`: present for every import binding of a
    /// JS/TS/TSX file when the graph was built with scope inputs, and for relative re-exports
    /// reached while proving a field call.
    pub fn js_module_route(&self, importer: &str, specifier: &str) -> Option<&JsModuleRoute> {
        self.js_module_routes
            .rows
            .get(&(importer.to_owned(), specifier.to_owned()))
            .map(|r| &r.route)
    }

    /// Recompute the route table after `apply_js_paths` (JS-family importers only), and add a
    /// certified row to the path modules for each alias the merged paths lane left open.
    pub(crate) fn apply_js_module_routes(
        &mut self,
        files: &BTreeMap<String, crate::ast::ParsedFile>,
        inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
    ) {
        self.js_module_routes = JsModuleRoutes::default();
        let fallback = JsPathsSnapshot::default();
        let snapshot = inputs.map_or(&fallback, |inputs| &inputs.js_paths_snapshot);
        let keys = inputs
            .map(|_| self.js_module_route_keys())
            .unwrap_or_default();
        let indexed = (!keys.is_empty()).then(|| self.indexed_files.clone());
        let router = indexed.as_ref().map(|indexed| {
            JsModuleRouter::new(snapshot, indexed).with_ambient(ambient_names(files))
        });
        if let Some(router) = &router {
            self.js_module_routes.rows = router.rows(keys);
            self.certify_path_modules(snapshot, &router);
            let terminals = self.certified_terminals();
            self.js_module_routes.terminal_referenced = terminals
                .into_iter()
                .filter(|(importer, _, terminal)| router.terminal_referenced(importer, terminal))
                .map(|(importer, spec, _)| (importer, spec))
                .collect();
        }
        let router = router.unwrap_or_else(|| JsModuleRouter::new(snapshot, &self.indexed_files));
        let mut resolver = Resolver::new(snapshot);
        let mut projects = BTreeMap::new();
        let mut extra = BTreeMap::new();
        self.js_anonymous.super_calls = crate::resolution::super_calls::compute(
            self,
            files,
            &mut |caller, from, spec, file| {
                if !ts_source(file) {
                    return false;
                }
                if is_relative(spec.trim()) {
                    if from != caller && router.configs.other_file(caller).is_some() {
                        return false;
                    }
                    let key = (from.to_owned(), spec.to_owned());
                    let row = self.js_module_routes.rows.get(&key).unwrap_or_else(|| {
                        extra
                            .entry(key)
                            .or_insert_with(|| router.record(from, spec))
                    });
                    matches!(&row.route, JsModuleRoute::File { file: target, .. } if target == file)
                } else if from != caller {
                    let project = projects
                        .entry(caller.to_owned())
                        .or_insert_with(|| resolver.project(caller));
                    let row = self
                        .js_ts_path_modules
                        .get(&(from.to_owned(), spec.to_owned()));
                    matches!((project.as_ref(), row), (Some(project), Some(row))
                        if matches!(&row.via, PathVia::Project(via) if via == project))
                } else {
                    true
                }
            },
        );
        if inputs.is_some() {
            self.js_module_routes.rows.extend(extra);
            self.js_module_routes.names = snapshot.entry_names();
        }
    }

    /// Whether the table of a graph read from the cache is the one a build over `inputs`
    /// computes. The topology key holds the contents the table reads; a route also asks
    /// whether files of any name exist (`x.json`, `sub/logo.svg`, a skipped directory), so
    /// when a name appeared or disappeared the rows are computed again and compared.
    pub fn js_module_routes_current(
        &self,
        files: &BTreeMap<String, crate::ast::ParsedFile>,
        inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
    ) -> bool {
        let Some(inputs) = inputs else {
            return self.js_module_routes.rows.is_empty();
        };
        if self.js_module_routes.names == inputs.js_paths_snapshot.entry_names() {
            return true;
        }
        // The stored keys also include the relative re-exports reached by field proofs.
        let keys: BTreeSet<_> = self.js_module_routes.rows.keys().cloned().collect();
        keys.is_empty()
            || self.js_module_routes.rows
                == JsModuleRouter::new(&inputs.js_paths_snapshot, &self.indexed_files)
                    .with_ambient(ambient_names(files))
                    .rows(keys)
    }

    /// Every `(importer, specifier)` pair the table answers.
    fn js_module_route_keys(&self) -> BTreeSet<(String, String)> {
        let js =
            |f: &str| crate::languages::Language::from_path(f).is_some_and(|l| l.is_js_family());
        let mut keys = BTreeSet::new();
        for (file, bindings) in &self.import_bindings {
            if js(file) {
                keys.extend(
                    bindings
                        .iter()
                        .map(|b| (file.clone(), b.module_path.clone())),
                );
            }
        }
        for (file, facts) in &self.js_ts_exports {
            if js(file) {
                keys.extend(
                    facts
                        .type_only_imports
                        .values()
                        .flatten()
                        .map(|(module, _)| (file.clone(), module.clone())),
                );
            }
        }
        keys
    }
}
