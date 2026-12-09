//! Evidence captured before entry-local replay is reduced to the source census.
use super::super::{
    snapshots::{allocation_target, options, prefix, prefix_text, Mount, ROUTER_KEYS},
    *,
};
use super::{ActivationWitness, Diagnostic, Provenance, Trigger, TriggerEvidence};
use crate::framework_entries::routes::{receivers::PythonRouter, Reason::*};
use std::collections::{BTreeMap, BTreeSet};

pub(in super::super) fn constructor_prefix<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    node: Node<'a>,
    kind: PythonKind,
    publication: bool,
) -> Result<String, Reason> {
    if kind == PythonKind::FastApiApp {
        let handled = if publication {
            &[
                "docs_url",
                "redoc_url",
                "openapi_url",
                "swagger_ui_oauth2_redirect_url",
            ][..]
        } else {
            &["docs_url", "redoc_url", "openapi_url"][..]
        };
        let metadata = &["responses", "include_in_schema", "title", "version"][..];
        let args = arguments(node);
        let docs_valid = if publication {
            docs_valid(file, &args)
        } else {
            handled
                .iter()
                .all(|key| matches!(args.keyword(file, key).none_as_absent(), PythonArg::Absent))
        };
        return (docs_valid && options(bindings, file, node, &[], (handled, metadata)))
            .then(String::new)
            .ok_or(UnsupportedRegistration);
    }
    if !options(bindings, file, node, &[], ROUTER_KEYS) {
        return Err(UnsupportedRegistration);
    }
    let prefix = prefix(file, arguments(node).keyword(file, "prefix"));
    prefix_text(&prefix).map(str::to_owned)
}

pub(in super::super) fn router_prefix<'a>(
    bindings: &PythonBindings<'a>,
    router: &PythonRouter<'a>,
    publication: bool,
) -> Result<String, Reason> {
    let PythonMember { file, node } = router.allocation;
    constructor_prefix(bindings, file, node, router.kind, publication)
}

/// Starlette's `compile_path` accepts the path (DESIGN 12.8, F3): every brace belongs to
/// `{name}` or `{name:converter}` of a built-in converter, and no name repeats.
fn compiles(path: &str) -> bool {
    let name = |text: &str| {
        let mut chars = text.chars();
        chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && chars.all(|next| next.is_ascii_alphanumeric() || next == '_')
    };
    let mut seen = BTreeSet::new();
    let mut rest = path;
    while let Some(open) = rest.find(['{', '}']) {
        let Some((param, after)) = rest[open..]
            .strip_prefix('{')
            .and_then(|inner| inner.split_once('}'))
        else {
            return false;
        };
        let (key, converter) = param.split_once(':').unzip();
        let key = key.unwrap_or(param);
        if !name(key)
            || converter.is_some_and(|c| !matches!(c, "str" | "path" | "int" | "float" | "uuid"))
            || !seen.insert(key)
        {
            return false;
        }
        rest = after;
    }
    true
}

pub(in super::super) fn installed(path: &str, kind: PythonKind) -> bool {
    compiles(path) && (kind != PythonKind::FastApiApp || path.starts_with('/'))
}

fn docs_valid(file: &ParsedFile, args: &PythonArgs<'_>) -> bool {
    let enabled = |key| match args.keyword(file, key) {
        PythonArg::Absent => Some(true), // The native default is enabled and valid.
        PythonArg::Written(node) if ungroup(node).kind() == "none" => Some(false),
        PythonArg::Written(node) => literal_string(file, node).and_then(|path| {
            if path.is_empty() {
                Some(false)
            } else {
                installed(&path, PythonKind::FastApiApp).then_some(true)
            }
        }),
        PythonArg::Unknown(_) => None,
    };
    match enabled("openapi_url") {
        Some(false) => true,
        Some(true) => {
            enabled("redoc_url").is_some()
                && match enabled("docs_url") {
                    Some(false) => true,
                    Some(true) => enabled("swagger_ui_oauth2_redirect_url").is_some(),
                    None => false,
                }
        }
        None => false,
    }
}

#[derive(Default)]
pub(in super::super) struct ReplayEvidence {
    pub activation: Vec<ActivationWitness>,
    pub applications: BTreeSet<RouterId>,
    pub triggers: BTreeMap<RouterId, BTreeSet<TriggerEvidence>>,
    pub source_includes: BTreeMap<RouterId, BTreeSet<(usize, RouterId)>>,
    pub route_classes: BTreeMap<RouterId, Site>,
    pub unsupported: BTreeSet<Site>,
    pub diagnostics: BTreeSet<Diagnostic>,
    pub unvalidated: BTreeSet<RouterId>,
    pub cutoff: Option<(Site, Option<RouterId>)>,
}

