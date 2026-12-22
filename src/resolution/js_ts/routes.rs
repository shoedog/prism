//! js-modules slice 0 (#352): the module route of a JS/TS import specifier.
//!
//! Contract. [`JsModuleRouter::js_module_route`]`(importer, specifier)` answers, for one
//! importer file and one specifier, one of:
//! - `File { file, proof }`: exactly one in-repo source file. Slice 0 proves only the
//!   relative form (`proof: Relative`, rule F below); alias and package-entry proofs are
//!   later slices.
//! - `InRepoPackage { dir, reason }`: certificate P holds (the specifier names the in-repo
//!   workspace package at `dir`) and no entry certificate names a file (`reason`; in slice 0
//!   always `EntryUncertified`, certificate E is not built).
//! - `External { kind }`: certificate N holds (`Builtin`: a `node:` specifier or a Node
//!   builtin name no in-repo package or config claims; `Dependency`: a package name with no
//!   in-repo `package.json`, claimed by no config, declared with a registry range by the
//!   importer's nearest or an ancestor `package.json`, directly or as `@types/<name>`).
//! - `Unknown { reason }`: everything else. Unknown is unproven, never external.
//!
//! Rule F (one file for a path): the candidates are the path itself with a source
//! extension, its emitted-name substitution (`.js` to `.ts`/`.tsx`, `.jsx` to `.tsx`,
//! `.mjs` to `.mts`, `.cjs` to `.cts`) and the path plus each source extension; a candidate
//! that exists on disk but is not indexed competes too. One file candidate names the file
//! only when the directory of the same path holds no `package.json` and no index of the
//! other family (TypeScript against JavaScript files): otherwise `RouteAmbiguous`, because
//! Node and tsc pick different files there. With no file candidate, a directory with a
//! `package.json` refuses (`DirectoryPackage`: certificate E's business) and otherwise the
//! directory index `p/index.*` is tried. Two candidates refuse (`RouteAmbiguous`); a
//! declaration file alone refuses (`DeclarationOnly`).
//!
//! Competing claims come before P and N: a config on the importer's chain that claims the
//! specifier, or one that cannot be read in full (a missing or unreadable in-repo parent),
//! gives `AliasMayClaim` (this check is independent of the merged `paths` lane, whose `None`
//! is not absence); an exact `declare module '<specifier>'` in an indexed file gives
//! `AmbientClaim`. A base config from outside the repository is assumed to claim nothing
//! and counted (`alias_external_parent`). N also refuses a bare builtin that an in-repo
//! package carries (`BuiltinCollision`) and a specifier TypeScript's Classic walk binds to a
//! file above the importer (`ClassicCandidate`).
//!
//! Certificate P: exactly one `package.json` outside `node_modules` (directories the
//! indexing walk skips included) has the name, the inventory is complete, the nearest
//! workspace manifest above the importer (`package.json` `workspaces` or
//! `pnpm-workspace.yaml` `packages`; literal segments, `*`, `**`, `!`) matches the package
//! directory, and the importer's nearest `package.json` links it (`workspace:`, `*`, a
//! `link:`/`file:`/`portal:` path to it, or the member's own version bare or behind `^`/`~`),
//! or does not declare it under an npm/yarn manifest (root hoisting), or the importer is
//! inside the package and the package has `exports` (self-reference).
//!
//! Slice 0 makes NO resolution decision depend on this table: the call-graph build computes
//! it after `apply_js_paths` (`CallGraph::apply_js_module_routes`) for every import specifier of a JS/TS/TSX file and keeps it as
//! `CallGraph::js_module_routes` (read with [`CallGraph::js_module_route`](crate::call_graph::CallGraph::js_module_route)),
//! and `nav call-stats` counts it per import binding (`js_module_routes`). Consumers: track
//! js-calls (non-relative module step, `iq_external_specifier`), lane 9 argument following.
mod configs;
#[cfg(test)]
mod coverage_tests;
mod external;
mod identity;
pub(crate) mod manifest;
#[cfg(test)]
mod round1_tests;
mod rule_f;
mod stats;
#[cfg(test)]
mod tests;

use crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot;
use std::collections::BTreeSet;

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
    /// Certificate E (one source file for the package entry) is not built (slice 0).
    EntryUncertified,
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
    /// An indexed file declares `declare module '<specifier>'` exactly.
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
    InventoryIncomplete,
    Undeclared,
    DependencyNotRegistry,
    PackageImports,
    SpecifierOther,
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
}

