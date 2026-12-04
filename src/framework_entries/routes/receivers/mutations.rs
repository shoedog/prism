use super::{
    attribute, children, writes::write_targets, PythonBindings, PythonKind, PythonRouter,
    PythonValue, SetupContext,
};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{
    python::{arguments, literal_string, normalized, ungroup},
    Reason,
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod escapes;
mod metadata;
mod reach;
mod values;
mod view_map;
use escapes::ViewArgument;
use metadata::MetadataWrites;
use reach::FileReach;
use values::{mutation_candidates, possible_values, unbound_name};
use view_map::ViewMapWrites;

type Allocation<'a> = (&'a str, usize);
type Mounts<'a> = BTreeMap<Allocation<'a>, BTreeSet<Allocation<'a>>>;

#[derive(Default)]
pub(super) struct AttributeWrites<'a> {
    routers: BTreeSet<Allocation<'a>>,
    escaped_mount_children: BTreeSet<Allocation<'a>>,
    converters: BTreeSet<Allocation<'a>>,
    replaced_configs: BTreeSet<Allocation<'a>>,
    router_belts: BTreeSet<&'a str>,
    converter_belts: BTreeSet<&'a str>,
    reach: FileReach<'a>,
    metadata: MetadataWrites<'a>,
    view_map: ViewMapWrites<'a>,
    view_arguments: BTreeMap<Allocation<'a>, Vec<ViewArgument<'a>>>,
}

fn allocation<'a>(router: &PythonRouter<'a>) -> Allocation<'a> {
    (
        router.allocation.file.path.as_str(),
        router.allocation.node.start_byte(),
    )
}

impl<'a> AttributeWrites<'a> {
    pub(super) fn index(bindings: &PythonBindings<'a>) -> Self {
        let mut writes = Self {
            reach: FileReach::index(bindings),
            ..Self::default()
        };
        let mut mounts = Mounts::new();
        for (&path, &file) in &bindings.files {
            for &node in bindings.nodes(path) {
                let mut stored = false;
                for target in write_targets(node) {
                    if let Some((object, field)) = attribute(target) {
                        let value = (node.kind() == "assignment"
                            && node.child_by_field_name("left") == Some(target))
                        .then(|| node.child_by_field_name("right"))
                        .flatten();
                        let field = normalized(file.node_text(&field));
                        writes.field(bindings, file, node, object, &field, value);
                        stored = true;
                    } else if target.kind() == "subscript" {
                        if let Some(container) = target.child_by_field_name("value") {
                            writes.container_write(bindings, file, container);
                        }
                        if node.kind() == "assignment"
                            && node.child_by_field_name("left") == Some(target)
                            && node.child_by_field_name("right").is_some()
                        {
                            writes.view_map.record(bindings, file, target);
                        }
                        stored = true;
                    }
                }
                if stored {
                    if let Some(value) = node.child_by_field_name("right") {
                        writes.escape(bindings, file, value, None);
                    }
                }
                if node.kind() == "call" {
                    writes.call(bindings, file, node, &mut mounts);
                }
            }
        }
        // A mount can pass its blueprint to an opaque implementation when
        // another site invalidates the parent receiver.
        let mut pending: Vec<_> = mounts
            .keys()
            .copied()
            .filter(|&parent| writes.router_tainted(parent))
            .collect();
        while let Some(parent) = pending.pop() {
            if let Some(children) = mounts.remove(&parent) {
                for child in children {
                    writes.routers.insert(child);
                    writes.escaped_mount_children.insert(child);
                    pending.push(child);
                }
            }
        }
        writes
    }

    fn router_tainted(&self, allocation: Allocation<'a>) -> bool {
        self.routers.contains(&allocation)
            || self
                .router_belts
                .contains(self.reach.component(allocation.0))
    }

    fn field(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        node: Node<'a>,
        object: Node<'a>,
        field: &str,
        value: Option<Node<'a>>,
    ) {
        let owners = possible_values(bindings, file, object);
        self.metadata
            .record(file, node, object, field, value, &owners);
        let resolved = matches!(
            owners.first(),
            Some(PythonValue::Module | PythonValue::Router(_) | PythonValue::Definition(_))
        );
        for owner in owners {
            if let PythonValue::Router(router) = owner {
                if field == "config" {
                    self.replaced_configs.insert(allocation(&router));
                }
                if !setup_field(bindings.fastapi, field) {
                    self.routers.insert(allocation(&router));
                }
            }
        }
        if !matches!(field, "converters" | "url_map") && !route_field(bindings.fastapi, field) {
            return;
        }
        let resolved = resolved || is_builtin_object(bindings, file, object);
        let component = self.reach.component(&file.path);
        if field == "converters" {
            let maps = url_map_owner(bindings, file, object);
            if maps.is_empty() && !resolved {
                self.converter_belts.insert(component);
            }
            self.converters.extend(maps);
        } else if !resolved {
            if field == "url_map" {
                self.converter_belts.insert(component);
            } else if route_field(bindings.fastapi, field) {
                self.router_belts.insert(component);
            }
        }
    }

