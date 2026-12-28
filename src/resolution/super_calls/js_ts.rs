//! The way up from a JS/TS class.

use super::{identity, Budget, Found, SuperSite};
use crate::ast::js_ts::exports::JsExportTarget;
use crate::ast::js_ts::super_calls::{JsBase, JsMember};
use crate::ast::{JsBindingCache, ParsedFile};
use crate::call_graph::{CallGraph, ImportBindingKind};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy)]
struct Class<'a> {
    file: &'a str,
    parsed: &'a ParsedFile,
    node: Node<'a>,
}

pub(super) struct Reader<'a> {
    cg: &'a CallGraph,
    files: &'a BTreeMap<String, ParsedFile>,
    caches: BTreeMap<&'a str, JsBindingCache<'a>>,
    prototype_access: BTreeMap<&'a str, bool>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(cg: &'a CallGraph, files: &'a BTreeMap<String, ParsedFile>) -> Self {
        Self {
            cg,
            files,
            caches: BTreeMap::new(),
            prototype_access: BTreeMap::new(),
        }
    }

    pub(super) fn read(
        &mut self,
        file: &'a str,
        parsed: &'a ParsedFile,
        node: Node<'a>,
    ) -> Option<SuperSite> {
        let call = parsed.js_ts_super_call(node)?;
        let class = Class {
            file,
            parsed,
            node: call.class,
        };
        let own = parsed
            .js_ts_own_methods(class.node)
            .filter_map(|m| identity(parsed, m, file))
            .collect();
        Some(SuperSite {
            caller: parsed
                .js_ts_new_caller(node)
                .ok()
                .and_then(|owner| identity(parsed, owner, file)),
            own,
            found: self.walk(class, call.name, call.is_static, &mut Budget::new()),
        })
    }

    fn walk(&mut self, from: Class<'a>, name: &str, is_static: bool, budget: &mut Budget) -> Found {
        let mut class = from;
        let mut certain = self.dispatch_readable(from);
        let mut seen = BTreeSet::new();
        while budget.step() && seen.insert((class.file, class.node.id())) {
            let cache = self
                .caches
                .entry(class.file)
                .or_insert_with(JsBindingCache::for_sites);
            class = match class.parsed.js_ts_base(class.node, cache) {
                JsBase::None => return Found::Nothing,
                JsBase::Unknown => return Found::Unknown,
                JsBase::Local(node) => Class { node, ..class },
                JsBase::Import(local) => match self.imported(class.file, local, budget) {
                    Ok((class, exports_readable)) => {
                        certain &= exports_readable;
                        class
                    }
                    Err(found) => return found,
                },
            };
            if seen.contains(&(class.file, class.node.id())) {
                return Found::Unknown;
            }
            certain &=
                self.dispatch_readable(class) && !class.parsed.js_ts_class_decorated(class.node);
            let cache = self
                .caches
                .entry(class.file)
                .or_insert_with(JsBindingCache::for_sites);
            match class
                .parsed
                .js_ts_member(class.node, name, is_static, cache)
            {
                JsMember::Absent => {}
                JsMember::Other => return Found::Nothing,
                JsMember::Field | JsMember::Unclear => return Found::Unknown,
                JsMember::Method(method) => {
                    return identity(class.parsed, method, class.file).map_or(
                        Found::Unknown,
                        |target| Found::Methods {
                            targets: vec![target],
                            certain,
                        },
                    );
                }
            }
        }
        Found::Unknown
    }

    fn dispatch_readable(&mut self, class: Class<'a>) -> bool {
        let prototype_access = self.prototype_access.entry(class.file).or_insert_with(|| {
            PROTOTYPE.iter().any(|w| class.parsed.source.contains(w))
                && names_prototype(class.parsed)
        });
        !*prototype_access && !class.node.has_error() && !has_static_block(class.node)
    }

    fn imported(
        &mut self,
        file: &'a str,
        local: &str,
        budget: &mut Budget,
    ) -> Result<(Class<'a>, bool), Found> {
        let mut bindings = self
            .cg
            .import_bindings
            .get(file)
            .ok_or(Found::Unknown)?
            .iter()
            .filter(|b| b.local == local);
        let binding = bindings.next().ok_or(Found::Unknown)?;
        if bindings.next().is_some()
            || !binding.eligible
            || binding.kind != ImportBindingKind::MemberImport
        {
            return Err(Found::Unknown);
        }
        self.exported(
            file,
            &binding.module_path,
            binding.member.as_deref().ok_or(Found::Unknown)?,
            budget,
        )
    }

    fn exported(
        &mut self,
        from: &'a str,
        spec: &'a str,
        name: &'a str,
        budget: &mut Budget,
    ) -> Result<(Class<'a>, bool), Found> {
        let mut pending = vec![(from, spec, name)];
        let mut seen = BTreeSet::new();
        let mut found: Option<Class<'a>> = None;
        let mut unread = false;
        let mut claims_readable = true;
        while let Some((from, spec, name)) = pending.pop() {
            if !budget.step() {
                return Err(Found::Unknown);
            }
            let module = self
                .cg
                .js_ts_import_module(spec, from)
                .and_then(|(target, _)| self.files.get_key_value(&target));
            let Some((file, parsed)) = module else {
                unread = true;
                continue;
            };
            if !seen.insert((file, name)) {
                continue;
            }
            let facts = self.cg.js_ts_exports.get(file);
            let (readable, explicit, declaration) =
                parsed.js_ts_super_export(name).ok_or(Found::Nothing)?;
            claims_readable &= readable;
            if !explicit {
                if name != "default" {
                    pending.extend(
                        facts
                            .into_iter()
                            .flat_map(|facts| &facts.star_reexports)
                            .map(|module| (file.as_str(), module.as_str(), name)),
                    );
                }
                continue;
            }
            let fact = facts.and_then(|facts| facts.named.get(name));
            if let Some(
                JsExportTarget::ReExport {
                    module_path,
                    imported,
                }
                | JsExportTarget::ImportForward {
                    module_path,
                    imported,
                },
            ) = fact
            {
                pending.push((file, module_path, imported));
                continue;
            }
            let cache = self
                .caches
                .entry(file)
                .or_insert_with(JsBindingCache::for_sites);
            let node = if let Some(node) = declaration {
                match node.child_by_field_name("name") {
                    Some(name) if readable => {
                        parsed.js_ts_module_class(parsed.node_text(&name), cache, readable)
                    }
                    Some(_) | None => Some(node),
                }
            } else {
                match fact {
                    Some(JsExportTarget::Class(local) | JsExportTarget::UnprovenLocal(local)) => {
                        parsed.js_ts_module_class(local, cache, readable)
                    }
                    _ => None,
                }
            }
            .ok_or(Found::Nothing)?;
            if found.is_some_and(|old| old.file != file || old.node != node) {
                return Err(Found::Nothing);
            }
            found = Some(Class { file, parsed, node });
        }
        if unread {
            return Err(Found::Unknown);
        }
        found
            .map(|class| (class, claims_readable))
            .ok_or(Found::Unknown)
    }
}

fn has_static_block(class: Node<'_>) -> bool {
    class.child_by_field_name("body").is_some_and(|body| {
        let mut cursor = body.walk();
        let found = body
            .named_children(&mut cursor)
            .any(|n| n.kind() == "class_static_block");
        found
    })
}

/// The names under which a file can reach the prototype of a class.
const PROTOTYPE: [&str; 3] = ["prototype", "__proto__", "setPrototypeOf"];

/// Whether a name or a string of the file is one of `PROTOTYPE`. A comment is neither.
fn names_prototype(parsed: &ParsedFile) -> bool {
    let mut left = vec![parsed.tree.root_node()];
    while let Some(node) = left.pop() {
        if node.child_count() == 0 && PROTOTYPE.contains(&parsed.node_text(&node)) {
            return true;
        }
        left.extend((0..node.child_count()).filter_map(|i| node.child(i)));
    }
    false
}