/// Answers routes over one snapshot and one indexed file set; memoizes config reads.
pub struct JsModuleRouter<'a> {
    snapshot: &'a JsPathsSnapshot,
    indexed: &'a BTreeSet<String>,
    configs: configs::Configs<'a>,
    ambient: BTreeSet<String>,
}

/// The exact (pattern-free) names of `declare module '<name>'` in indexed TS files.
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
            out.extend(
                ambient_patterns(&parsed.source)
                    .0
                    .into_iter()
                    .filter(|n| !n.contains('*')),
            );
        }
    }
    out
}

pub(crate) fn is_relative(spec: &str) -> bool {
    spec == "." || spec == ".." || spec.starts_with("./") || spec.starts_with("../")
}

impl<'a> JsModuleRouter<'a> {
    pub fn new(snapshot: &'a JsPathsSnapshot, indexed: &'a BTreeSet<String>) -> Self {
        Self {
            snapshot,
            indexed,
            configs: configs::Configs::new(&snapshot.configs, &snapshot.module_inventory),
            ambient: BTreeSet::new(),
        }
    }

    /// The exact ambient module names of the indexed files ([`ambient_names`]).
    pub fn with_ambient(mut self, ambient: BTreeSet<String>) -> Self {
        self.ambient = ambient;
        self
    }

    /// The route of `specifier` imported by `importer` (repository-relative path).
    pub fn js_module_route(&self, importer: &str, specifier: &str) -> JsModuleRoute {
        self.record(importer, specifier).route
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
                route: f.relative(importer, spec),
                class: SpecClass::Relative,
                link: None,
                external_parent: false,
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
        let (route, link) = self.decide(importer, spec, &f, claim.matched, builtin, named);
        RouteRecord {
            route,
            class,
            link,
            external_parent: claim.external_parent,
        }
    }

    fn decide(
        &self,
        importer: &str,
        spec: &str,
        f: &rule_f::RuleF<'_>,
        claim: configs::AliasMatch,
        builtin: bool,
        named: Option<(&str, Result<Option<&str>, ()>)>,
    ) -> (JsModuleRoute, Option<LinkProof>) {
        let unknown = |reason| (JsModuleRoute::Unknown { reason }, None);
        let external = |kind| (JsModuleRoute::External { kind }, None);
        let inv = &self.snapshot.module_inventory;
        if spec.starts_with('#') {
            return unknown(UnknownReason::PackageImports);
        }
        // Competing claims come first: no package or external route stands beside them.
        if claim != configs::AliasMatch::None {
            return unknown(UnknownReason::AliasMayClaim);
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
            Ok(None) if external::classic_candidate(importer, spec, &|p| f.present(p)) => {
                unknown(UnknownReason::ClassicCandidate)
            }
            Ok(None) if builtin => external(ExternalKind::Builtin),
            Ok(None) => match external::certificate_n(inv, importer, name) {
                Ok(kind) => external(kind),
                Err(reason) => unknown(reason),
            },
        }
    }
}

impl crate::call_graph::CallGraph {
    /// The route table row of `(importer, specifier)`: present for every import specifier
    /// of a JS/TS/TSX file when the graph was built with scope inputs (slice 0: recorded,
    /// consulted by no resolution decision).
    pub fn js_module_route(&self, importer: &str, specifier: &str) -> Option<&JsModuleRoute> {
        self.js_module_routes
            .get(&(importer.to_owned(), specifier.to_owned()))
            .map(|r| &r.route)
    }

    /// Recompute the route table after `apply_js_paths` (JS-family importers only).
    pub(crate) fn apply_js_module_routes(
        &mut self,
        files: &std::collections::BTreeMap<String, crate::ast::ParsedFile>,
        inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
    ) {
        self.js_module_routes.clear();
        let Some(inputs) = inputs else {
            return;
        };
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
        if keys.is_empty() {
            return;
        }
        let router = JsModuleRouter::new(&inputs.js_paths_snapshot, &self.indexed_files)
            .with_ambient(ambient_names(files));
        for (file, spec) in keys {
            let record = router.record(&file, &spec);
            self.js_module_routes.insert((file, spec), record);
        }
    }
}
