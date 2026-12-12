use super::{index_fastapi, project, Disposition, OriginRecord, Provenance, COPY_LIMIT};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{
    receivers::PythonBindings, Diagnostic, EntryError, EntryKind, FailedRoot, Framework,
    IncompleteApplication, Mount, Receiver, RootEvidence, RootSelector, Route, RouterId,
};
use std::collections::BTreeMap;

pub(in crate::framework_entries::routes) struct FastApiListing {
    pub routes: Vec<Route>,
    pub mounts: Vec<Mount>,
    pub diagnostics: Vec<Diagnostic>,
    pub failed_roots: Vec<FailedRoot>,
    pub incomplete_applications: Vec<IncompleteApplication>,
}

pub(in crate::framework_entries::routes) fn list_fastapi<'a>(
    files: &'a BTreeMap<String, ParsedFile>,
    unparsed: impl IntoIterator<Item = &'a str>,
    entry: Option<&RootSelector>,
) -> Result<Option<FastApiListing>, EntryError> {
    let module_selector = match entry.map(RootSelector::kind) {
        Some(kind @ EntryKind::Python { factory: false, .. }) => Some(kind),
        None | Some(EntryKind::Identity(_)) => None,
        Some(_) => return entry.unwrap().resolve(&[]).map(|_| None),
    };
    let bindings = index_fastapi(files, unparsed, module_selector);
    list_indexed(&bindings, entry, module_selector)
}

/// The listing with no entry selector over an index the caller built with
/// `index_fastapi(files, unparsed, None)`, so another reader of the same index (the request-reads
/// producer's option ruling) need not build it again.
pub(in crate::framework_entries::routes) fn list_fastapi_indexed(
    bindings: &PythonBindings<'_>,
) -> Result<Option<FastApiListing>, EntryError> {
    list_indexed(bindings, None, None)
}

fn list_indexed(
    bindings: &PythonBindings<'_>,
    entry: Option<&RootSelector>,
    module_selector: Option<&EntryKind>,
) -> Result<Option<FastApiListing>, EntryError> {
    // Each listing uses a single repository, so the origin's repository key is constant.
    let projected = project("", bindings, COPY_LIMIT);
    let selected = if let Some(entry) = entry {
        let roots: Vec<_> = projected
            .activation
            .iter()
            .filter(|witness| witness.kind == Provenance::Certified)
            .filter_map(|witness| witness.identity.as_ref())
            .filter(|identity| projected.applications.contains(*identity))
            .map(|identity| {
                let file = bindings.files[identity.file.as_str()];
                let selectors = module_selector
                    .filter(|kind| {
                        matches!(kind, EntryKind::Python { module, binding, .. }
                            if *binding == identity.binding
                                && bindings.qualified_module(file).as_ref() == Some(module)
                                && bindings.fastapi_entry(file))
                    })
                    .cloned()
                    .into_iter()
                    .collect();
                RootEvidence {
                    identity: identity.clone(),
                    selectors,
                }
            })
            .collect();
        Some(entry.resolve(&roots)?.clone())
    } else if projected.activation.is_empty() {
        return Ok(None);
    } else {
        None
    };

    let from_other_app = |receiver: &Receiver, attributed: Option<&RouterId>| {
        let owner = match receiver {
            Receiver::Router { identity, .. } => Some(identity),
            Receiver::Unproven { .. } => attributed,
        };
        selected.as_ref().is_some_and(|root| {
            owner.is_some_and(|id| root != id && projected.applications.contains(id))
        })
    };
    let routes = projected
        .origins
        .into_values()
        .filter(|origin| origin.disposition == Disposition::Public)
        .filter(|origin| !from_other_app(&origin.receiver, origin.attributed.as_ref()))
        .map(|origin| publish_origin(origin, selected.as_ref()))
        .collect();
    let mounts = projected
        .mounts
        .into_iter()
        .filter(|mount| !from_other_app(&mount.parent, None))
        .collect();
    let failed_roots = projected
        .failed_roots
        .into_iter()
        .filter(|failed| selected.as_ref().is_none_or(|root| &failed.root == root))
        .collect();
    let incomplete_applications = projected
        .incomplete_applications
        .into_iter()
        .filter(|record| selected.as_ref().is_none_or(|root| &record.root == root))
        .collect();
    Ok(Some(FastApiListing {
        routes,
        mounts,
        diagnostics: projected.diagnostics,
        failed_roots,
        incomplete_applications,
    }))
}

fn publish_origin(origin: OriginRecord, selected: Option<&RouterId>) -> Route {
    Route {
        framework: Framework::FastApi,
        protocol: origin.protocol,
        site: origin.site,
        element_site: None,
        install_site: None,
        element_ordinal: None,
        receiver: origin.receiver,
        origin_plugin: None,
        declaration: origin.declaration,
        default_methods: origin.default_methods,
        endpoint: None,
        candidate: origin.candidate.then_some(true),
        reason: origin.reason,
        superseded_keys: Vec::new(),
        conflicts: Vec::new(),
        paths: origin
            .retained
            .into_iter()
            .map(|path| path.exposure)
            .filter(|exposure| {
                selected.is_none_or(|root| exposure.root.as_ref().is_none_or(|id| id == root))
            })
            .collect(),
        callbacks: origin.callbacks,
    }
}
