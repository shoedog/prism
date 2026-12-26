//! The syntax of `new C()` (#892): the sites, what the class name is bound to, the function
//! that holds a site, and the class's own `constructor`. A site that fails a condition gets
//! its reason and no link; `resolution::js_ts::constructors` proves the rest.

use crate::ast::js_binding::{is_class, JsBinding, JsBindingCache};
use crate::ast::ParsedFile;
use serde::{Deserialize, Serialize};
use tree_sitter::Node;

/// Why a `new` expression has no link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum NewRefusal {
    NotAPlainName,
    OutsideName,
    NotModuleLevel,
    NotAClass,
    UnclearBinding,
    NotRelative,
    ModuleUnproved,
    ExportUnproved,
    ClassUnproved,
    NoOwnConstructor,
    NoCaller,
}

impl NewRefusal {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NotAPlainName => "not_a_plain_name",
            Self::OutsideName => "outside_name",
            Self::NotModuleLevel => "not_module_level",
            Self::NotAClass => "not_a_class",
            Self::UnclearBinding => "unclear_binding",
            Self::NotRelative => "not_relative",
            Self::ModuleUnproved => "module_unproved",
            Self::ExportUnproved => "export_unproved",
            Self::ClassUnproved => "class_unproved",
            Self::NoOwnConstructor => "no_own_constructor",
            Self::NoCaller => "no_caller",
        }
    }
}

/// What a plain class name at a site is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewBinding<'a> {
    /// A class declaration at module level of the site's file.
    Local(Node<'a>),
    /// An `import` statement of the site's file.
    Import,
}

