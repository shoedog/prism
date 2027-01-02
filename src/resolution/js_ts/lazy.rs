//! `<Page />` of `const Page = lazy(() => import("./Page"))` renders the default export of `./Page`.
use super::routes::{ExternalKind, JsModuleRoute, SpecClass, UnknownReason};
use crate::resolution::{CallGraph, CallSite, ResolutionOutcome};

/// Suffixes by which a platform build prefers a file beside the plain one.
const PLATFORMS: [&str; 6] = [".native", ".ios", ".android", ".web", ".windows", ".macos"];
const JS: [&str; 4] = [".js", ".jsx", ".mjs", ".cjs"];
const TS: [&str; 4] = [".ts", ".tsx", ".mts", ".cts"];

impl CallGraph {
    /// The default export that a rendered lazy component stands for, when `react` is the
    /// dependency of that name and one file can answer the import.
    pub(super) fn js_ts_lazy_outcome(
        &self,
        module_path: &str,
        site: &CallSite,
    ) -> Option<ResolutionOutcome<'_>> {
        let file = &site.caller.file;
        // An implementation of the repository is the ordinary returned-value route's, even when
        // that cannot prove what `lazy` returns. A `declare module` only adds types, and it must
        // not hide an alias or a workspace package.
        let key = (file.clone(), "react".to_owned());
        let react = self.js_module_routes.rows.get(&key).is_none_or(|row| {
            !matches!(row.class, SpecClass::Alias | SpecClass::Workspace)
                && matches!(
                    row.route,
                    JsModuleRoute::External {
                        kind: ExternalKind::Dependency
                    } | JsModuleRoute::Unknown {
                        reason: UnknownReason::AmbientClaim
                            | UnknownReason::Undeclared
                            | UnknownReason::InventoryIncomplete
                    }
                )
        });
        if !site.jsx_element || !react {
            return None;
        }
        let module = self.resolve_js_ts_member_module(module_path, file)?;
        if self.js_ts_has_rival(&module) {
            return None;
        }
        let outcome = self.js_ts_alias_member_outcome(module_path, "default", site)?;
        // `import()` of a CommonJS file gives `module.exports` as the default, not its member.
        let refused = outcome.resolved.iter().any(|callee| {
            let file = &callee.target.file;
            let facts = self.js_ts_exports.get(file);
            self.js_ts_has_rival(file)
                || facts.is_some_and(|facts| facts.cjs_callables.contains_key("default"))
        });
        (!refused).then_some(outcome)
    }

    /// Whether another build would take a file beside `file`: a JS twin of a TS file, the
    /// reverse, or a platform variant.
    fn js_ts_has_rival(&self, file: &str) -> bool {
        let of = |exts: &[&str]| exts.iter().find_map(|ext| file.strip_suffix(ext));
        let (stem, twins) = match (of(&JS), of(&TS)) {
            (Some(stem), _) => (stem, TS),
            (_, Some(stem)) => (stem, JS),
            _ => return true,
        };
        let has = |name: String| self.indexed_files.contains(&name);
        twins.iter().any(|ext| has(format!("{stem}{ext}")))
            || PLATFORMS.iter().any(|platform| {
                JS.iter()
                    .chain(&TS)
                    .any(|ext| has(format!("{stem}{platform}{ext}")))
            })
    }
}