impl ReplayEvidence {
    pub(in super::super) fn observe_allocation<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        kind: PythonKind,
        owner: &RouterId,
        escaped: bool,
    ) {
        let provenance = if escaped || !bindings.certified_module_name(file, &owner.binding) {
            Provenance::ConstructorTraced
        } else {
            Provenance::Certified
        };
        self.allocation(bindings, file, call, kind, owner, provenance);
    }

    fn allocation<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        kind: PythonKind,
        owner: &RouterId,
        provenance: Provenance,
    ) {
        self.activation.push(ActivationWitness {
            site: site(file, call),
            identity: Some(owner.clone()),
            kind: provenance,
        });
        if constructor_prefix(bindings, file, call, kind, true).is_err() {
            self.unvalidated.insert(owner.clone());
        }
        if kind != PythonKind::FastApiApp {
            if let Some(class) = arguments(call).keyword(file, "route_class").written() {
                let argument = class
                    .parent()
                    .filter(|node| node.kind() == "keyword_argument");
                self.route_classes
                    .insert(owner.clone(), site(file, argument.unwrap_or(class)));
            }
            return;
        }
        self.applications.insert(owner.clone());
        if let Some(routes) = arguments(call)
            .keyword(file, "routes")
            .written()
            .map(ungroup)
        {
            if matches!(routes.kind(), "list" | "tuple") {
                for seed in children(routes).into_iter().map(ungroup) {
                    if seed.kind() == "call"
                        && seed
                            .child_by_field_name("function")
                            .is_some_and(|callee| bindings.fastapi_route_object(file, callee))
                    {
                        self.trigger(owner, Trigger::RouteObject, site(file, seed));
                    }
                }
            }
        }
    }

    pub(in super::super) fn trace<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        owner: Option<&RouterId>,
        hint: Option<&Site>,
    ) {
        if let Some(owner) = owner {
            if let Some((file, call, kind)) = constructor(bindings, owner) {
                self.allocation(
                    bindings,
                    file,
                    call,
                    kind,
                    owner,
                    Provenance::ConstructorTraced,
                );
                return;
            }
        }
        if let Some(site) = hint {
            self.activation.push(ActivationWitness {
                site: site.clone(),
                identity: None,
                kind: Provenance::ConstructorTraced,
            });
        }
    }

    /// A direct include can name both allocations even when no installed copy is proved.
    pub(in super::super) fn observe_source_include<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        object: Node<'a>,
        mount: &Mount,
    ) {
        let Receiver::Router {
            identity: child, ..
        } = &mount.child
        else {
            return;
        };
        if !matches!(
            constructor(bindings, child),
            Some((_, _, PythonKind::Blueprint))
        ) {
            return;
        }
        let parent = match &mount.parent {
            Receiver::Router { identity, .. } => Some(identity.clone()),
            Receiver::Unproven { .. } => bindings
                .fastapi_write_app(file, object)
                .map(|app| app.identity),
        };
        if let Some(parent) = parent.filter(|id| id.file == file.path && id != child) {
            self.source_includes
                .entry(parent)
                .or_default()
                .insert((mount.site.start_byte, child.clone()));
        }
    }

    pub(in super::super) fn observe_mount<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        object: Node<'a>,
        child: Option<Node<'a>>,
        mount: &Mount,
        can_unresolve: bool,
    ) {
        let context = SetupContext::default();
        bindings.note_candidate(file, object, &context);
        if let Some(child) = child {
            bindings.note_candidate(file, child, &context);
            if matches!(mount.child, Receiver::Unproven { .. }) {
                let owner = bindings.fastapi_attribution(file, child, &context);
                let hint = owner
                    .is_none()
                    .then(|| bindings.router_hint_node(file, child, &context))
                    .flatten()
                    .map(|call| site(file, call));
                self.trace(bindings, owner.as_ref(), hint.as_ref());
            }
        }
        let owner = match &mount.parent {
            Receiver::Router { identity, .. } => Some(identity),
            Receiver::Unproven { .. } => {
                let hint = mount
                    .attributed
                    .is_none()
                    .then(|| bindings.router_hint_node(file, object, &context))
                    .flatten()
                    .map(|call| site(file, call));
                self.trace(bindings, mount.attributed.as_ref(), hint.as_ref());
                mount.attributed.as_ref()
            }
        };
        if can_unresolve
            && mount.reasons.iter().any(|&(_, reason)| {
                matches!(
                    reason,
                    MountChildUnproven
                        | ReceiverUnproven
                        | ImportedUnproven
                        | SetupOrderUnproven
                        | SetupActivationUnproven
                        | SetupGuardUnproven
                        | RuntimeGeneratedRegistration
                        | VariablePrefix
                )
            })
            && owner.is_some_and(|owner| {
                // A proved router parent carries its own flag: the router's source is incomplete
                // whether or not an entry replayed the application that includes it.
                self.applications.contains(owner) || matches!(mount.parent, Receiver::Router { .. })
            })
        {
            self.trigger(
                owner.expect("checked owner"),
                Trigger::UnresolvedMount,
                mount.site.clone(),
            );
        }
    }

    pub(in super::super) fn observe_write<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        owner: Node<'a>,
        event: Node<'a>,
        kind: Trigger,
    ) {
        let Some(app) = bindings
            .fastapi_write_app(file, owner)
            .filter(|app| allocation_target(app.allocation.node).is_some())
        else {
            return;
        };
        self.applications.insert(app.identity.clone());
        self.trigger(&app.identity, kind, site(file, event));
    }

    pub(in super::super) fn observe_other_call<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        owner: Node<'a>,
        method: Node<'a>,
    ) {
        if normalized(file.node_text(&method)) == "mount"
            && bindings
                .fastapi_attribution(file, owner, &SetupContext::default())
                .is_some()
        {
            self.diagnostics.insert(Diagnostic {
                site: site(file, call),
                reason: UnsupportedRegistration,
            });
        }
    }

    pub(in super::super) fn trigger(&mut self, owner: &RouterId, kind: Trigger, site: Site) {
        self.triggers
            .entry(owner.clone())
            .or_default()
            .insert(TriggerEvidence { kind, site });
    }

    pub(in super::super) fn cutoff(&mut self, site: Site, owner: Option<RouterId>) {
        self.cutoff.get_or_insert((site, owner));
    }
}

