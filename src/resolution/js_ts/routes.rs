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
mod entry;
mod external;
mod identity;
mod manager;
pub(crate) mod manifest;
pub(crate) mod occupancy;
mod rule_f;
mod stats;
#[cfg(test)]
mod subpath_tests;
#[cfg(test)]
mod tests;
mod trace;

use crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot;
use std::collections::BTreeSet;

pub use entry::Profile;
pub use manager::Manager;
pub(crate) use stats::route_stats;

/// Where a JS/TS import specifier leads, for one importer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JsModuleRoute {
    File {
        file: String,
        proof: RouteProof,
        /// The workspace package directory a package route entered (slice 2a); `None` for
        /// relative and alias routes. Read by track js-calls (R-pkg).
        #[serde(default)]
        package: Option<String>,
    },
    InRepoPackage {
        dir: String,
        reason: PackageReason,
    },
    External {
        kind: ExternalKind,
    },
    Unknown {
        reason: UnknownReason,
    },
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
    /// Certificate E (one source file for the package entry) is not built for this form.
    EntryUncertified,
    /// The bare package name: the root entry is not modelled in slice 2a.
    EntryRootUnmodelled,
    /// The package has `exports` (slices 2b, 2c).
    EntryExportsUnmodelled,
    EntryTypesVersions,
    EntryBrowserMap,
    EntrySubpathInvalid,
    EntryModuleSuffixes,
    EntryAmbiguous,
    EntryNoFile,
    EntryDeclarationOnly,
    /// Rule F found a directory with a `package.json` (no nested `main` lookup).
    EntryDirManifest,
    /// An implicit `.mjs`/`.cjs`/`.mts`/`.cts` candidate (file or index).
    EntryImplicitExtension,
    /// Node's CommonJS lookup has another candidate (`.json`, `.node`, extension-less).
    EntryNodeCompetitor,
    /// A declaration beside a JavaScript winner (tsc takes the declaration).
    EntryDeclarationCompetitor,
    /// A bundler configuration on the importer's chain is not inspected.
    BundlerConfigUninspected,
    /// The entry file has no ESM export syntax (a named import of a CommonJS producer).
    EntryNotEsm,
    /// A resolution profile names nothing for the binding (owner-conservative choice:
    /// refused, the profiles counted as `cell.<form>.<profile>`).
    ProfileCell,
}

/// The entry form of a package route (slice 2a: the plain subpath of a package without
/// `exports`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteForm {
    Subpath,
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
    /// The importer's package does not declare the member (the undeclared link form is not
    /// built; counted by manager as `undeclared_manager.<manager>`).
    LinkUndeclaredUnproven,
    /// A declaration other than `workspace:*`, `workspace:^` or `workspace:~`.
    LinkFormUnmodelled,
    /// The declaring `package.json` is neither a member nor the manifest's directory.
    LinkDeclarerNotMember,
    /// Declared only in `devDependencies` (a production install omits it).
    LinkDevOnly,
    /// Declared only in `peerDependencies` or `optionalDependencies`.
    LinkMapUnmodelled,
    /// The manager is not proven to be pnpm or yarn 2+.
    LinkManagerUnproven,
    /// The importer's config chain passes a base config from outside the repository
    /// (uninspected: it may map the specifier), for an in-repo package name.
    AliasExternalParent,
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
    /// `workspace:*`, `workspace:^` or `workspace:~` in `dependencies`, under pnpm or yarn 2+.
    WorkspaceProtocol,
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
    /// The entry form the route was decided by (slice 2a: `subpath`).
    #[serde(default)]
    pub form: Option<RouteForm>,
    /// The file rule F named for the entry, also when a later check refused it.
    #[serde(default)]
    pub entry: Option<String>,
    /// The profiles that name nothing for the entry file (a `profile_cell` refusal, or a row
    /// a later check refused: `bundler_config_uninspected`, `entry_not_esm`).
    #[serde(default)]
    pub cells: Vec<Profile>,
    /// The manager certificate P read at the governing manifest.
    #[serde(default)]
    pub manager: Option<Manager>,
}

