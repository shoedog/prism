//! `this.f.m()` where the source writes the class of `f`: `constructor(private f: C)`, `f: C` or
//! `f = new C()`. The target is the method that the written class binds: its own, or the nearest
//! one above it. As for a parameter `f: C`, a subclass that overrides `m`, a later write to the
//! field and a decorator do not change what the written type binds.

use super::{identity, Budget, Class, Found, Reader, SuperSite};
use crate::ast::js_ts::field_class::{JsFieldClass, JsFieldMembers};
use crate::ast::js_ts::new_sites::NewBinding;
use crate::ast::js_ts::super_calls::JsBase;
use crate::ast::{JsBindingCache, ParsedFile};
use crate::call_graph::FunctionId;
use crate::resolution::js_ts::routes::ts_source;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// Classes on one way up. A way that comes back to a class ends here, too.
const MAX_CLASSES: usize = 16;

impl<'a> Reader<'a, '_> {
    pub(in crate::resolution::super_calls) fn read_field(
        &mut self,
        file: &'a str,
        parsed: &'a ParsedFile,
        node: Node<'a>,
    ) -> Option<SuperSite> {
        if !ts_source(file) {
            return None;
        }
        let call = parsed.js_ts_field_call(node)?;
        let owner = parsed.js_ts_new_caller(node).ok()?;
        if !call.class.byte_range().contains(&owner.start_byte()) {
            return None;
        }
        let caller = identity(parsed, owner, file)?;
        let key = (file, call.class.id(), call.field);
        let class = match self.field_classes.get(&key) {
            Some(known) => *known,
            None => {
                let from = Class {
                    file,
                    parsed,
                    node: call.class,
                };
                let found = self.field_class(from, call.field, file);
                self.field_classes.insert(key, found);
                found
            }
        }?;
        let key = (file, class.file, class.node.id(), call.name);
        if !self.field_methods.contains_key(&key) {
            let method = self.instance_method(class, call.name, file);
            self.field_methods.insert(key, method);
        }
        Some(SuperSite {
            caller: Some(caller),
            own: Vec::new(),
            field: true,
            found: Found::Methods {
                targets: vec![self.field_methods.get(&key)?.clone()?],
                certain: true,
            },
        })
    }

    /// The class written for `field` in `class` or in the nearest class above that declares it.
    fn field_class(
        &mut self,
        mut class: Class<'a>,
        field: &str,
        caller: &str,
    ) -> Option<Class<'a>> {
        for _ in 0..MAX_CLASSES {
            let parsed = class.parsed;
            match self.members(class)?.field_class(parsed, field) {
                JsFieldClass::Absent if field.starts_with('#') => return None,
                JsFieldClass::Absent => class = self.base(class, caller)?,
                JsFieldClass::Type(ident) => return self.typed_class(class, ident, caller),
                JsFieldClass::New(ident) => {
                    let binding = parsed.js_ts_new_binding(ident, self.cache(class)).ok()?;
                    let NewBinding::Local(node) = binding else {
                        return self.outside_class(class, parsed.node_text(&ident), caller);
                    };
                    return self.plain_class(Class { node, ..class }, &[], [class.file].into());
                }
                JsFieldClass::Other => return None,
            }
        }
        None
    }

    /// The class that a type name means.
    fn typed_class(&mut self, at: Class<'a>, ident: Node<'a>, caller: &str) -> Option<Class<'a>> {
        let name = at.parsed.node_text(&ident);
        if !at.parsed.js_ts_is_module_type(ident) {
            return None;
        }
        match at.parsed.js_ts_module_class(name, self.cache(at), true) {
            Some(node) => self.plain_class(Class { node, ..at }, &[], [at.file].into()),
            None => self.outside_class(at, name, caller),
        }
    }

    /// The class behind an `import` or an `import type` of `name`.
    fn outside_class(&mut self, at: Class<'a>, name: &'a str, caller: &str) -> Option<Class<'a>> {
        let mut files = BTreeSet::from([at.file]);
        let budget = &mut Budget::new();
        let types = &self.cg.js_ts_exports.get(at.file)?.type_only_imports;
        let (member, found) = match types.get(name) {
            Some(target) => {
                let (module, member) = target.as_ref()?;
                let found =
                    self.exported(at.file, module, member, &mut files, budget, Some(caller));
                (member.as_str(), found)
            }
            None => (
                name,
                self.imported(at.file, name, &mut files, budget, Some(caller)),
            ),
        };
        let (class, exports_readable) = found.ok()?;
        exports_readable.then(|| self.plain_class(class, &[name, member], files))?
    }

    /// `class`, if no interface or type alias on the way has its name.
    fn plain_class(
        &self,
        class: Class<'a>,
        names: &[&str],
        files: BTreeSet<&'a str>,
    ) -> Option<Class<'a>> {
        let own = class.name();
        let mut names = names.to_vec();
        names.extend(own.as_deref());
        let other = |file: &&str| self.files[*file].js_ts_declares_other_type(&names);
        (!files.iter().any(other)).then_some(class)
    }

    fn instance_method(
        &mut self,
        mut class: Class<'a>,
        name: &str,
        caller: &str,
    ) -> Option<FunctionId> {
        for _ in 0..MAX_CLASSES {
            let members = self.members(class)?;
            if members.has_static_block {
                return None;
            }
            if let Some(method) = members.method(name)? {
                let id = identity(class.parsed, method, class.file)?;
                let listed = self.cg.functions.get(name)?.contains(&id);
                let ambiguous = self.cg.method_class_span_ambiguous.contains(&id);
                let proven = if method.kind() == "arrow_function" {
                    self.members(class)?
                        .proves_arrow(class.parsed, method, name)
                } else {
                    !self.cg.js_ts_unproven_instance_methods.contains(&id)
                };
                return (listed && !ambiguous && proven).then_some(id);
            }
            class = self.base(class, caller)?;
        }
        None
    }

    fn base(&mut self, class: Class<'a>, caller: &str) -> Option<Class<'a>> {
        match class.parsed.js_ts_base(class.node, self.cache(class)) {
            JsBase::Local(node) => Some(Class { node, ..class }),
            JsBase::Import(local) => self
                .imported(
                    class.file,
                    local,
                    &mut BTreeSet::new(),
                    &mut Budget::new(),
                    Some(caller),
                )
                .ok()
                .filter(|(_, exports_readable)| *exports_readable)
                .map(|(class, _)| class),
            JsBase::None | JsBase::Unknown => None,
        }
    }

    fn members(&mut self, class: Class<'a>) -> Option<&mut JsFieldMembers<'a>> {
        let key = (class.file, class.node.id());
        if !self.field_members.contains_key(&key) {
            let local_merge = class
                .name()
                .is_some_and(|name| class.parsed.js_ts_has_local_class_merge(class.node, &name));
            let members = (!local_merge)
                .then(|| self.plain_class(class, &[], [class.file].into()))
                .flatten()
                .and_then(|class| {
                    class
                        .parsed
                        .js_ts_field_members(class.node, self.cache(class))
                });
            self.field_members.insert(key, members);
        }
        self.field_members.get_mut(&key)?.as_mut()
    }

    fn cache(&mut self, class: Class<'a>) -> &mut JsBindingCache<'a> {
        self.caches
            .entry(class.file)
            .or_insert_with(JsBindingCache::for_sites)
    }
}
