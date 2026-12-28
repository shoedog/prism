//! The way up from a JS/TS class: `extends` names a class of the file or an imported one.

use super::{identity, Found, SuperSite};
use crate::ast::js_ts::exports::JsExportTarget;
use crate::ast::js_ts::super_calls::{JsBase, JsMember};
use crate::ast::{JsBindingCache, ParsedFile};
use crate::call_graph::{CallGraph, ImportBindingKind};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// A chain of classes or of exports longer than this is not followed.
const LIMIT: usize = 32;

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
}

impl<'a> Reader<'a> {
    pub(super) fn new(cg: &'a CallGraph, files: &'a BTreeMap<String, ParsedFile>) -> Self {
        Self {
            cg,
            files,
            caches: BTreeMap::new(),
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
        let mut own = Vec::new();
        for is_static in [false, true] {
            // Two of them, or an accessor, give no function id to rule out by; the walk still
            // starts above the class.
            if let JsMember::Method(m) = parsed.js_ts_member(call.class, call.name, is_static) {
                own.extend(identity(parsed, m, file));
            }
        }
        Some(SuperSite {
            caller: parsed
                .js_ts_new_caller(node)
                .ok()
                .and_then(|owner| identity(parsed, owner, file)),
            own,
            found: self.walk(class, call.name, call.is_static),
        })
    }

    fn walk(&mut self, from: Class<'a>, name: &str, is_static: bool) -> Found {
        let mut class = from;
        let mut certain = true;
        for _ in 0..LIMIT {
            let cache = self
                .caches
                .entry(class.file)
                .or_insert_with(JsBindingCache::for_sites);
            let base = match class.parsed.js_ts_base(class.node, cache) {
                JsBase::None => return Found::Nothing,
                JsBase::Unknown => None,
                JsBase::Local(node) => Some(Class { node, ..class }),
                JsBase::Import(local) => self.imported(class.file, local),
            };
            let Some(base) = base else {
                return Found::Unknown;
            };
            class = base;
            certain &= is_plain(class);
            match class.parsed.js_ts_member(class.node, name, is_static) {
                JsMember::Absent => {}
                JsMember::Other => return Found::Nothing,
                JsMember::Unclear => return Found::Unknown,
                JsMember::Method(method) => {
                    return match identity(class.parsed, method, class.file) {
                        Some(target) => Found::Methods {
                            targets: vec![target],
                            certain,
                        },
                        None => Found::Unknown,
                    }
                }
            }
        }
        Found::Unknown
    }

    /// The class behind the name of an `import` statement.
    fn imported(&mut self, file: &str, local: &str) -> Option<Class<'a>> {
        let mut bindings = self
            .cg
            .import_bindings
            .get(file)?
            .iter()
            .filter(|b| b.local == local);
        let binding = bindings.next()?;
        if bindings.next().is_some()
            || !binding.eligible
            || binding.kind != ImportBindingKind::MemberImport
        {
            return None;
        }
        self.exported(
            file,
            &binding.module_path,
            binding.member.as_deref()?,
            LIMIT,
        )
    }

    /// The class that the module `spec`, as written in `from`, exports as `name`.
    fn exported(&mut self, from: &str, spec: &str, name: &str, left: usize) -> Option<Class<'a>> {
        let left = left.checked_sub(1)?;
        let (target, _) = self.cg.js_ts_import_module(spec, from)?;
        let (file, parsed) = self.files.get_key_value(&target)?;
        let facts = self.cg.js_ts_exports.get(file)?;
        if facts.conflicted.contains(name) {
            return None;
        }
        let local = match facts.named.get(name) {
            Some(JsExportTarget::Class(local)) => local.as_str(),
            Some(
                JsExportTarget::ReExport {
                    module_path,
                    imported,
                }
                | JsExportTarget::ImportForward {
                    module_path,
                    imported,
                },
            ) => return self.exported(file, module_path, imported, left),
            Some(_) => return None,
            None => match parsed.js_ts_exported_class_name(name) {
                Some(local) => local,
                None if name == "default" => return None,
                None => {
                    // Two modules behind `export *` that export the name leave it out.
                    let mut found = facts
                        .star_reexports
                        .iter()
                        .filter_map(|module| self.exported(file, module, name, left));
                    let class = found.next()?;
                    return found.next().is_none().then_some(class);
                }
            },
        };
        let cache = self
            .caches
            .entry(file)
            .or_insert_with(JsBindingCache::for_sites);
        let node = parsed.js_ts_module_class(local, cache)?;
        Some(Class { file, parsed, node })
    }
}

/// Nothing visible replaces the class or its methods: no decorator, no parse error, and no
/// `C.prototype` in its file.
fn is_plain(class: Class<'_>) -> bool {
    let name = class.node.child_by_field_name("name");
    let written = name.is_some_and(|n| {
        let prototype = format!("{}.prototype", class.parsed.node_text(&n));
        class.parsed.source.contains(&prototype)
    });
    !written && !class.node.has_error() && !class.parsed.js_ts_class_decorated(class.node)
}
