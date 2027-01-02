//! Source proof for a function written as a member of a module-level object or class.
use super::props_keys::{definite_key, is_transparent_wrapper, strip_transparent_wrappers};
use crate::ast::js_binding::{is_class, JsBindingCache};
use crate::ast::js_binding_walk::Walk;
use crate::ast::{is_js_ts_function_like, ParsedFile};
use crate::call_graph::FunctionId;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(crate) type WrittenMembers = BTreeMap<(String, String), (bool, FunctionId)>;
pub(crate) type ImportedMemberWrites = BTreeMap<String, BTreeSet<Option<String>>>;

#[derive(Default)]
pub(crate) struct WrittenMemberCandidates<'a>(Vec<(Member<'a>, FunctionId)>);

struct Member<'a> {
    holder: Node<'a>,
    entry: Node<'a>,
    name: Option<Node<'a>>,
    export: Option<Node<'a>>,
}

#[derive(Default)]
struct ValueWrites<'a> {
    keys: BTreeSet<Option<&'a str>>,
    entries: BTreeMap<String, usize>,
    last_unknown: usize,
}

impl<'a> WrittenMemberCandidates<'a> {
    pub(crate) fn record(
        &mut self,
        parsed: &'a ParsedFile,
        function: Node<'a>,
        id: &FunctionId,
        cache: &mut JsBindingCache<'a>,
    ) {
        if let Some(member) = parsed.js_ts_written_member_candidate(function, cache) {
            self.0.push((member, id.clone()));
        }
    }

    pub(crate) fn finish(
        self,
        parsed: &'a ParsedFile,
        cache: &mut JsBindingCache<'a>,
        imports: &BTreeSet<String>,
    ) -> (WrittenMembers, ImportedMemberWrites) {
        let names: BTreeMap<_, _> = self
            .0
            .iter()
            .filter_map(|(m, _)| {
                let name = parsed.node_text(&m.name?);
                let class = m
                    .holder
                    .parent()
                    .filter(|_| m.holder.kind() == "class_body");
                Some((name, class))
            })
            .collect();
        let (uses, imported_writes) = parsed.js_ts_written_member_uses(&names, imports, cache);
        let mut values = BTreeMap::new();
        let mut members = BTreeMap::new();
        // A malformed declaration cannot establish a unique module binding.
        if parsed.tree.root_node().has_error() || (!self.0.is_empty() && !parsed.js_ts_is_module())
        {
            return (members, imported_writes);
        }
        for (candidate, id) in self.0 {
            let Member {
                holder,
                entry,
                name,
                export,
            } = candidate;
            let Some(member) = parsed.js_ts_entry_name(entry) else {
                continue;
            };
            let Some(value) = values
                .entry(holder.id())
                .or_insert_with(|| parsed.js_ts_value_writes(holder, name, export))
            else {
                continue;
            };
            let name = name.map(|n| parsed.node_text(&n));
            if value.entries.get(&member) != Some(&1)
                || value.last_unknown > entry.start_byte()
                || key_written(&value.keys, &member)
                || name
                    .and_then(|n| uses.get(n))
                    .is_some_and(|keys| key_written(keys, &member))
                || deferred_static_field(entry).is_some_and(|initializer| {
                    key_written(&parsed.js_ts_field_write_keys(initializer), &member)
                })
            {
                continue;
            }
            let exported_name = if export.is_some_and(|e| has(e, "default")) {
                "default"
            } else if let Some(name) = name {
                name
            } else {
                continue;
            };
            if let Some(local) = name.filter(|&name| name != exported_name) {
                members.insert((local.to_owned(), member.clone()), (false, id.clone()));
            }
            members.insert((exported_name.to_owned(), member), (export.is_some(), id));
        }
        (members, imported_writes)
    }
}

fn key_written<K: std::borrow::Borrow<str> + Ord>(
    keys: &BTreeSet<Option<K>>,
    member: &str,
) -> bool {
    keys.iter()
        .any(|key| key.as_ref().is_none_or(|key| key.borrow() == member))
}

fn has(node: Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk())
        .any(|child| child.kind() == kind)
}

fn field(node: Node<'_>) -> bool {
    matches!(node.kind(), "public_field_definition" | "field_definition")
}

fn decorated_element(entry: Node<'_>) -> bool {
    if entry.kind() == "decorator" || has(entry, "decorator") {
        return true;
    }
    entry
        .child_by_field_name("parameters")
        .is_some_and(|parameters| {
            parameters
                .named_children(&mut parameters.walk())
                .any(|param| has(param, "decorator"))
        })
}

