//! js-modules slice 0 (#352): the module route of a JS/TS import specifier.
//!
//! RED stub: every route is `Unknown { reason: Unimplemented }`.
use crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot;
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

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
    EntryUncertified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    Unimplemented,
    RouteAmbiguous,
    DeclarationOnly,
    NoFile,
    DirectoryPackage,
    OutsideRoot,
    AliasUncertified,
    ConfigUnreadable,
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

/// The router: a snapshot plus the indexed file set.
pub struct JsModuleRouter<'a> {
    #[allow(dead_code)]
    snapshot: &'a JsPathsSnapshot,
    #[allow(dead_code)]
    indexed: &'a BTreeSet<String>,
}

impl<'a> JsModuleRouter<'a> {
    pub fn new(snapshot: &'a JsPathsSnapshot, indexed: &'a BTreeSet<String>) -> Self {
        Self { snapshot, indexed }
    }

    pub fn js_module_route(&self, _importer: &str, _specifier: &str) -> JsModuleRoute {
        JsModuleRoute::Unknown {
            reason: UnknownReason::Unimplemented,
        }
    }
}

impl crate::call_graph::CallGraph {
    /// RED stub.
    pub fn js_module_route(&self, _importer: &str, _specifier: &str) -> Option<&JsModuleRoute> {
        None
    }
}
