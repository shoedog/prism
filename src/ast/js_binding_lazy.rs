//! `const Page = lazy(() => import("./Page"))`: the name renders the default export of the module.
use super::js_binding::JsBindingCache;
use super::ParsedFile;
use tree_sitter::Node;

impl ParsedFile {
    /// The module path of the React `lazy` component that the identifier `at` (spelled `name`)
    /// is bound to: one unwritten `const` whose value is React's `lazy` with a single function
    /// without parameters that only returns `import("literal")`. Any other loader
    /// (`.then(..)`, `await`, a wrapper of the repository) is not read.
    pub(crate) fn js_ts_lazy_module<'a>(
        &'a self,
        at: Node<'a>,
        name: &str,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<String> {
        let (_, decl) = self.js_ts_alias_declarator(at, name, cache)?;
        let call = decl.child_by_field_name("value")?;
        if call.kind() != "call_expression" {
            return None;
        }
        let loader = only_argument(call)?;
        if loader.kind() != "arrow_function"
            || loader
                .child_by_field_name("parameters")?
                .named_child_count()
                != 0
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
        (!path.contains('\\')
            && self.js_ts_react_export(call.child_by_field_name("function")?, cache)? == "lazy")
            .then(|| path.to_string())
    }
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
