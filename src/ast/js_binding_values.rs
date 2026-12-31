//! S1b-3 (SPEC §3.1 M1, B3, §3.8 (4)(11)): call-value classification, the closed "provably
//! holds no function" class (NoFn), and the destructuring-default test.
use super::js_binding::{JsBinding, JsBindingCache};
use super::js_binding_alias::non_comment_child;
use super::js_binding_walk::Walk;
use super::ParsedFile;
use tree_sitter::Node;

const CALL_ARGUMENT_MAY_CALL: &str = "call_with_inline_argument";

pub(crate) fn js_ts_call_argument_fallback(reason: &str) -> Option<(&str, Option<(usize, usize)>)> {
    let suffix = reason.strip_prefix(CALL_ARGUMENT_MAY_CALL)?;
    if suffix.is_empty() {
        return Some(("may_call", None));
    }
    let (bucket, lines) = suffix.strip_prefix(':')?.split_once(':')?;
    let lines = lines
        .split_once(':')
        .and_then(|(start, end)| Some((start.parse().ok()?, end.parse().ok()?)));
    Some((bucket, lines))
}

impl ParsedFile {
    pub(crate) fn js_ts_may_call_reason<'a>(
        &'a self,
        ident: Node<'a>,
        name: &str,
        binding: JsBinding,
        cache: &mut JsBindingCache<'a>,
    ) -> String {
        let bucket = if binding == JsBinding::Alias {
            "alias"
        } else {
            "may_call"
        };
        let initializer = self
            .js_ts_alias_declarator(ident, name, cache)
            .and_then(|(_, decl)| {
                let declared = decl
                    .child_by_field_name("name")
                    .filter(|n| n.kind() == "identifier")?;
                let call = self.js_ts_unwrap_value(decl.child_by_field_name("value")?)?;
                let args = call.child_by_field_name("arguments")?;
                (call.kind() == "call_expression" && args.kind() == "arguments")
                    .then_some((declared, call, args))
            });
        let Some((declared, call, args)) = initializer else {
            return bucket.to_string();
        };
        let mut cursor = args.walk();
        if !args
            .named_children(&mut cursor)
            .any(|arg| self.js_ts_unwrap_value(arg).is_some_and(is_inline_function))
        {
            return bucket.to_string();
        }
        // Keep the exempt target's lines with the fallback reason used by cached call sites.
        if let Some(first) = self
            .js_ts_first_argument_keeps_grade(call, args, cache)
            .filter(|first| self.language.function_name(first) == Some(declared))
        {
            let (start, end) = self.node_line_range(&first);
            return format!("{CALL_ARGUMENT_MAY_CALL}:{bucket}:{start}:{end}");
        }
        format!("{CALL_ARGUMENT_MAY_CALL}:{bucket}:")
    }

    pub(crate) fn js_ts_unproven_call_argument<'a>(
        &'a self,
        owner: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        if !is_inline_function(owner) || owner.child_by_field_name("name").is_some() {
            return false;
        }
        let Some(args) = self
            .js_ts_value_parent(owner)
            .filter(|n| n.kind() == "arguments")
        else {
            return false;
        };
        let Some(call) = args.parent().filter(|n| n.kind() == "call_expression") else {
            return false;
        };
        self.js_ts_value_parent(call).is_some_and(|decl| {
            decl.kind() == "variable_declarator"
                && decl
                    .child_by_field_name("value")
                    .and_then(|v| self.js_ts_unwrap_value(v))
                    == Some(call)
        }) && self.js_ts_first_argument_keeps_grade(call, args, cache) != Some(owner)
    }

    fn js_ts_first_argument_keeps_grade<'a>(
        &'a self,
        call: Node<'a>,
        args: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Node<'a>> {
        let first = non_comment_child(args, false)
            .and_then(|arg| self.js_ts_unwrap_value(arg))
            .filter(|arg| is_inline_function(*arg))?;
        let callee = self.js_ts_unwrap_value(call.child_by_field_name("function")?)?;
        if self.js_ts_memo_spelling(callee) {
            return Some(first);
        }
        // Grade exceptions are separate from the binding proof.
        let trace = cache.proof_trace.take();
        let identity = self.js_ts_identity_helper(callee, cache).is_some();
        cache.proof_trace = trace;
        identity.then_some(first)
    }

    fn js_ts_memo_spelling(&self, callee: Node<'_>) -> bool {
        let name = match callee.kind() {
            "identifier" => Some(callee),
            "member_expression"
                if callee
                    .child_by_field_name("object")
                    .is_some_and(|o| o.kind() == "identifier") =>
            {
                let mut cursor = callee.walk();
                let optional = callee
                    .children(&mut cursor)
                    .any(|c| c.kind() == "optional_chain");
                callee.child_by_field_name("property").filter(|_| !optional)
            }
            _ => None,
        };
        name.is_some_and(|name| matches!(self.node_text(&name), "memo" | "forwardRef"))
    }

    /// B3's admitted React wrapper (S1's predicate, wrapped) and M1: any other call with a
    /// direct function argument may-calls (base behavior); any other call value is an alias
    /// (owner 2026-09-29). `local_route` (SPEC §3.7, §3.8 (9)): a call-site binding lookup
    /// also admits `useCallback`, a plain (unwrapped) callable; D4 never does.
    ///
    /// Fold r1 (Opus W1 / sol WRONG 1): the wrapper is admitted only when the callee
    /// identifier's (or the `React.x` form's namespace/default object identifier's) nearest
    /// binding *at this initializer* is the program-scope admitted React import. A parameter,
    /// a local or block `const`, or any other nearer declaration of that spelling means the
    /// call is not statically the React wrapper; it falls to the ordinary M1 call-with-
    /// function-argument class instead (keeps base, owner E5). At module scope (D4) this is
    /// always true (no nearer scope exists), so D4's behavior is unchanged.
    ///
    /// Fold r2 (Opus W1 / sol W1, both reviewers): `admitted` (the spelling/shape check,
    /// `js_ts_wrapped_export`) is computed *first* and the provenance walk only runs when it
    /// succeeds (lazy — avoids the walk on every ordinary call-valued declarator). The
    /// provenance check itself (`js_ts_wrapper_provenance`) never classifies a declaration, so
    /// a self- or mutually-referential callee (`const f = f(() => 1)`) cannot re-enter this
    /// function: round 1's `js_ts_site_binding` call did, and recursed without bound.
    pub(super) fn js_ts_classify_call<'a>(
        &'a self,
        decl: Node<'a>,
        call: Node<'a>,
        using: bool,
        local_route: bool,
        cache: &mut JsBindingCache<'a>,
    ) -> JsBinding {
        let list = decl.parent().filter(|_| !using);
        let admitted = list.and_then(|l| self.js_ts_wrapped_export(l, decl, local_route).ok());
        let provenance = admitted.is_some()
            && call
                .child_by_field_name("function")
                .and_then(|f| match f.kind() {
                    "identifier" => Some(f),
                    "member_expression" => f
                        .child_by_field_name("object")
                        .filter(|o| o.kind() == "identifier"),
                    _ => None,
                })
                .is_some_and(|ident| {
                    let name = self.node_text(&ident).to_string();
                    self.js_ts_wrapper_provenance(ident, &name, cache)
                });
        if provenance {
            let (local, start_line, end_line) = admitted.expect("checked by `provenance`");
            // `wrapped` is true only for forwardRef/memo (bindable from JSX sites only); a
            // `useCallback` admission, possible only on the local route, stays unwrapped.
            let wrapped = list.is_some_and(|l| self.js_ts_wrapped_export(l, decl, false).is_ok());
            return JsBinding::Callable(super::js_binding::JsTerminal {
                local,
                start_line,
                end_line,
                wrapped,
            });
        }
        js_ts_call_may_call(call)
    }

    /// Fold r2: whether `ident` (spelled `name`)'s nearest binding is a single, unwritten,
    /// program-scope import declaration — the structural fact `js_ts_wrapped_export`'s R6 P4
    /// needs, proven **without classifying** any declaration (so it cannot recurse into
    /// `js_ts_classify_call` through a self- or cycle-referential call-valued declarator).
    /// Mirrors `js_ts_scope_binding`'s B0/B1/B2/unbound prefix, stopping before the final
    /// `js_ts_classify` call that prefix guards.
    pub(super) fn js_ts_wrapper_provenance<'a>(
        &'a self,
        ident: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> bool {
        let Walk::Found(scope, None) = self.js_ts_binding_walk(ident, name, cache) else {
            return false;
        };
        if scope.id() != self.tree.root_node().id() {
            return false;
        }
        let (decls, annex_b) = self.js_ts_scope_lookup(scope, name, cache);
        let Some(decls) = decls.filter(|_| !annex_b) else {
            return false;
        };
        let [decl] = decls.as_slice() else {
            return false;
        };
        if decl.is_error() || !matches!(decl.kind(), "import_statement" | "import_alias") {
            return false;
        }
        if self.js_ts_scope_clean(scope, cache).is_err() {
            return false;
        }
        if !self.js_ts_recovery_sealed(scope, ident, cache) {
            return false;
        }
        !self.js_ts_scoped_written(scope, name, cache)
    }
}