fn constructor<'a>(
    bindings: &PythonBindings<'a>,
    owner: &RouterId,
) -> Option<(&'a ParsedFile, Node<'a>, PythonKind)> {
    let &file = bindings.files.get(owner.file.as_str())?;
    let at = owner.construction_byte;
    let node = file
        .tree
        .root_node()
        .descendant_for_byte_range(at, at + 1)?;
    let call = std::iter::successors(Some(node), |node| node.parent())
        .find(|node| node.kind() == "call" && node.start_byte() == at)?;
    let callee = call.child_by_field_name("function")?;
    match bindings.value_at(&file.path, callee, &SetupContext::default()) {
        PythonValue::Constructor(kind @ (PythonKind::FastApiApp | PythonKind::Blueprint)) => {
            Some((file, call, kind))
        }
        _ => None,
    }
}

pub(in super::super) fn route_list_owner<'a>(
    file: &ParsedFile,
    target: Node<'a>,
) -> Option<Node<'a>> {
    let (owner, field) = attribute(target)?;
    if normalized(file.node_text(&field)) != "routes" {
        return None;
    }
    Some(
        attribute(owner)
            .filter(|(_, name)| normalized(file.node_text(name)) == "router")
            .map_or(owner, |(app, _)| app),
    )
}

pub(in super::super) fn route_list_mutation<'a>(
    file: &ParsedFile,
    object: Node<'a>,
    method: Node<'_>,
) -> Option<Node<'a>> {
    matches!(
        normalized(file.node_text(&method)).as_ref(),
        "append"
            | "extend"
            | "insert"
            | "clear"
            | "pop"
            | "remove"
            | "reverse"
            | "sort"
            | "__setitem__"
            | "__delitem__"
            | "__iadd__"
            | "__imul__"
    )
    .then(|| route_list_owner(file, object))
    .flatten()
}

/// A route-class replacement or a route-list store/update/delete.
pub(in super::super) fn write_owner<'a>(
    file: &ParsedFile,
    target: Node<'a>,
    publication: bool,
) -> Option<(Node<'a>, Trigger)> {
    if let Some(owner) = route_list_owner(file, target) {
        return Some((owner, Trigger::RouteListWrite));
    }
    let (owner, field) = attribute(target)?;
    if !publication || normalized(file.node_text(&field)) != "route_class" {
        return None;
    }
    let app = attribute(owner)
        .filter(|(_, name)| normalized(file.node_text(name)) == "router")
        .map(|(app, _)| app)?;
    Some((app, Trigger::RouteClass))
}