fn deferred_static_field(entry: Node<'_>) -> Option<Node<'_>> {
    if !field(entry) || !has(entry, "static") {
        return None;
    }
    entry
        .child_by_field_name("value")
        .and_then(strip_transparent_wrappers)
        .filter(|n| {
            matches!(
                n.kind(),
                "arrow_function" | "function_expression" | "generator_function"
            )
        })
}

/// Climb only wrappers whose value is the node being wrapped.
fn through_wrappers(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent().filter(|p| {
        is_transparent_wrapper(p.kind())
            && strip_transparent_wrappers(*p) == strip_transparent_wrappers(node)
    }) {
        node = parent;
    }
    node
}

fn member_of(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    (matches!(parent.kind(), "member_expression" | "subscript_expression")
        && parent.child_by_field_name("object") == Some(node))
    .then_some(parent)
}

impl ParsedFile {
    fn js_ts_written_member_candidate<'a>(
        &'a self,
        function: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Member<'a>> {
        let entry = if function.kind() == "method_definition" {
            function
        } else {
            let expression = through_wrappers(function);
            let entry = expression.parent()?;
            if !(field(entry) || entry.kind() == "pair")
                || entry.child_by_field_name("value") != Some(expression)
            {
                return None;
            }
            entry
        };
        let holder = entry.parent()?;
        let mut value = match holder.kind() {
            "object" => holder,
            "class_body" if has(entry, "static") => holder.parent()?,
            _ => return None,
        };
        if has(entry, "get") || has(entry, "set") {
            return None;
        }
        let mut name = value.child_by_field_name("name");
        loop {
            value = through_wrappers(value);
            if let Some(call) = self.js_ts_freeze_call(value.parent()?, cache) {
                value = call;
            } else {
                break;
            }
        }
        let mut statement = value;
        let parent = value.parent()?;
        if parent.kind() == "variable_declarator"
            && parent.child_by_field_name("value") == Some(value)
        {
            name = parent
                .child_by_field_name("name")
                .filter(|n| n.kind() == "identifier");
            name?;
            statement = parent.parent()?;
            if !has(statement, "const") {
                return None;
            }
        } else if parent.kind() != "export_statement" && !is_class(value.kind()) {
            return None;
        }
        if name.is_some_and(|n| self.node_text(&n).contains('\\')) {
            return None;
        }
        let outer = statement.parent()?;
        let export = (outer.kind() == "export_statement").then_some(outer);
        (export.map_or(Some(outer), |n| n.parent())? == self.tree.root_node()).then_some(Member {
            holder,
            entry,
            name,
            export,
        })
    }

    fn js_ts_freeze_call<'a>(
        &'a self,
        arguments: Node<'a>,
        cache: &mut JsBindingCache<'a>,
    ) -> Option<Node<'a>> {
        let call = arguments.parent()?;
        if call.kind() != "call_expression"
            || call.child_by_field_name("arguments") != Some(arguments)
            || arguments
                .named_children(&mut arguments.walk())
                .filter(|n| !n.is_extra())
                .count()
                != 1
        {
            return None;
        }
        let callee = call.child_by_field_name("function")?;
        let object = callee.child_by_field_name("object")?;
        if self.node_text(&callee) != "Object.freeze" || !self.js_ts_unshadowed_ambient(object) {
            return None;
        }
        cache
            .object_freeze_unwritten
            .get_or_insert_with(|| self.js_ts_native_unwritten(&["Object", "freeze"]))
            .then_some(call)
    }

    fn js_ts_value_writes<'a>(
        &'a self,
        holder: Node<'a>,
        name: Option<Node<'a>>,
        export: Option<Node<'a>>,
    ) -> Option<ValueWrites<'a>> {
        let mut writes = ValueWrites::default();
        let class = holder.parent().filter(|_| holder.kind() == "class_body");
        let class_name = class
            .and_then(|n| n.child_by_field_name("name"))
            .map(|n| self.node_text(&n));
        if class.is_some_and(|n| has(n, "decorator")) || export.is_some_and(|n| has(n, "decorator"))
        {
            return None;
        }
        if let Some(heritage) = class.and_then(|n| {
            n.named_children(&mut n.walk())
                .find(|child| child.kind() == "class_heritage")
        }) {
            writes.keys.extend(self.js_ts_field_write_keys(heritage));
        }
        for entry in holder
            .named_children(&mut holder.walk())
            .filter(|n| !n.is_extra())
        {
            if class.is_some() && (entry.kind() == "class_static_block" || decorated_element(entry))
            {
                return None;
            }
            let deferred = class.is_some() && deferred_static_field(entry).is_some();
            if !deferred {
                writes.keys.extend(self.js_ts_field_write_keys(entry));
            }
            if entry.kind().ends_with("method_signature")
                || class.is_some() && !has(entry, "static")
            {
                continue;
            }
            let key = self.js_ts_entry_name(entry);
            let eager = class.is_some() && field(entry) && !deferred;
            let names = [class_name, name.map(|n| self.node_text(&n))];
            if class.is_some() && field(entry) && key.is_none()
                || !self.js_ts_keeps_to_itself(entry, names, eager)
            {
                return None;
            }
            if let Some(key) = key {
                *writes.entries.entry(key).or_insert(0) += 1;
            } else {
                writes.last_unknown = entry.end_byte();
            }
        }
        Some(writes)
    }

    /// Whether `entry` uses `this`, `super` and the `names` of its value only as the object of a
    /// member, and writes none with a computed key. The value of a static field runs at once
    /// (`eager`) and may neither write nor call through them.
    fn js_ts_keeps_to_itself(
        &self,
        entry: Node<'_>,
        names: [Option<&str>; 2],
        eager: bool,
    ) -> bool {
        let mut pending = vec![entry];
        while let Some(node) = pending.pop() {
            let receiver = matches!(node.kind(), "this" | "super")
                || reference_name(self, node).is_some_and(|name| names.contains(&Some(&name)));
            if receiver && !self.is_in_erased_type_context(node) && !binding_occurrence(node) {
                let value = through_wrappers(node);
                let Some(mut member) = member_of(value) else {
                    if !eager && self.js_ts_admitted_member_use(value) {
                        continue;
                    }
                    return false;
                };
                if !eager {
                    let key = member.child_by_field_name("property");
                    if self.member_is_write_target(member)
                        && key.and_then(|key| definite_key(self, key)).is_none()
                    {
                        return false;
                    }
                    pending.extend(node.named_children(&mut node.walk()));
                    continue;
                }
                while let Some(next) = member_of(through_wrappers(member)) {
                    member = next;
                }
                let value = through_wrappers(member);
                if self.member_is_write_target(member)
                    || value.parent().is_some_and(|p| {
                        p.child_by_field_name("function") == Some(value)
                            || p.child_by_field_name("constructor") == Some(value)
                    })
                {
                    return false;
                }
            }
            pending.extend(node.named_children(&mut node.walk()));
        }
        true
    }

    fn js_ts_entry_name(&self, entry: Node<'_>) -> Option<String> {
        let name = ["key", "name", "property"]
            .iter()
            .find_map(|field| entry.child_by_field_name(field))
            .or_else(|| (entry.kind() == "shorthand_property_identifier").then_some(entry))?;
        definite_key(self, name)
    }
}

