use super::{
    attribute, children, writes::write_targets, PythonBindings, PythonKind, PythonRouter,
    PythonValue, SetupContext,
};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::python::{arguments, literal_string, normalized, ungroup};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod escapes;
mod fastapi_app;
mod metadata;
mod reach;
mod values;
mod view_map;
use escapes::ViewArgument;
use metadata::MetadataWrites;
use reach::FileReach;
use values::{possible_values, unbound_name};
use view_map::ViewMapWrites;

type Allocation<'a> = (&'a str, usize);

#[derive(Clone, Copy)]
enum MountArgument {
    Exempt,
    ReplacedMember,
}

#[derive(Default)]
pub(super) struct AttributeWrites<'a> {
    routers: BTreeSet<Allocation<'a>>,
    apps: fastapi_app::AppHandoffs<'a>,
    retained_mount_children: BTreeSet<Allocation<'a>>,
    replaced_mounts: BTreeSet<Allocation<'a>>,
    converters: BTreeSet<Allocation<'a>>,
    replaced_configs: BTreeSet<Allocation<'a>>,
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

fn mount_signature(fastapi: bool) -> (&'static str, &'static str) {
    if fastapi {
        ("include_router", "router")
    } else {
        ("register_blueprint", "blueprint")
    }
}

impl<'a> AttributeWrites<'a> {
    pub(super) fn index(bindings: &PythonBindings<'a>) -> Self {
        let mut writes = Self {
            reach: FileReach::index(bindings),
            ..Self::default()
        };
        let mut calls = Vec::new();
        for (&path, &file) in &bindings.files {
            for &node in bindings.nodes(path) {
                let mut stored = false;
                for target in write_targets(node) {
                    if bindings.fastapi {
                        writes.apps.observe_target(bindings, file, target);
                    }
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
                        writes.escape(bindings, file, value, None, None);
                    }
                }
                if bindings.fastapi && node.kind() == "return_statement" {
                    for value in children(node) {
                        writes.app_value(bindings, file, value);
                    }
                }
                if node.kind() == "call" {
                    if let Some(callee) = node.child_by_field_name("function") {
                        let native_owner = writes.reflective_write(bindings, file, node, callee);
                        calls.push((file, node, callee, native_owner));
                    }
                }
            }
        }
        // Member writes can occur anywhere in the resolved-write scope.
        for (file, call, callee, native_owner) in calls {
            writes.call(bindings, file, call, callee, native_owner);
        }
        writes
            .retained_mount_children
            .retain(|child| writes.routers.contains(child));
        writes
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
                let owner = allocation(&router);
                if field == "config" {
                    self.replaced_configs.insert(owner);
                }
                if !setup_field(bindings.fastapi, field) {
                    self.routers.insert(owner);
                    if bindings.fastapi && router.kind == PythonKind::FastApiApp {
                        self.apps.blocked.insert(owner);
                    }
                }
                if field == mount_signature(bindings.fastapi).0 {
                    self.replaced_mounts.insert(owner);
                }
            }
        }
        if !matches!(field, "converters" | "url_map") {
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
            self.converter_belts.insert(component);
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

    fn reflective_write(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        callee: Node<'a>,
    ) -> Option<Node<'a>> {
        if callee.kind() != "identifier" {
            return None;
        }
        let slots = match normalized(file.node_text(&callee)).as_ref() {
            "setattr" => &["obj", "name", "value"][..],
            "delattr" => &["obj", "name"][..],
            _ => return None,
        };
        let args = arguments(call);
        let owner = args.get(file, "obj", 0).written()?;
        let name = args.get(file, "name", 1).written()?;
        let field = literal_string(file, name)?;
        self.field(bindings, file, call, owner, &field, None);
        (args.accepts(file, slots, false)
            && !args.unpacked()
            && unbound_name(bindings, file, callee))
        .then_some(owner)
    }

    fn call(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        callee: Node<'a>,
        native_owner: Option<Node<'a>>,
    ) {
        let args = arguments(call);
        let mut mount_child = None;
        if let Some((object, method)) = attribute(callee) {
            if bindings.fastapi {
                self.apps.observe_call(bindings, file, object, method);
            }
            let method = normalized(file.node_text(&method));
            let (mount, slot) = mount_signature(bindings.fastapi);
            if method == mount
                && args.accepts(file, &[slot], true)
                && !args.unpacked()
                && (!bindings.fastapi
                    || call
                        .parent()
                        .is_some_and(|p| p.kind() == "expression_statement"))
            {
                if let Some(child) = args.get(file, slot, 0).written() {
                    let replaced = !self.replaced_mounts.is_empty()
                        && router_allocations(bindings, file, object)
                            .any(|owner| self.replaced_mounts.contains(&owner));
                    let mode = if replaced {
                        MountArgument::ReplacedMember
                    } else {
                        MountArgument::Exempt
                    };
                    mount_child = Some((child, mode));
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
                let mode = mount_child.and_then(|(child, mode)| (child == value).then_some(mode));
                self.escape(bindings, file, value, Some(call), mode);
            }
        }
    }

    fn escape(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        expression: Node<'a>,
        call: Option<Node<'a>>,
        mount_child: Option<MountArgument>,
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
                    self.escape(bindings, file, member, call, None);
                }
            }
            "identifier" | "attribute" | "call" => {
                let values = possible_values(bindings, file, expression);
                for value in values {
                    match value {
                        PythonValue::Router(router) => {
                            let owner = allocation(&router);
                            if let Some(mode) =
                                mount_child.filter(|_| router.kind == PythonKind::Blueprint)
                            {
                                if !bindings.fastapi {
                                    // A mount can retain a Flask source row for a refused child.
                                    self.retained_mount_children.insert(owner);
                                }
                                if matches!(mode, MountArgument::Exempt) {
                                    continue;
                                }
                            }
                            if bindings.fastapi
                                && router.kind == PythonKind::FastApiApp
                                && self
                                    .apps
                                    .observe_use(bindings, file, expression, call, &router)
                            {
                                continue;
                            }
                            self.routers.insert(owner);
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
            "expression_list" if bindings.fastapi => self.app_value(bindings, file, expression),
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
    pub(crate) fn retained_mount_child(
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
        self.mutations.as_ref().is_some_and(|writes| {
            writes
                .retained_mount_children
                .contains(&allocation(&router))
        })
    }

    pub(super) fn router_mutated(&self, router: &PythonRouter<'a>) -> bool {
        self.router_allocation_mutated(router.allocation.file, router.allocation.node)
    }

    pub(crate) fn router_allocation_mutated(&self, file: &ParsedFile, call: Node<'_>) -> bool {
        let allocation = (file.path.as_str(), call.start_byte());
        !self.attributing.get()
            && self
                .mutations
                .as_ref()
                .is_some_and(|writes| writes.routers.contains(&allocation))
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

impl<'a> PythonBindings<'a> {
    /// Trace the application at the write site, including an escaped allocation. The
    /// position-free mutation walk can include an earlier binding the write cannot reach.
    pub(in crate::framework_entries::routes) fn fastapi_write_app(
        &self,
        file: &'a ParsedFile,
        object: Node<'a>,
    ) -> Option<PythonRouter<'a>> {
        let held = self.attributing.replace(true);
        let value = self.value_at(&file.path, object, &SetupContext::default());
        self.attributing.set(held);
        match value {
            PythonValue::Router(router) if router.kind == PythonKind::FastApiApp => Some(router),
            _ => None,
        }
    }

    /// The candidate walk is attribution only. Include every plausible target of a refused
    /// write, while leaving the ordinary receiver certificate unchanged.
    pub(crate) fn fastapi_write_targets(
        &self,
        file: &'a ParsedFile,
        object: Node<'a>,
    ) -> impl Iterator<Item = super::RouterId> + use<'a> {
        let held = self.attributing.replace(true);
        let values = values::mutation_candidates(self, file, object, true);
        self.attributing.set(held);
        values.into_iter().filter_map(|value| match value {
            PythonValue::Router(router) => Some(router.identity),
            _ => None,
        })
    }
}