    fn container_write(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        container: Node<'a>,
    ) {
        for (file, map) in members_named(bindings, file, container, "converters") {
            let maps = url_map_owner(bindings, file, map);
            if maps.is_empty() {
                self.converter_belts
                    .insert(self.reach.component(&file.path));
            }
            self.converters.extend(maps);
        }
    }

    fn call(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        mounts: &mut Mounts<'a>,
    ) {
        let Some(callee) = call.child_by_field_name("function") else {
            return;
        };
        let args = arguments(call);
        let mut native_owner = None;
        let function = normalized(file.node_text(&callee));
        if matches!(function.as_ref(), "setattr" | "delattr") {
            let slots = if function == "setattr" {
                &["obj", "name", "value"][..]
            } else {
                &["obj", "name"][..]
            };
            if let Some((owner, field)) = args.get(file, "obj", 0).written().zip(
                args.get(file, "name", 1)
                    .written()
                    .and_then(|name| literal_string(file, name)),
            ) {
                self.field(bindings, file, call, owner, &field, None);
                if args.accepts(file, slots, false)
                    && !args.unpacked()
                    && unbound_name(bindings, file, callee)
                {
                    native_owner = Some(owner);
                }
            }
        } else if let Some((object, method)) = attribute(callee) {
            let method = normalized(file.node_text(&method));
            let (mount, slot) = match bindings.fastapi {
                false => ("register_blueprint", "blueprint"),
                true => ("include_router", "router"),
            };
            if method == mount
                && args.accepts(file, &[slot], true)
                && !args.unpacked()
                && (!bindings.fastapi
                    || call
                        .parent()
                        .is_some_and(|p| p.kind() == "expression_statement"))
            {
                if let Some(child) = args.get(file, slot, 0).written() {
                    if self.mount_children(bindings, file, object, child, mounts) {
                        native_owner = Some(child);
                    }
                }
            }
            self.converters
                .extend(url_map_owner(bindings, file, object));
            if matches!(
                method.as_ref(),
                "update"
                    | "clear"
                    | "setdefault"
                    | "pop"
                    | "popitem"
                    | "__setitem__"
                    | "__delitem__"
                    | "__ior__"
            ) {
                self.container_write(bindings, file, object);
            }
        }
        for arg in args.nodes() {
            let value = if arg.kind() == "keyword_argument" {
                arg.child_by_field_name("value").unwrap_or(arg)
            } else {
                arg
            };
            if Some(value) != native_owner {
                self.escape(bindings, file, value, Some(call));
            }
        }
    }

    fn mount_children(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        object: Node<'a>,
        child: Node<'a>,
        mounts: &mut Mounts<'a>,
    ) -> bool {
        let context = SetupContext::default();
        let (children, proved_child) = match bindings.capture_value(&file.path, child, &context) {
            PythonValue::Router(router) if router.kind == PythonKind::Blueprint => {
                (vec![allocation(&router)], true)
            }
            PythonValue::Unknown(Reason::ImportedUnproven) => (
                mutation_candidates(bindings, file, child, true)
                    .into_iter()
                    .filter_map(|value| match value {
                        PythonValue::Router(router) if router.kind == PythonKind::Blueprint => {
                            Some(allocation(&router))
                        }
                        _ => None,
                    })
                    .collect(),
                false,
            ),
            _ => return false,
        };
        if children.is_empty() {
            return false;
        }
        if let PythonValue::Router(parent) = bindings.capture_value(&file.path, object, &context) {
            mounts
                .entry(allocation(&parent))
                .or_default()
                .extend(children);
            return proved_child;
        }
        // For an opaque parent, widen a traced child escape to its competing
        // allocations. A refused import alone (for example, inside a `with`)
        // gives no established child read to start from; a name with a second
        // binding occurrence (the certificate's count, redirect or star clause) does.
        if proved_child
            || bindings.competing_root(file, child)
            || matches!(
                bindings.value_at(&file.path, child, &context),
                PythonValue::Router(router) if router.kind == PythonKind::Blueprint
            )
        {
            self.routers.extend(children.iter().copied());
            self.escaped_mount_children.extend(children);
        }
        false
    }