fn reference_name<'a>(parsed: &'a ParsedFile, node: Node<'a>) -> Option<Cow<'a, str>> {
    if !matches!(
        node.kind(),
        "identifier" | "shorthand_property_identifier" | "shorthand_property_identifier_pattern"
    ) {
        return None;
    }
    let text = parsed.node_text(&node);
    if text.contains('\\') {
        ParsedFile::js_ts_decoded_identifier(text).map(Cow::Owned)
    } else {
        Some(Cow::Borrowed(text))
    }
}

impl ParsedFile {
    /// Scan only when the file has imported names or a candidate value. Collect use refusals
    /// and writes in the same pass, keyed by the actual module binding.
    fn js_ts_written_member_uses<'a>(
        &'a self,
        locals: &BTreeMap<&str, Option<Node<'a>>>,
        imports: &BTreeSet<String>,
        cache: &mut JsBindingCache<'a>,
    ) -> (ImportedMemberWrites, ImportedMemberWrites) {
        let mut uses = ImportedMemberWrites::new();
        let mut writes = ImportedMemberWrites::new();
        if locals.is_empty() && imports.is_empty() {
            return (uses, writes);
        }
        let root = self.tree.root_node();
        let mut pending = vec![root];
        let mut direct_eval = false;
        while let Some(node) = pending.pop() {
            if matches!(
                node.kind(),
                "import_statement"
                    | "export_clause"
                    | "namespace_export"
                    | "jsx_namespace_name"
                    | "interface_declaration"
                    | "implements_clause"
                    | "ambient_declaration"
            ) {
                continue;
            }
            pending.extend(node.named_children(&mut node.walk()));
            let Some(name) = reference_name(self, node) else {
                continue;
            };
            let local = locals.get(name.as_ref());
            let imported = imports.contains(name.as_ref());
            if name == "eval"
                && through_wrappers(node).parent().is_some_and(|p| {
                    p.kind() == "call_expression"
                        && p.child_by_field_name("function") == Some(through_wrappers(node))
                })
            {
                direct_eval = true;
            }
            if local.is_none() && !imported {
                continue;
            }
            let value = through_wrappers(node);
            let member = member_of(value);
            let written = member.filter(|member| self.member_is_write_target(*member));
            let builtin = member.is_none() && imported && self.js_ts_builtin_argument(value);
            // Of an imported name only the writes count, and they are rare.
            if local.is_none() && written.is_none() && !builtin
                || self.is_in_erased_type_context(node)
                || binding_occurrence(node)
            {
                continue;
            }
            match self.js_ts_binding_walk(node, &name, cache) {
                Walk::Found(scope, None)
                    if scope != root && local.copied().flatten() != Some(scope) =>
                {
                    continue
                }
                _ => {}
            }
            let write = written
                .map(|member| {
                    member
                        .child_by_field_name("property")
                        .and_then(|key| definite_key(self, key))
                })
                .or(builtin.then_some(None));
            if member.is_none() && local.is_some() && !self.js_ts_admitted_member_use(value) {
                uses.entry(name.to_string()).or_default().insert(None);
            }
            if let Some(key) = write {
                if local.is_some() {
                    uses.entry(name.to_string())
                        .or_default()
                        .insert(key.clone());
                }
                if imported {
                    writes.entry(name.into_owned()).or_default().insert(key);
                }
            }
        }
        for &name in locals.keys() {
            let (bindings, annex_b) = self.js_ts_scope_lookup(root, name, cache);
            if direct_eval || annex_b || bindings.is_some_and(|b| b.len() != 1) {
                uses.entry(name.to_owned()).or_default().insert(None);
            }
        }
        (uses, writes)
    }

    fn js_ts_admitted_member_use(&self, value: Node<'_>) -> bool {
        let Some(parent) = value.parent() else {
            return false;
        };
        match parent.kind() {
            "export_statement" => {
                has(parent, "default") && parent.child_by_field_name("value") == Some(value)
            }
            "jsx_opening_element" | "jsx_self_closing_element" | "jsx_closing_element" => {
                parent.child_by_field_name("name") == Some(value)
            }
            "unary_expression" => has(parent, "typeof"),
            "new_expression" => parent.child_by_field_name("constructor") == Some(value),
            "binary_expression" => {
                has(parent, "instanceof") && parent.child_by_field_name("right") == Some(value)
            }
            "extends_clause" => parent.child_by_field_name("value") == Some(value),
            "class_heritage" => true,
            _ => false,
        }
    }

    fn js_ts_builtin_argument(&self, value: Node<'_>) -> bool {
        let Some(arguments) = value
            .parent()
            .and_then(|p| {
                if p.kind() == "spread_element" {
                    p.parent()
                } else {
                    Some(p)
                }
            })
            .filter(|p| p.kind() == "arguments")
        else {
            return false;
        };
        arguments
            .parent()
            .filter(|p| p.kind() == "call_expression")
            .and_then(|p| p.child_by_field_name("function"))
            .and_then(strip_transparent_wrappers)
            .filter(|p| matches!(p.kind(), "member_expression" | "subscript_expression"))
            .and_then(|p| p.child_by_field_name("object"))
            .and_then(strip_transparent_wrappers)
            .and_then(|n| reference_name(self, n))
            .is_some_and(|name| matches!(name.as_ref(), "Object" | "Reflect"))
    }
}

/// Binding patterns can also appear as assignment targets. Follow only the pattern edges
/// until they reach a declaration, leaving the assignment forms to the reference scan.
fn binding_occurrence(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        let at = |field| parent.child_by_field_name(field) == Some(node);
        match parent.kind() {
            "variable_declarator" => return at("name"),
            "catch_clause" => return at("parameter"),
            "for_in_statement" => {
                return at("left") && parent.child_by_field_name("kind").is_some()
            }
            "formal_parameters" => return true,
            k if is_js_ts_function_like(k) || is_class(k) => return at("name") || at("parameter"),
            "array_pattern" | "object_pattern" | "rest_pattern" => {}
            "pair_pattern" if at("value") => {}
            "assignment_pattern" | "object_assignment_pattern" if at("left") => {}
            "required_parameter" | "optional_parameter" if at("pattern") || at("name") => {}
            _ => return false,
        }
        node = parent;
    }
    false
}
