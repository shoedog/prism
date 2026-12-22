//! `PRISM_JS_ROUTE_TRACE=1`: one stderr line per package-entry row whose entry file rule F
//! named (a `File { PackageSource }` route, or a row refused only after rule F named a file:
//! `profile_cell` and the later entry checks). The line is `js-route-trace\t<json>`, read by
//! the gate's `tools/t1_routes.cjs` (TypeScript `resolveModuleName` over a virtual-link host).
//! Stdout and every result are unchanged; a full cache hit builds no route and prints none.
use super::{JsModuleRoute, RouteRecord};

pub(super) fn enabled() -> bool {
    std::env::var("PRISM_JS_ROUTE_TRACE").is_ok_and(|v| v == "1")
}

pub(super) fn emit(
    inv: &super::manifest::RouteInventory,
    importer: &str,
    spec: &str,
    record: &RouteRecord,
) {
    let Some(entry) = &record.entry else {
        return;
    };
    let (status, package) = match &record.route {
        JsModuleRoute::File { package, .. } => ("file".to_owned(), package.clone()),
        JsModuleRoute::InRepoPackage { dir, reason } => (
            serde_json::to_value(reason)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            Some(dir.clone()),
        ),
        _ => return,
    };
    let name = super::external::package_name(spec).map(|(n, _)| n);
    let manifest_dir = inv.manifest_for(importer).ok().map(|m| m.dir);
    let line = serde_json::json!({
        "importer": importer,
        "specifier": spec,
        "name": name,
        "package_dir": package,
        "manifest_dir": manifest_dir,
        "file": entry,
        "status": status,
        "form": record.form,
        "cells": record.cells,
        "manager": record.manager,
        "importer_esm": super::entry::importer_is_esm(inv, importer),
    });
    eprintln!("js-route-trace\t{line}");
}
