//! The way up from a JS/TS class.

mod field;

use super::{identity, Budget, Form, Found, SuperSite};
use crate::ast::js_ts::exports::JsExportTarget;
use crate::ast::js_ts::field_class::JsFieldMembers;
use crate::ast::js_ts::props_keys::strip_transparent_wrappers;
use crate::ast::js_ts::super_calls::{JsBase, JsMember};
use crate::ast::{JsBindingCache, ParsedFile};
use crate::call_graph::{CallGraph, FunctionId, ImportBindingKind};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy)]
struct Class<'a> {
    file: &'a str,
    parsed: &'a ParsedFile,
    node: Node<'a>,
}

impl<'a> Class<'a> {
    fn name(self) -> Option<Cow<'a, str>> {
        let node = self.node.child_by_field_name("name")?;
        Some(identifier(self.parsed, node))
    }
}

pub(super) type FieldRoute<'r> = dyn FnMut(&str, &str, &str, &str) -> bool + 'r;

pub(super) struct Reader<'a, 'r> {
    cg: &'a CallGraph,
    files: &'a BTreeMap<String, ParsedFile>,
    field_route: &'r mut FieldRoute<'r>,
    caches: BTreeMap<&'a str, JsBindingCache<'a>>,
    prototype_access: BTreeMap<&'a str, bool>,
    static_writes: BTreeMap<&'a str, StaticWrites<'a>>,
    /// By file, class node and field name.
    field_classes: BTreeMap<(&'a str, usize, &'a str), Option<Class<'a>>>,
    field_members: BTreeMap<(&'a str, usize), Option<JsFieldMembers<'a>>>,
    instance_methods: BTreeMap<(&'a str, &'a str, usize, &'a str), Option<FunctionId>>,
}

impl<'a, 'r> Reader<'a, 'r> {
    pub(super) fn new(
        cg: &'a CallGraph,
        files: &'a BTreeMap<String, ParsedFile>,
        field_route: &'r mut FieldRoute<'r>,
    ) -> Self {
        Self {
            cg,
            files,
            field_route,
            caches: BTreeMap::new(),
            prototype_access: BTreeMap::new(),
            static_writes: BTreeMap::new(),
            field_classes: BTreeMap::new(),
            field_members: BTreeMap::new(),
            instance_methods: BTreeMap::new(),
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
            form: Form::SuperMethod,
            found: self.walk(class, call.name, call.is_static, &mut Budget::new()),
        })
    }

    pub(super) fn read_constructor(
        &mut self,
        file: &'a str,
        parsed: &'a ParsedFile,
        node: Node<'a>,
    ) -> Option<SuperSite> {
        let class = parsed.js_ts_super_constructor_call(node)?;
        let caller = field::instance_caller(file, parsed, node, class)?;
        let from = Class {
            file,
            parsed,
            node: class,
        };
        let mut files = BTreeSet::from([file]);
        let base = self.base(from, file, &mut files)?;
        files.insert(base.file);
        if !class_readable(from)
            || !class_readable(base)
            || base.parsed.js_ts_class_decorated(base.node)
            || rewrites_unseen(base.parsed)
            || !files.iter().all(|&file| self.file_readable(file))
        {
            return None;
        }
        let target = identity(
            base.parsed,
            base.parsed.js_ts_own_constructor(base.node)?,
            base.file,
        )?;
        for owner in [&caller, &target] {
            let mut at_line = self
                .cg
                .functions
                .get(&owner.name)?
                .iter()
                .filter(|id| id.file == owner.file && id.start_line == owner.start_line);
            if at_line.next() != Some(owner)
                || at_line.next().is_some()
                || self.cg.method_class_span_ambiguous.contains(owner)
            {
                return None;
            }
        }
        if target == caller {
            return None;
        }
        Some(SuperSite {
            caller: Some(caller),
            own: Vec::new(),
            form: Form::SuperConstructor,
            found: Found::Methods {
                targets: vec![target],
                certain: true,
            },
        })
    }

    fn walk(&mut self, from: Class<'a>, name: &str, is_static: bool, budget: &mut Budget) -> Found {
        let mut class = from;
        let mut certain = class_readable(from);
        let mut seen = BTreeSet::new();
        let mut files = BTreeSet::from([from.file]);
        let mut class_names = BTreeSet::new();
        if is_static {
            class_names.extend(from.name());
        }
        while budget.step() && seen.insert((class.file, class.node.id())) {
            let cache = self
                .caches
                .entry(class.file)
                .or_insert_with(JsBindingCache::for_sites);
            class = match class.parsed.js_ts_base(class.node, cache) {
                JsBase::None => return Found::Nothing,
                JsBase::Unknown => return Found::Unknown,
                JsBase::Local(node) => Class { node, ..class },
                JsBase::Import(local) => {
                    match self.imported(class.file, local, &mut files, budget, None) {
                        Ok((class, exports_readable)) => {
                            certain &= exports_readable;
                            // The name here of `export default class {}`.
                            class_names.insert(Cow::Borrowed(local));
                            class
                        }
                        Err(found) => return found,
                    }
                }
            };
            if seen.contains(&(class.file, class.node.id())) {
                return Found::Unknown;
            }
            certain &= class_readable(class) && !class.parsed.js_ts_class_decorated(class.node);
            if is_static {
                class_names.extend(class.name());
            }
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
                    let certain = certain
                        && files.iter().all(|&file| {
                            self.file_readable(file)
                                && (!is_static || self.static_readable(file, name, &class_names))
                        });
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

    fn file_readable(&mut self, file: &'a str) -> bool {
        let parsed = &self.files[file];
        !*self.prototype_access.entry(file).or_insert_with(|| {
            (PROTOTYPE.iter().any(|w| parsed.source.contains(w)) || parsed.source.contains("\\u"))
                && names_prototype(parsed)
        })
    }

    fn static_readable(
        &mut self,
        file: &'a str,
        name: &str,
        classes: &BTreeSet<Cow<'a, str>>,
    ) -> bool {
        let writes = self
            .static_writes
            .entry(file)
            .or_insert_with(|| StaticWrites::read(&self.files[file]));
        !writes.keys.contains(name) && writes.classes.is_disjoint(classes)
    }

    fn imported(
        &mut self,
        file: &'a str,
        local: &str,
        files: &mut BTreeSet<&'a str>,
        budget: &mut Budget,
        field_caller: Option<&str>,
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
            files,
            budget,
            field_caller,
        )
    }

    fn exported(
        &mut self,
        from: &'a str,
        spec: &'a str,
        name: &'a str,
        files: &mut BTreeSet<&'a str>,
        budget: &mut Budget,
        field_caller: Option<&str>,
    ) -> Result<(Class<'a>, bool), Found> {
        let mut pending = vec![(from, spec, name, Vec::new())];
        let mut seen = BTreeSet::new();
        let mut again: Vec<(&str, Vec<&str>)> = Vec::new();
        let mut found: Option<Class<'a>> = None;
        let mut unread = false;
        let mut claims_readable = true;
        while let Some((from, spec, name, mut route)) = pending.pop() {
            if !budget.step() {
                return Err(Found::Unknown);
            }
            // This walk takes a relative hop to the first indexed file, so it stays out of the
            // rows of a package entry: the certificate there proves one file, not its hops.
            let module = self
                .cg
                .js_ts_import_module(spec, from)
                .filter(|_| !self.cg.js_ts_package_module(spec, from))
                .and_then(|(target, _)| self.files.get_key_value(&target));
            let Some((file, parsed)) = module else {
                unread = true;
                continue;
            };
            if field_caller.is_some_and(|caller| !(self.field_route)(caller, from, spec, file)) {
                return Err(Found::Unknown);
            }
            if !seen.insert((file, name)) {
                again.push((file.as_str(), route));
                continue;
            }
            route.push(file.as_str());
            let facts = self.cg.js_ts_exports.get(file);
            if field_caller.is_some() && parsed.js_ts_has_type_export(name, facts) {
                return Err(Found::Nothing);
            }
            let (readable, explicit, declaration) =
                parsed.js_ts_super_export(name).ok_or(Found::Nothing)?;
            claims_readable &= readable;
            if !explicit {
                if name != "default" {
                    pending.extend(
                        facts
                            .into_iter()
                            .flat_map(|facts| &facts.star_reexports)
                            .map(|module| (file.as_str(), module.as_str(), name, route.clone())),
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
                pending.push((file, module_path, imported, route));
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
            files.extend(route);
        }
        if unread {
            return Err(Found::Unknown);
        }
        // Another way to a module that passes the class on.
        while let Some(at) = again.iter().position(|(file, _)| files.contains(file)) {
            files.extend(again.swap_remove(at).1);
        }
        found
            .map(|class| (class, claims_readable))
            .ok_or(Found::Unknown)
    }
}

fn class_readable(class: Class<'_>) -> bool {
    !class.node.has_error() && !has_static_block(class.node)
}

fn rewrites_unseen(parsed: &ParsedFile) -> bool {
    let root = parsed.tree.root_node();
    root.has_error()
        || ((parsed.source.contains("eval") || parsed.source.contains("\\u"))
            && parsed.js_ts_direct_eval_anywhere(&root))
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
        if node.child_count() == 0 {
            let text = parsed.node_text(&node);
            if PROTOTYPE.contains(&text)
                || (text.contains('\\')
                    && matches!(
                        node.kind(),
                        "identifier"
                            | "property_identifier"
                            | "type_identifier"
                            | "shorthand_property_identifier"
                            | "shorthand_property_identifier_pattern"
                    )
                    && PROTOTYPE.contains(&identifier(parsed, node).as_ref()))
            {
                return true;
            }
        }
        left.extend((0..node.child_count()).filter_map(|i| node.child(i)));
    }
    false
}

fn identifier<'a>(parsed: &'a ParsedFile, node: Node<'_>) -> Cow<'a, str> {
    let text = parsed.node_text(&node);
    if text.contains('\\') {
        if let Some(decoded) = ParsedFile::js_ts_decode_identifier_text(text) {
            return Cow::Owned(decoded);
        }
    }
    Cow::Borrowed(text)
}

#[derive(Default)]
struct StaticWrites<'a> {
    keys: BTreeSet<Cow<'a, str>>,
    classes: BTreeSet<Cow<'a, str>>,
}

impl<'a> StaticWrites<'a> {
    fn read(parsed: &'a ParsedFile) -> Self {
        let mut writes = Self::default();
        let mut left = vec![parsed.tree.root_node()];
        while let Some(node) = left.pop() {
            if let Some(target) = parsed.js_ts_write_target(node) {
                writes.target(parsed, target);
            } else if node.kind() == "call_expression" {
                writes.classes.extend(mutated_class(parsed, node));
            }
            left.extend((0..node.named_child_count()).filter_map(|i| node.named_child(i)));
        }
        writes
    }

    fn target(&mut self, parsed: &'a ParsedFile, node: Node<'_>) {
        let Some(node) = strip_transparent_wrappers(node) else {
            return;
        };
        match node.kind() {
            "member_expression" | "subscript_expression" => {
                if let Some(key) = member_key(parsed, node) {
                    self.keys.insert(key);
                } else if let Some(receiver) = node
                    .child_by_field_name("object")
                    .and_then(strip_transparent_wrappers)
                    .filter(|n| n.kind() == "identifier")
                {
                    self.classes.insert(identifier(parsed, receiver));
                }
            }
            "pair_pattern" | "assignment_pattern" | "object_assignment_pattern" => {
                let field = if node.kind() == "pair_pattern" {
                    "value"
                } else {
                    "left"
                };
                if let Some(target) = node.child_by_field_name(field) {
                    self.target(parsed, target);
                }
            }
            "array_pattern" | "object_pattern" | "rest_pattern" => {
                let mut cursor = node.walk();
                for target in node.named_children(&mut cursor) {
                    self.target(parsed, target);
                }
            }
            _ => {}
        }
    }
}

fn member_key<'a>(parsed: &'a ParsedFile, node: Node<'_>) -> Option<Cow<'a, str>> {
    if let Some(property) = node.child_by_field_name("property") {
        return Some(identifier(parsed, property));
    }
    let key = strip_transparent_wrappers(node.child_by_field_name("index")?)?;
    let text = parsed.node_text(&key);
    let literal = match key.kind() {
        "string" => text.get(1..text.len().checked_sub(1)?)?,
        "number" | "true" | "false" | "null" | "regex" => text,
        "template_string" => {
            let mut cursor = key.walk();
            if key
                .named_children(&mut cursor)
                .any(|n| n.kind() == "template_substitution")
            {
                return None;
            }
            text.get(1..text.len().checked_sub(1)?)?
        }
        _ => return None,
    };
    Some(Cow::Borrowed(literal))
}

fn mutated_class<'a>(parsed: &'a ParsedFile, call: Node<'_>) -> Option<Cow<'a, str>> {
    let callee = strip_transparent_wrappers(call.child_by_field_name("function")?)?;
    let (object, method) = if callee.kind() == "identifier" {
        (None, identifier(parsed, callee))
    } else {
        let object = callee
            .child_by_field_name("object")
            .and_then(strip_transparent_wrappers);
        (
            object.map(|node| identifier(parsed, node)),
            member_key(parsed, callee)?,
        )
    };
    if !matches!(
        (object.as_deref(), method.as_ref()),
        (_, "defineProperty" | "defineProperties")
            | (Some("Object"), "assign")
            | (Some("Reflect"), "set" | "deleteProperty")
    ) {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let first = strip_transparent_wrappers(
        arguments
            .named_children(&mut cursor)
            .find(|n| !n.is_extra())?,
    )?;
    (first.kind() == "identifier").then(|| identifier(parsed, first))
}
