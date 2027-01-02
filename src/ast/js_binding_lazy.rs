//! `const Page = lazy(() => import("./Page"))`: the name renders the default export of the module.
use super::js_binding::{JsBinding, JsBindingCache};
use super::ParsedFile;
use crate::call_graph::JsLocalBinding;
use tree_sitter::Node;

impl ParsedFile {
    pub(crate) fn js_ts_call_result_binding<'a>(
        &'a self,
        ident: Node<'a>,
        name: &str,
        binding: JsBinding,
        cache: &mut JsBindingCache<'a>,
    ) -> JsLocalBinding {
        let returned = self.js_ts_follow_returned(ident, name, cache);
        let module_path = if binding == JsBinding::MayCall {
            self.js_ts_lazy_module(ident, name, cache)
        } else {
            None
        };
        let kept = self.js_ts_may_call_reason(ident, name, binding, cache);
        if let Some(module_path) = module_path {
            return JsLocalBinding::Lazy {
                module_path,
                returned,
                kept,
            };
        }
        match returned {
            Some((hook, path)) => JsLocalBinding::Returned { hook, path, kept },
            None => JsLocalBinding::MayCall(kept),
        }
    }

    /// The module path of the React `lazy` component that the identifier `at` (spelled `name`)
    /// is bound to: one unwritten `const` initialized by a plain call to React's `lazy`.
    /// Its sole argument is a parameterless arrow, optionally async, with `import("literal")`
    /// as its expression body.
    fn js_ts_lazy_module<'a>(
        &'a self,
        at: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<String> {
        let (scope, decl) = self.js_ts_alias_declarator(at, name, cache)?;
        if decl.child_by_field_name("name")?.kind() != "identifier"
            || self.js_ts_scoped_written(scope, name, cache)
        {
            return None;
        }
        let call = decl.child_by_field_name("value")?;
        let callee = call.child_by_field_name("function")?;
        if call.kind() != "call_expression" || optional(call) || optional(callee) {
            return None;
        }
        let loader = only_argument(call)?;
        let parameters = loader.child_by_field_name("parameters")?;
        if loader.kind() != "arrow_function"
            || parameters
                .named_children(&mut parameters.walk())
                .any(|node| node.kind() != "comment")
        {
            return None;
        }
        let load = loader.child_by_field_name("body")?;
        if load.kind() != "call_expression"
            || load.child_by_field_name("function")?.kind() != "import"
        {
            return None;
        }
        let specifier = only_argument(load).filter(|s| s.kind() == "string")?;
        let text = self.node_text(&specifier);
        let path = text.get(1..text.len().checked_sub(1)?)?;
        (!path.contains('\\') && self.js_ts_react_export(callee, cache)? == "lazy")
            .then(|| path.to_string())
    }
}

fn optional(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor);
    children.any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

/// The one argument of `call`; comments (`/* webpackChunkName */`) do not count.
fn only_argument(call: Node<'_>) -> Option<Node<'_>> {
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut named = arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let only = named.next()?;
    named.next().is_none().then_some(only)
}