fn is_inline_function(node: Node<'_>) -> bool {
    matches!(node.kind(), "arrow_function" | "function_expression")
}

/// M1: a call with a direct function argument may return a callable (base behavior, E5); any
/// other call may return one by value flow (`alias`, owner 2026-09-29).
pub(super) fn js_ts_call_may_call(call: Node<'_>) -> JsBinding {
    let Some(args) = call.child_by_field_name("arguments") else {
        return JsBinding::Alias;
    };
    let mut cursor = args.walk();
    let function_argument = args.named_children(&mut cursor).any(is_inline_function);
    if function_argument {
        JsBinding::MayCall
    } else {
        JsBinding::Alias
    }
}

/// A destructuring pattern holding a default (`{ a = d }`, `{ k: a = d }`, `[a = d]`) anywhere
/// (owner 2026-09-29, the conservative cut, sol r2 W1).
pub(super) fn js_ts_has_default(pattern: Node<'_>) -> bool {
    let mut stack = vec![pattern];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "assignment_pattern" | "object_assignment_pattern") {
            return true;
        }
        let mut cursor = n.walk();
        stack.extend(n.named_children(&mut cursor));
    }
    false
}

/// The closed "provably holds no function" value class (owner 2026-09-29, SPEC §3.8 (11)): a
/// literal, or an object or array literal whose every member value is itself in the class (a
/// shorthand property, a spread, a method or any other expression is not).
pub(super) fn js_ts_holds_no_function(value: Node<'_>) -> bool {
    let mut cursor = value.walk();
    match value.kind() {
        "number" | "string" | "template_string" | "true" | "false" | "null" | "undefined"
        | "regex" => true,
        "array" => value
            .named_children(&mut cursor)
            .all(|e| e.kind() == "comment" || js_ts_holds_no_function(e)),
        "object" => value.named_children(&mut cursor).all(|m| {
            m.kind() == "comment"
                || (m.kind() == "pair"
                    && m.child_by_field_name("value")
                        .is_some_and(js_ts_holds_no_function))
        }),
        _ => false,
    }
}

#[cfg(test)]
#[path = "js_binding_values_tests.rs"]
mod tests;