    fn escape(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        expression: Node<'a>,
        call: Option<Node<'a>>,
    ) {
        let expression = ungroup(expression);
        match expression.kind() {
            "tuple"
            | "list"
            | "set"
            | "dictionary"
            | "pair"
            | "list_splat"
            | "dictionary_splat"
            | "conditional_expression"
            | "boolean_operator" => {
                for member in children(expression) {
                    self.escape(bindings, file, member, call);
                }
            }
            "identifier" | "attribute" | "call" => {
                let values = possible_values(bindings, file, expression);
                for value in values {
                    match value {
                        PythonValue::Router(router) => {
                            self.routers.insert(allocation(&router));
                        }
                        PythonValue::Definition(member)
                            if member.node.kind() == "function_definition" =>
                        {
                            if let Some(call) = call {
                                self.view_arguments
                                    .entry(metadata::definition(member))
                                    .or_default()
                                    .push(ViewArgument {
                                        file,
                                        call,
                                        value: expression,
                                    });
                            }
                        }
                        PythonValue::Opaque(member) => {
                            let Some((object, field)) = attribute(member.node) else {
                                continue;
                            };
                            match normalized(member.file.node_text(&field)).as_ref() {
                                "url_map" => self.converters.extend(router_allocations(
                                    bindings,
                                    member.file,
                                    object,
                                )),
                                "converters" => self.converters.extend(url_map_owner(
                                    bindings,
                                    member.file,
                                    object,
                                )),
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_builtin_object<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    object: Node<'a>,
) -> bool {
    let PythonValue::Opaque(member) =
        bindings.value_at(&file.path, object, &SetupContext::default())
    else {
        return false;
    };
    member.node.kind() == "call"
        && member
            .node
            .child_by_field_name("function")
            .is_some_and(|callee| {
                normalized(member.file.node_text(&callee)) == "object"
                    && unbound_name(bindings, member.file, callee)
            })
}

fn setup_field(fastapi: bool, field: &str) -> bool {
    if fastapi {
        return false;
    }
    matches!(
        field,
        "secret_key"
            | "debug"
            | "testing"
            | "wsgi_app"
            | "config"
            | "json"
            | "json_provider_class"
            | "json_encoder"
            | "json_decoder"
            | "session_interface"
            | "permanent_session_lifetime"
            | "jinja_env"
    )
}

const FASTAPI_ROUTE_FIELDS: &str = "get post put delete patch options head trace route api_route websocket add_api_route add_api_websocket_route add_route add_websocket_route include_router router routes";

fn route_field(fastapi: bool, field: &str) -> bool {
    if fastapi {
        return FASTAPI_ROUTE_FIELDS.split(' ').any(|name| name == field);
    }
    matches!(
        field,
        "route"
            | "get"
            | "post"
            | "put"
            | "delete"
            | "patch"
            | "add_url_rule"
            | "register_blueprint"
            | "endpoint"
            | "record_once"
            | "view_functions"
    )
}

fn url_map_owner<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    object: Node<'a>,
) -> Vec<Allocation<'a>> {
    members_named(bindings, file, object, "url_map")
        .into_iter()
        .flat_map(|(file, object)| router_allocations(bindings, file, object))
        .collect()
}

fn router_allocations<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    object: Node<'a>,
) -> impl Iterator<Item = Allocation<'a>> {
    possible_values(bindings, file, object)
        .into_iter()
        .filter_map(|value| match value {
            PythonValue::Router(router) => Some(allocation(&router)),
            _ => None,
        })
}

fn members_named<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    object: Node<'a>,
    field: &str,
) -> Vec<(&'a ParsedFile, Node<'a>)> {
    let object = ungroup(object);
    if object.kind() != "identifier"
        && attribute(object).is_none_or(|(_, name)| normalized(file.node_text(&name)) != field)
    {
        return vec![];
    }
    possible_values(bindings, file, object)
        .into_iter()
        .filter_map(|value| {
            let PythonValue::Opaque(member) = value else {
                return None;
            };
            let (object, name) = attribute(member.node)?;
            (normalized(member.file.node_text(&name)) == field).then_some((member.file, object))
        })
        .collect()
}

impl<'a> PythonBindings<'a> {
    pub(crate) fn escaped_mount_child(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
    ) -> bool {
        let PythonValue::Router(router) =
            self.evaluate(file, expression, file.node_text(&expression), context, 24)
        else {
            return false;
        };
        self.mutations
            .as_ref()
            .is_some_and(|writes| writes.escaped_mount_children.contains(&allocation(&router)))
    }

    pub(super) fn router_mutated(&self, router: &PythonRouter<'a>) -> bool {
        !self.attributing.get()
            && self
                .mutations
                .as_ref()
                .is_some_and(|writes| writes.router_tainted(allocation(router)))
    }

    pub(super) fn checked_router(&self, value: PythonValue<'a>) -> PythonValue<'a> {
        match value {
            PythonValue::Router(ref router) if self.router_mutated(router) => {
                PythonValue::Unknown(super::Reason::ReceiverUnproven)
            }
            _ => value,
        }
    }

    pub(crate) fn default_converters(&self, router: &PythonRouter<'a>) -> bool {
        router.kind == PythonKind::FlaskApp
            && self.mutations.as_ref().is_some_and(|writes| {
                let allocation = allocation(router);
                !writes.converters.contains(&allocation)
                    && !writes
                        .converter_belts
                        .contains(writes.reach.component(allocation.0))
            })
    }

    pub(crate) fn config_replaced(&self, identity: &super::RouterId) -> bool {
        self.mutations.as_ref().is_some_and(|writes| {
            writes
                .replaced_configs
                .contains(&(identity.file.as_str(), identity.construction_byte))
        })
    }
}