/// What lies around a node, going up.
enum Around<'a> {
    Callable(Node<'a>),
    ClassBody(Node<'a>),
    Module,
}

impl ParsedFile {
    /// Every `new_expression` of the file, in byte order.
    pub(crate) fn js_ts_new_expressions(&self) -> Vec<Node<'_>> {
        let mut out = Vec::new();
        let mut stack = vec![self.tree.root_node()];
        while let Some(node) = stack.pop() {
            if node.kind() == "new_expression" {
                out.push(node);
            }
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor));
        }
        out.sort_by_key(|n| n.start_byte());
        out
    }

    /// The class name of `new C()`: the constructor is a bare identifier.
    pub(crate) fn js_ts_new_class_name<'a>(&self, site: Node<'a>) -> Option<Node<'a>> {
        site.child_by_field_name("constructor")
            .filter(|n| n.kind() == "identifier")
    }

    /// What the class name of a site is bound to, when it is a module-level class of this
    /// file or an import.
    pub(crate) fn js_ts_new_binding<'a>(
        &'a self,
        ident: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Result<NewBinding<'a>, NewRefusal> {
        let name = self.node_text(&ident);
        let (binding, declaration) = self.js_ts_site_binding_and_declaration(ident, name, cache);
        let Some((_, declaration)) = declaration else {
            return Err(if binding == JsBinding::Refused("unbound") {
                NewRefusal::OutsideName
            } else {
                NewRefusal::UnclearBinding
            });
        };
        match binding {
            JsBinding::MayCall | JsBinding::Unchecked(_) => Err(NewRefusal::UnclearBinding),
            JsBinding::Refused(reason) if reason != "not_callable" => {
                Err(NewRefusal::UnclearBinding)
            }
            _ => match declaration.kind() {
                "class_declaration" if !js_ts_at_module_level(declaration) => {
                    Err(NewRefusal::NotModuleLevel)
                }
                "class_declaration" if binding == JsBinding::Refused("not_callable") => {
                    Ok(NewBinding::Local(declaration))
                }
                "import_statement" if binding == JsBinding::Import => Ok(NewBinding::Import),
                "class_declaration" | "import_statement" => Err(NewRefusal::UnclearBinding),
                _ => Err(NewRefusal::NotAClass),
            },
        }
    }

    /// The node that owns a site: the nearest callable, or the program. A callback without a
    /// name inside a class belongs to the nearest named callable around it.
    pub(crate) fn js_ts_new_caller<'a>(&'a self, site: Node<'a>) -> Result<Node<'a>, NewRefusal> {
        if self.js_ts_leaves_no_code(site) {
            return Err(NewRefusal::NoCaller);
        }
        let callable = match self.js_ts_around(site) {
            Around::Callable(callable) => callable,
            Around::ClassBody(_) => return Err(NewRefusal::NoCaller),
            Around::Module => return Ok(self.tree.root_node()),
        };
        if self.language.function_name(&callable).is_some() || !lies_in_a_class(callable) {
            return Ok(callable);
        }
        let mut at = callable;
        loop {
            // The named callable may lie outside the class body.
            match self.js_ts_around(at) {
                Around::Callable(outer) if self.language.function_name(&outer).is_some() => {
                    return Ok(outer)
                }
                Around::Callable(outer) => at = outer,
                Around::ClassBody(body) => at = body,
                Around::Module => return Ok(callable),
            }
        }
    }

    /// Whether the site lies in a type, in a signature without a body
    /// (`function f({[new C().k]: v}: T): U;`) or in a `declare`: TypeScript removes these.
    fn js_ts_leaves_no_code(&self, site: Node<'_>) -> bool {
        self.language.is_in_erased_type_context(site)
            || std::iter::successors(site.parent(), |n| n.parent()).any(|n| {
                matches!(
                    n.kind(),
                    "function_signature"
                        | "method_signature"
                        | "abstract_method_signature"
                        | "call_signature"
                        | "construct_signature"
                        | "property_signature"
                        | "index_signature"
                        | "function_type"
                        | "constructor_type"
                        | "object_type"
                        | "interface_declaration"
                        | "ambient_declaration"
                )
            })
    }

    /// The first callable or class body around `from`. A method's computed name and its
    /// decorators, and those of its parameters, run outside the method.
    fn js_ts_around<'a>(&self, from: Node<'a>) -> Around<'a> {
        let callables = self.language.callable_boundary_node_types();
        let (mut node, mut decorator) = (from, false);
        while let Some(parent) = node.parent() {
            decorator |= node.kind() == "decorator";
            // A class decorator runs in the scope around the class.
            decorator &= !is_class(parent.kind());
            if parent.kind() == "class_body" {
                return Around::ClassBody(parent);
            }
            if callables.contains(&parent.kind()) {
                let own_name = node.kind() == "computed_property_name"
                    && parent.child_by_field_name("name") == Some(node);
                if !own_name && !decorator {
                    return Around::Callable(parent);
                }
            }
            node = parent;
        }
        Around::Module
    }

    /// Whether the class or its `export` statement is decorated.
    pub(crate) fn js_ts_class_decorated(&self, class: Node<'_>) -> bool {
        let decorated = |node: Node<'_>| {
            let mut cursor = node.walk();
            let found = node
                .named_children(&mut cursor)
                .any(|n| n.kind() == "decorator");
            found
        };
        decorated(class)
            || class
                .parent()
                .is_some_and(|p| p.kind() == "export_statement" && decorated(p))
    }

    /// The class's own constructor: one non-static `constructor` method with a body.
    /// Invalid instance constructor modifiers rule out a link for the class.
    pub(crate) fn js_ts_own_constructor<'a>(&self, class: Node<'a>) -> Option<Node<'a>> {
        let body = class.child_by_field_name("body")?;
        let mut cursor = body.walk();
        let methods = body.named_children(&mut cursor).filter(|member| {
            member.kind() == "method_definition"
                && member.child_by_field_name("body").is_some()
                && member
                    .child_by_field_name("name")
                    .is_some_and(|n| self.node_text(&n) == "constructor")
        });
        let mut constructor = None;
        for member in methods {
            let mut parts = member.walk();
            if member
                .children(&mut parts)
                .any(|part| part.kind().starts_with("static"))
            {
                continue;
            }
            if constructor.is_some()
                || member
                    .children(&mut parts)
                    .any(|part| matches!(part.kind(), "get" | "set" | "async" | "*"))
            {
                return None;
            }
            constructor = Some(member);
        }
        constructor
    }
}

/// Directly in the program, or in an `export` statement there.
fn js_ts_at_module_level(node: Node<'_>) -> bool {
    let is_program = |n: Option<Node<'_>>| n.is_some_and(|n| n.kind() == "program");
    let parent = node.parent();
    is_program(parent)
        || parent.is_some_and(|p| p.kind() == "export_statement" && is_program(p.parent()))
}

fn lies_in_a_class(node: Node<'_>) -> bool {
    std::iter::successors(node.parent(), |n| n.parent()).any(|n| is_class(n.kind()))
}

#[cfg(test)]
#[path = "new_sites_tests.rs"]
mod tests;
