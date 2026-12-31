//! `const x = f(() => ..); x()`: the inline function takes the name `x` for reports, but `x`
//! holds what `f` returns. The same-file rung finds that function by its name; it is a possible
//! target (`f` can return or run its argument, as `debounce` does), not a proven one.
//! A `const` binding to the call result also shadows other functions with the same name.
//!
//! A proven React wrapper (`useCallback`, `memo`, `forwardRef`) and a followed returned value
//! are bindings and stay Exact. As in #891, only the reported grade changes: the target stays,
//! and the data flow decides by the binding grade (`resolve_call_site_binding`).
use crate::ast::CALL_ARGUMENT_MAY_CALL;
use crate::call_graph::{CallGraph, CallSite, JsLocalBinding};
use crate::resolution::{ResolutionKind, ResolvedCallee};

impl CallGraph {
    pub(crate) fn js_ts_argument_name(&self, site: &CallSite, callee: &ResolvedCallee<'_>) -> bool {
        let shadows_same_name = matches!(
            &site.local_binding,
            JsLocalBinding::MayCall(reason) | JsLocalBinding::Returned { kept: reason, .. }
                if reason == CALL_ARGUMENT_MAY_CALL
        ) && callee.target.file == site.caller.file
            && callee.target.name == site.callee_name;
        callee.kind == ResolutionKind::LocalDef
            && (shadows_same_name || self.js_anonymous.is_call_argument(callee.target))
            && !matches!(site.local_binding, JsLocalBinding::Callable(_))
            && self
                .js_ts_alias_route(&site.caller, &site.callee_name, site)
                .is_none()
    }
}
