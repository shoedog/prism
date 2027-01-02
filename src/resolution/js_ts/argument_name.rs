//! `const x = f(() => ..); x()`: the inline function takes the name `x` for reports, but `x`
//! holds what `f` returns. The same-file rung finds that function by its name; it is a possible
//! target (`f` can return or run its argument, as `debounce` does), not a proven one.
//! A `const` binding to the call result also shadows other functions with the same name.
//!
//! Proven bindings and exempt first arguments keep their existing grade.
use crate::ast::js_ts_call_argument_fallback;
use crate::call_graph::{CallGraph, CallSite, JsLocalBinding};
use crate::resolution::{ResolutionKind, ResolvedCallee};

impl CallGraph {
    pub(crate) fn js_ts_argument_name(&self, site: &CallSite, callee: &ResolvedCallee<'_>) -> bool {
        let shadows_same_name = matches!(
            &site.local_binding,
            JsLocalBinding::MayCall(reason)
                | JsLocalBinding::Returned { kept: reason, .. }
                | JsLocalBinding::Lazy { kept: reason, .. }
                if js_ts_call_argument_fallback(reason).is_some_and(|(_, first)|
                    first != Some((callee.target.start_line, callee.target.end_line)))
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