/// Answers routes over one snapshot and one indexed file set; memoizes config reads.
pub struct JsModuleRouter<'a> {
    snapshot: &'a JsPathsSnapshot,
    indexed: &'a BTreeSet<String>,
    configs: configs::Configs<'a>,
    ambient: BTreeSet<String>,
    bundler_dirs: BTreeSet<String>,
    esm_entry: Option<&'a dyn Fn(&str) -> bool>,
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
            bundler_dirs: entry::bundler_dirs(&snapshot.entries),
            esm_entry: None,
        }
    }

    /// The exact ambient module names of the indexed files ([`ambient_names`]).
    pub fn with_ambient(mut self, ambient: BTreeSet<String>) -> Self {
        self.ambient = ambient;
        self
    }

    /// Whether an indexed file carries ESM export syntax; a package entry without it is
    /// refused (`entry_not_esm`). Without this test no entry is refused for its format.
    pub fn with_esm_entry(mut self, esm: &'a dyn Fn(&str) -> bool) -> Self {
        self.esm_entry = Some(esm);
        self
    }

    /// The route of `specifier` imported by `importer` (repository-relative path).
    pub fn js_module_route(&self, importer: &str, specifier: &str) -> JsModuleRoute {
        self.record(importer, specifier).route
    }

    fn rule_f(&self) -> rule_f::RuleF<'_> {
        rule_f::RuleF {
            indexed: self.indexed,
            entries: &self.snapshot.entries,
            inv: &self.snapshot.module_inventory,
        }
    }

    /// The route with its census class and link proof.
    pub fn record(&self, importer: &str, spec: &str) -> RouteRecord {
        let f = self.rule_f();
        let mut record = RouteRecord {
            route: JsModuleRoute::Unknown {
                reason: UnknownReason::SpecifierOther,
            },
            class: SpecClass::Relative,
            link: None,
            external_parent: false,
            form: None,
            entry: None,
            cells: Vec::new(),
            manager: None,
        };
        if is_relative(spec) {
            record.route = f.relative(importer, spec);
            return record;
        }
        let inv = &self.snapshot.module_inventory;
        let builtin = external::builtin(spec);
        let npm = external::npm_specifier(spec);
        let named = external::package_name(spec)
            .filter(|_| npm)
            .map(|(n, _)| (n, inv.package_named(n)));
        let claim = self.configs.claim(importer, spec, &|p| f.exists(p));
        let in_repo = matches!(named, Some((_, Ok(Some(_)) | Err(()))));
        record.class = if builtin {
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
        record.external_parent = claim.external_parent;
        self.decide(&mut record, importer, spec, &f, claim, builtin, named);
        record
    }

    #[allow(clippy::too_many_arguments)]
    fn decide(
        &self,
        record: &mut RouteRecord,
        importer: &str,
        spec: &str,
        f: &rule_f::RuleF<'_>,
        claim: configs::Claim,
        builtin: bool,
        named: Option<(&str, Result<Option<&str>, ()>)>,
    ) {
        let inv = &self.snapshot.module_inventory;
        let unknown = |reason| JsModuleRoute::Unknown { reason };
        let external = |kind| JsModuleRoute::External { kind };
        record.route = (|| {
            if spec.starts_with('#') {
                return unknown(UnknownReason::PackageImports);
            }
            // Competing claims come first: no package or external route stands beside them.
            if claim.matched != configs::AliasMatch::None {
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
            let classic = || external::classic_candidate(importer, spec, &|p| f.present(p));
            match identity {
                Err(()) | Ok(Some(_)) if builtin => unknown(UnknownReason::BuiltinCollision),
                Err(()) => unknown(UnknownReason::PkgNameDuplicate),
                Ok(_) if !inv.complete => unknown(UnknownReason::InventoryIncomplete),
                // Slice 2a: an installed base config may map an in-repo package name, and
                // the Classic walk runs before P too (round-2 review).
                Ok(Some(_)) if claim.external_parent => unknown(UnknownReason::AliasExternalParent),
                Ok(_) if classic() => unknown(UnknownReason::ClassicCandidate),
                Ok(Some(dir)) => {
                    let (proof, manager) = identity::certificate_p(inv, importer, name, dir);
                    record.manager = manager;
                    match proof {
                        Ok(link) => {
                            record.link = Some(link);
                            let sub = external::package_name(spec).map_or("", |(_, r)| r);
                            self.package_entry(record, importer, dir, sub, f)
                        }
                        Err(reason) => unknown(reason),
                    }
                }
                Ok(None) if builtin => external(ExternalKind::Builtin),
                Ok(None) => match external::certificate_n(inv, importer, name) {
                    Ok(kind) => external(kind),
                    Err(reason) => unknown(reason),
                },
            }
        })();
    }

    /// Certificate E for a package P proved (slice 2a: the plain subpath).
    fn package_entry(
        &self,
        record: &mut RouteRecord,
        importer: &str,
        dir: &str,
        sub: &str,
        f: &rule_f::RuleF<'_>,
    ) -> JsModuleRoute {
        let inv = &self.snapshot.module_inventory;
        let inputs = entry::Inputs {
            f,
            inv,
            importer,
            module_suffixes: self.configs.module_suffixes(importer),
            bundler_config: entry::bundler_config(&self.bundler_dirs, inv, importer),
            esm_entry: self.esm_entry,
        };
        let decided = entry::subpath(&inputs, dir, sub);
        if !sub.is_empty() {
            record.form = Some(RouteForm::Subpath);
        }
        record.entry.clone_from(&decided.file);
        record.cells.clone_from(&decided.cells);
        let package = |reason| JsModuleRoute::InRepoPackage {
            dir: dir.to_owned(),
            reason,
        };
        match decided.outcome {
            Err(reason) => package(reason),
            Ok(cells) if !cells.is_empty() => package(PackageReason::ProfileCell),
            Ok(_) => JsModuleRoute::File {
                file: decided.file.expect("a certified entry names its file"),
                proof: RouteProof::PackageSource,
                package: Some(dir.to_owned()),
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

    /// The entry file of a package route (`File` with proof `PackageSource`, slice 2a): the
    /// module step's fallback when the merged `paths` lane answers nothing for a
    /// non-relative specifier.
    pub fn js_package_entry(&self, caller: &str, module: &str) -> Option<&str> {
        match self.js_module_route(caller, module)? {
            JsModuleRoute::File {
                file,
                proof: RouteProof::PackageSource,
                ..
            } => Some(file),
            _ => None,
        }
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
        let esm = |f: &str| {
            files.get(f).is_some_and(|parsed| {
                let root = parsed.tree.root_node();
                let mut cursor = root.walk();
                let found = root
                    .children(&mut cursor)
                    .any(|c| c.kind() == "export_statement");
                found
            })
        };
        let router = JsModuleRouter::new(&inputs.js_paths_snapshot, &self.indexed_files)
            .with_ambient(ambient_names(files))
            .with_esm_entry(&esm);
        let tracing = trace::enabled();
        for (file, spec) in keys {
            let record = router.record(&file, &spec);
            if tracing {
                trace::emit(
                    &inputs.js_paths_snapshot.module_inventory,
                    &file,
                    &spec,
                    &record,
                );
            }
            self.js_module_routes.insert((file, spec), record);
        }
    }
}
