//! Private replay of native API installations in scheduled Python module bodies.
use super::{
    publication::evidence::{installed, route_list_mutation, router_prefix, ReplayEvidence},
    schedule, *,
};

mod projection;
mod writes;
use crate::framework_entries::routes::{
    receivers::{python_scope, PythonRouter},
    MountPrefix,
    Reason::*,
};
#[allow(unused_imports)] // Staged producer.
pub(crate) use projection::collect;
pub(super) use projection::collect_for_publication;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use writes::RefusedWrites;

#[derive(Default)]
pub(crate) struct Snapshots {
    pub facts: Vec<FastApiFact>,
    pub mounts: Vec<Mount>,
    pub sequences: BTreeMap<RouterId, Sequence>,
    pub rejections: Vec<(Site, Option<RouterId>)>,
}

pub(crate) struct Mount {
    pub site: Site,
    pub statement: usize,
    pub parent: Receiver,
    pub attributed: Option<RouterId>,
    pub child: Receiver,
    pub prefix: MountPrefix,
    pub guard: Option<String>,
    pub version: Option<Version>,
    pub reasons: Vec<(&'static str, Reason)>,
    pub tags: Option<String>,
    pub dependencies: Option<String>,
}

pub(crate) struct Version {
    pub len: usize,
    pub stop: Option<Reason>,
}

#[derive(Default)]
pub(crate) struct Sequence {
    pub slots: Vec<Slot>,
    /// The entry's copy ancestry, retained even when a shared module has another census view.
    pub copy_links: Arc<[CopyLink]>,
    pub stop: Option<(Site, Reason)>,
}

pub(crate) struct Slot {
    pub origin: usize,
    pub path: String,
    // (source mount index, child slot index). The mount carries the child allocation.
    pub via: Option<(usize, usize)>,
    pub copy_link: Option<usize>,
}

pub(crate) struct CopyLink {
    pub site: Site,
    pub ordinal: usize,
    pub child_link: Option<usize>,
}

pub(super) fn prefix(file: &ParsedFile, arg: PythonArg<'_>) -> MountPrefix {
    match arg {
        PythonArg::Absent => MountPrefix::Absent,
        PythonArg::Written(node) => literal_string(file, node).map_or_else(
            || MountPrefix::Unevaluated {
                text: file.node_text(&node).into(),
            },
            |value| MountPrefix::Literal { value },
        ),
        PythonArg::Unknown(node) => MountPrefix::Unevaluated {
            text: file.node_text(&node).into(),
        },
    }
}

pub(super) fn prefix_text(prefix: &MountPrefix) -> Result<&str, Reason> {
    match prefix {
        MountPrefix::Absent => Ok(""),
        MountPrefix::Literal { value }
            if value.is_empty() || (value.starts_with('/') && !value.ends_with('/')) =>
        {
            Ok(value)
        }
        MountPrefix::Literal { .. } => Err(UnsupportedRegistration),
        MountPrefix::Unevaluated { .. } => Err(VariablePrefix),
    }
}

/// Keywords of a registration that only feed OpenAPI, serialization or per-request execution
/// (DESIGN 12.8, F2): they cannot add, remove or re-path a route.
const ROUTE_METADATA: &[&str] = &[
    "response_model",
    "summary",
    "openapi_extra",
    "status_code",
    "dependencies",
    "tags",
    "response_model_exclude_none",
    "responses",
    "response_class",
    "deprecated",
    "include_in_schema",
];

/// The (handled, ignorable) keywords of one registration family.
pub(super) fn family_keys(family: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match family {
        "verb" => (&["path", "name", "operation_id"], ROUTE_METADATA),
        "api_route" => (&["path", "methods", "name", "operation_id"], ROUTE_METADATA),
        "add_api_route" => (
            &["path", "endpoint", "methods", "name", "operation_id"],
            ROUTE_METADATA,
        ),
        "websocket" => (&["path", "name"], &[]),
        "add_api_websocket_route" => (&["path", "endpoint", "name"], &[]),
        _ => (&[], &[]),
    }
}

const INCLUDE_KEYS: (&[&str], &[&str]) = (
    &["router", "prefix", "tags"],
    &[
        "responses",
        "deprecated",
        "include_in_schema",
        "dependencies",
    ],
);

/// An inert expression (DESIGN 12.8): its evaluation runs no call. Under `dependencies` a call
/// of import-proven `fastapi.Depends` or `fastapi.Security` with inert arguments is inert too.
fn inert<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    node: Node<'a>,
    dependencies: bool,
) -> bool {
    let node = ungroup(node);
    let all = |node: Node<'a>| {
        children(node)
            .into_iter()
            .all(|item| inert(bindings, file, item, dependencies))
    };
    let field = |name| {
        node.child_by_field_name(name)
            .is_some_and(|part| inert(bindings, file, part, dependencies))
    };
    match node.kind() {
        "integer" | "float" | "true" | "false" | "none" | "identifier" => true,
        "string" | "concatenated_string" => literal_string(file, node).is_some(),
        "attribute" => chain(node),
        "list" | "tuple" | "set" | "dictionary" | "list_splat" | "dictionary_splat" => all(node),
        "pair" => field("key") && field("value"),
        "keyword_argument" => field("value"),
        "call" => {
            dependencies
                && node
                    .child_by_field_name("function")
                    .and_then(|callee| bindings.fastapi_dependency(file, callee))
                    .is_some_and(|member| binds_dependency(file, node, member))
                && arguments(node)
                    .nodes()
                    .into_iter()
                    .all(|arg| inert(bindings, file, arg, dependencies))
        }
        _ => false,
    }
}

/// A type expression (DESIGN 12.8, F2), the only non-literal shape inert in a type position:
/// a name, dotted path, `None`, string literal, a subscript of a type expression whose arguments
/// are type expressions, constants or tuples or lists of them, or `|` between type expressions.
fn type_expression(file: &ParsedFile, node: Node) -> bool {
    let node = ungroup(node);
    match node.kind() {
        "identifier" | "none" => true,
        "attribute" => chain(node),
        "string" | "concatenated_string" => literal_string(file, node).is_some(),
        "subscript" => {
            let Some(base) = node.child_by_field_name("value") else {
                return false;
            };
            let argument = |arg: Node| {
                let arg = ungroup(arg);
                let item = |item: Node| {
                    type_expression(file, item)
                        || matches!(ungroup(item).kind(), "integer" | "float" | "true" | "false")
                };
                match arg.kind() {
                    "tuple" | "list" => children(arg).into_iter().all(item),
                    _ => item(arg),
                }
            };
            type_expression(file, base)
                && children(node)
                    .into_iter()
                    .filter(|n| *n != base)
                    .all(argument)
                && children(node).len() > 1
        }
        "binary_operator" => {
            node.child_by_field_name("operator")
                .is_some_and(|op| file.node_text(&op) == "|")
                && node
                    .child_by_field_name("left")
                    .zip(node.child_by_field_name("right"))
                    .is_some_and(|(l, r)| type_expression(file, l) && type_expression(file, r))
        }
        _ => false,
    }
}

/// The call binds the native signature (FastAPI 0.115.12) and passes a dependency:
/// `Depends(dependency=None, *, use_cache=True)`, `Security(dependency=None, *, scopes=None,
/// use_cache=True)`. Exactly one of the first positional argument and `dependency=`.
fn binds_dependency(file: &ParsedFile, call: Node, member: &str) -> bool {
    let args = arguments(call);
    if args.unpacked() || args.0.is_none_or(|node| node.has_error()) {
        return false;
    }
    let allowed: &[&str] = match member {
        "Depends" => &["dependency", "use_cache"],
        _ => &["dependency", "scopes", "use_cache"],
    };
    let (mut positional, mut seen) = (0, BTreeSet::new());
    for arg in args.nodes() {
        if arg.kind() == "keyword_argument" {
            let Some(key) = arg.child_by_field_name("name") else {
                return false;
            };
            let key = normalized(file.node_text(&key));
            if !allowed.contains(&key.as_ref()) || !seen.insert(key) {
                return false;
            }
        } else {
            positional += 1;
        }
    }
    positional <= 1
        && (positional == 1) != seen.contains("dependency")
        && (positional == 0
            || args
                .nodes()
                .first()
                .is_some_and(|n| n.kind() != "keyword_argument"))
}

fn chain(node: Node) -> bool {
    match node.kind() {
        "identifier" => true,
        "attribute" => node.child_by_field_name("object").is_some_and(chain),
        _ => false,
    }
}

/// A non-installing keyword's value. Native FastAPI asserts each response is a dict.
pub(super) fn ignorable_value<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    key: &str,
    value: Node<'a>,
) -> bool {
    match key {
        "response_model" => type_expression(file, value),
        "responses" if value.kind() == "dictionary" => {
            let mut literal_keys = BTreeSet::new();
            children(value).into_iter().all(|entry| {
                let literal = entry
                    .child_by_field_name("key")
                    .map(ungroup)
                    .filter(|key| {
                        matches!(key.kind(), "integer" | "string" | "concatenated_string")
                    })
                    .map(|key| {
                        literal_string(file, key).unwrap_or_else(|| file.node_text(&key).into())
                    });
                literal.is_none_or(|key| literal_keys.insert(key))
                    && (entry.kind() == "dictionary_splat"
                        || entry.child_by_field_name("value").map(ungroup).is_some_and(
                            |response| response.kind() == "dictionary" || chain(response),
                        ))
            }) && inert(bindings, file, value, false)
        }
        "responses" => chain(value),
        _ => inert(bindings, file, value, key == "dependencies"),
    }
}

pub(super) fn options<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    call: Node<'a>,
    positions: &[&str],
    (handled, ignorable): (&[&str], &[&str]),
) -> bool {
    let args = arguments(call);
    args.accepts(file, positions, true)
        && !args.unpacked()
        && args
            .nodes()
            .into_iter()
            .skip_while(|node| node.kind() != "keyword_argument")
            .all(|node| {
                let Some(name) = node.child_by_field_name("name") else {
                    return false;
                };
                let Some(value) = node.child_by_field_name("value").map(ungroup) else {
                    return false;
                };
                let key = normalized(file.node_text(&name));
                if !handled.contains(&key.as_ref()) {
                    return ignorable.contains(&key.as_ref())
                        && ignorable_value(bindings, file, &key, value);
                }
                match key.as_ref() {
                    "tags" => {
                        value.kind() == "list"
                            && children(value)
                                .into_iter()
                                .all(|item| literal_string(file, item).is_some())
                    }
                    "name" | "operation_id" => {
                        value.kind() == "none" || literal_string(file, value).is_some()
                    }
                    _ => true,
                }
            })
}

pub(super) fn allocation_target(call: Node<'_>) -> Option<Node<'_>> {
    let mut value = call;
    while let Some(group) = value
        .parent()
        .filter(|node| node.kind() == "parenthesized_expression")
    {
        value = group;
    }
    let assignment = value.parent()?;
    let statement = assignment.parent()?;
    if assignment.kind() != "assignment"
        || assignment.child_by_field_name("right") != Some(value)
        || statement.kind() != "expression_statement"
        || !statement
            .parent()
            .is_some_and(|node| node.kind() == "module")
    {
        return None;
    }
    assignment
        .child_by_field_name("left")
        .filter(|node| node.kind() == "identifier")
}

fn local(file: &ParsedFile, object: Node, router: &PythonRouter) -> bool {
    router.identity.file == file.path
        && object.kind() == "identifier"
        && normalized(file.node_text(&object)) == router.identity.binding
        && router.identity.invocations.is_empty()
        && allocation_target(router.allocation.node)
            .is_some_and(|target| normalized(file.node_text(&target)) == router.identity.binding)
}

fn duplicate_child<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    args: &PythonArgs<'a>,
    read: Node<'a>,
    context: &SetupContext<'a>,
) -> Option<Receiver> {
    let nodes = args.nodes();
    let (&positional, keywords) = nodes.split_first()?;
    let name = normalized(file.node_text(&read));
    let same_name =
        |node: Node| node.kind() == "identifier" && normalized(file.node_text(&node)) == name;
    let root = file.tree.root_node();
    if positional == read
        || !same_name(positional)
        || !same_name(read)
        || python_scope(read) != root
        || !keywords.iter().all(|arg| {
            arg.kind() == "keyword_argument"
                && arg.child_by_field_name("name").is_some_and(|key| {
                    normalized(file.node_text(&key)) != "router"
                        || arg.child_by_field_name("value").is_some_and(same_name)
                })
        })
        || !bindings.certified_module_name(file, &name)
    {
        return None;
    }
    let assignment = bindings.reaching(file, root, &name, positional.start_byte())?;
    let allocation = ungroup(assignment.child_by_field_name("right")?);
    let constructor = allocation.child_by_field_name("function")?;
    matches!(
        bindings.capture_value(&file.path, constructor, context),
        PythonValue::Constructor(PythonKind::Blueprint)
    )
    .then(|| Receiver::Router {
        identity: RouterId {
            file: file.path.clone(),
            binding: name.into_owned(),
            construction_byte: allocation.start_byte(),
            invocations: vec![],
        },
        proof: None,
    })
}

#[derive(Default)]
pub(super) struct ModuleReplay {
    barrier: Option<usize>,
    cutoff: bool,
    unknown_tail: bool,
    rejection: Option<(Site, Option<RouterId>)>,
    constructor_failure: Option<(Site, Option<RouterId>)>,
    constructor_barred: bool,
}

impl ModuleReplay {
    pub(super) fn ended(&self) -> bool {
        self.cutoff || self.rejection.is_some() || self.constructor_failure.is_some()
    }

    pub(super) fn can_import(&self) -> bool {
        !self.ended() && self.barrier.is_none()
    }

    pub(super) fn import_failed(&mut self, at: usize, cutoff: bool) {
        self.barrier = Some(at);
        self.cutoff |= cutoff;
        self.unknown_tail |= cutoff;
    }

    fn barred_since(&self, byte: usize) -> bool {
        self.barrier.is_some_and(|at| at > byte)
    }
}

pub(super) struct Replay {
    pub(super) result: Snapshots,
    pub(super) evidence: Option<ReplayEvidence>,
    refused_into: RefusedWrites,
    reached: BTreeSet<RouterId>,
    budget: CopyBudget,
    copy_links: Vec<CopyLink>,
}

struct CopyBudget {
    copies: usize,
    visits: usize,
    bytes: usize,
    validation_bytes: usize,
}

impl Replay {
    pub(super) fn new(work_limit: usize, publication: bool) -> Self {
        Self {
            result: Snapshots::default(),
            evidence: publication.then(ReplayEvidence::default),
            refused_into: RefusedWrites::default(),
            reached: BTreeSet::new(),
            copy_links: Vec::new(),
            budget: CopyBudget {
                copies: work_limit.min(65_536),
                visits: 131_072,
                bytes: 8_388_608,
                validation_bytes: 8_388_608,
            },
        }
    }

    pub(super) fn into_snapshots(mut self) -> (Snapshots, Option<ReplayEvidence>) {
        let copy_links: Arc<[CopyLink]> = self.copy_links.into();
        for sequence in self.result.sequences.values_mut() {
            if sequence.slots.iter().any(|slot| slot.copy_link.is_some()) {
                sequence.copy_links = Arc::clone(&copy_links);
            }
        }
        (self.result, self.evidence)
    }

    pub(super) fn allocate<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        call: Node<'a>,
        state: &mut ModuleReplay,
    ) {
        if state.ended() {
            return;
        }
        let Some((target, callee)) =
            allocation_target(call).zip(call.child_by_field_name("function"))
        else {
            return;
        };
        let PythonValue::Constructor(kind @ (PythonKind::Blueprint | PythonKind::FastApiApp)) =
            bindings.value_at(&file.path, callee, &SetupContext::default())
        else {
            return;
        };
        let owner = RouterId {
            file: file.path.clone(),
            binding: normalized(file.node_text(&target)).into_owned(),
            construction_byte: call.start_byte(),
            invocations: vec![],
        };
        let escaped = bindings.router_allocation_mutated(file, call);
        let handoffs = (escaped
            && kind == PythonKind::FastApiApp
            && bindings.certified_module_name(file, &owner.binding))
        .then(|| bindings.fastapi_app_handoffs(file, call))
        .flatten();
        if let Some(evidence) = &mut self.evidence {
            evidence.observe_allocation(bindings, file, call, kind, &owner, escaped);
            if let Some(sites) = handoffs {
                evidence.handoffs.insert(owner.clone(), sites.clone());
            }
        }
        // A handoff-only app can receive copies. Ordinary registration proof still refuses it.
        if kind == PythonKind::FastApiApp && escaped && handoffs.is_none() {
            return;
        }
        let written = prefix(file, arguments(call).keyword(file, "prefix"));
        if kind == PythonKind::Blueprint
            && matches!(prefix_text(&written), Err(UnsupportedRegistration))
        {
            state.constructor_failure = Some((site(file, call), None));
            state.constructor_barred = state.barrier.is_some();
            return;
        }
        self.reached.insert(owner);
    }

    pub(super) fn finish(&mut self, state: ModuleReplay) {
        self.result.rejections.extend(
            state.rejection.or(state
                .constructor_failure
                .filter(|_| !state.constructor_barred)),
        );
    }

    pub(super) fn visit<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        origin: Node<'a>,
        ordinal: usize,
        completed: &BTreeSet<&str>,
        state: &mut ModuleReplay,
    ) {
        let result = &mut self.result;
        let context = SetupContext::default();
        let call = match origin.kind() {
            "decorator" => match origin.named_child(0) {
                Some(call) => call,
                None => return,
            },
            _ => origin,
        };
        let Some((object, method)) = call.child_by_field_name("function").and_then(attribute)
        else {
            return;
        };
        let capture = |read| bindings.capture_value(&file.path, read, &context);
        let value = capture(object);
        let parent = match &value {
            PythonValue::Router(router) if local(file, object, router) => Some(router),
            _ => None,
        };
        let failed = state.ended();
        if origin == call && normalized(file.node_text(&method)) == "include_router" {
            let handoff_parent = bindings
                .fastapi_handoff_parent(file, object, &value)
                .filter(|router| {
                    local(file, object, router) && self.reached.contains(&router.identity)
                });
            let parent = parent.or(handoff_parent.as_ref());
            let args = arguments(call);
            let read = args.get(file, "router", 0).written();
            let child_value = read.map_or(PythonValue::Unknown(MountChildUnproven), |read| {
                let value = capture(read);
                if matches!(&value, PythonValue::Router(router) if local(file, read, router)) {
                    return value;
                }
                bindings
                    .fastapi_imported_child(file, read, &context)
                    .filter(|router| {
                        router.identity.file != file.path
                            && allocation_target(router.allocation.node).is_some()
                    })
                    .map_or_else(
                        || match value {
                            PythonValue::Router(_) => PythonValue::Unknown(MountChildUnproven),
                            _ => value,
                        },
                        PythonValue::Router,
                    )
            });
            let child = match &child_value {
                PythonValue::Router(router) => Some(router.clone()),
                _ => None,
            };
            let ancestors: Vec<_> =
                std::iter::successors(call.parent(), |node| node.parent()).collect();
            let mut reasons = setup_reasons(&ancestors);
            let unguarded = reasons.is_empty();
            let prefix = prefix(file, args.keyword(file, "prefix"));
            let prefix_result = prefix_text(&prefix);
            let shape = options(bindings, file, call, &["router"], INCLUDE_KEYS);
            let attributed = bindings.fastapi_attribution(file, object, &context);
            if !matches!(&value, PythonValue::Router(_))
                && attributed.is_none()
                && !formal(file, object, &ancestors)
                && !bindings.router_hint(file, object, &context)
            {
                return;
            }
            let parent_receiver = handoff_parent.as_ref().map_or_else(
                || receiver(capture(object)),
                |router| receiver(PythonValue::Router(router.clone())),
            );
            if let Receiver::Unproven { reason } = &parent_receiver {
                reasons.push(("receiver", *reason));
            }
            if let Err(VariablePrefix) = prefix_result {
                reasons.push(("prefix", VariablePrefix));
            }
            match &child_value {
                PythonValue::Router(router)
                    if router.kind != PythonKind::Blueprint
                        || parent.is_some_and(|p| p.identity == router.identity) =>
                {
                    reasons.push(("registration", UnsupportedRegistration))
                }
                PythonValue::Router(router)
                    if router.identity.file != file.path
                        && (failed
                            || state.barrier.is_some()
                            || !completed.contains(router.identity.file.as_str())) =>
                {
                    reasons.push(("setup", SetupOrderUnproven))
                }
                _ if !shape => reasons.push(("registration", UnsupportedRegistration)),
                _ if child.is_none() => reasons.push(("child", MountChildUnproven)),
                PythonValue::Router(router)
                    if parent.is_none() && matches!(value, PythonValue::Router(_))
                        || state.unknown_tail
                        || state
                            .barred_since(parent.map_or(0, |p| p.identity.construction_byte))
                        || (router.identity.file == file.path
                            && state.barred_since(router.identity.construction_byte)) =>
                {
                    reasons.push(("setup", SetupOrderUnproven))
                }
                _ => (),
            }
            let index = result.mounts.len();
            let metadata = |key| {
                args.keyword(file, key)
                    .written()
                    .map(|node| file.node_text(&node).into())
            };
            // A duplicate argument can identify a child even when the call cannot copy it.
            let child_receiver = match child_value {
                PythonValue::Unknown(ReceiverUnproven) if !shape => read
                    .and_then(|read| duplicate_child(bindings, file, &args, read, &context))
                    .unwrap_or_else(|| receiver(child_value)),
                _ => receiver(child_value),
            };
            let mut mount = Mount {
                site: site(file, call),
                statement: call
                    .parent()
                    .map_or(call.start_byte(), |node| node.start_byte()),
                parent: parent_receiver,
                attributed,
                child: child_receiver,
                guard: guard_text(file, call, &ancestors),
                prefix: prefix.clone(),
                version: None,
                reasons,
                tags: metadata("tags"),
                dependencies: metadata("dependencies"),
            };
            // `router=` after an explicit positional child raises TypeError at the call
            // (DESIGN 12.8, F5): a proved native rejection of the local parent.
            if let (Some(parent), true, false) = (parent, unguarded, failed) {
                let nodes = args.nodes();
                let router_keyword = |node: &Node| {
                    node.kind() == "keyword_argument"
                        && node
                            .child_by_field_name("name")
                            .is_some_and(|key| normalized(file.node_text(&key)) == "router")
                };
                if let Some(positional) = nodes.first().filter(|first| {
                    !matches!(
                        first.kind(),
                        "keyword_argument" | "list_splat" | "dictionary_splat"
                    ) && nodes.iter().any(router_keyword)
                }) {
                    state.cutoff = true;
                    if state.barred_since(parent.identity.construction_byte)
                        || self.refused_into.blocks_rejection(
                            bindings,
                            file,
                            &parent.identity,
                            [Some(*positional), read],
                        )
                    {
                        let seq = result.sequences.entry(parent.identity.clone()).or_default();
                        seq.stop
                            .get_or_insert((mount.site.clone(), SetupOrderUnproven));
                    } else {
                        let app = (parent.kind == PythonKind::FastApiApp)
                            .then(|| parent.identity.clone());
                        state.rejection = Some((mount.site.clone(), app));
                    }
                }
            }
            if let (Some(parent), Some(child), true) =
                (parent, child.as_ref(), mount.reasons.is_empty())
            {
                if !failed {
                    let app =
                        (parent.kind == PythonKind::FastApiApp).then(|| parent.identity.clone());
                    match result.copy(
                        bindings,
                        parent,
                        child,
                        prefix_result,
                        &mut mount,
                        &self.refused_into,
                        &self.reached,
                        index,
                        &mut self.budget,
                        &mut self.copy_links,
                        self.evidence.as_mut(),
                    ) {
                        Ok(()) => (),
                        Err((reason, Some(site))) => {
                            state.rejection = Some((site, app));
                            if mount.version.is_some() {
                                mount.reasons.push(("registration", reason));
                            }
                        }
                        Err((ExpansionTruncated, None)) => {
                            let seq = result.sequences.entry(parent.identity.clone()).or_default();
                            seq.stop = Some((mount.site.clone(), ExpansionTruncated));
                            state.cutoff = true;
                            state.unknown_tail = true;
                            if let Some(evidence) = &mut self.evidence {
                                evidence.cutoff(mount.site.clone(), Some(parent.identity.clone()));
                            }
                        }
                        Err((reason, None)) => mount.reasons.push((
                            match reason {
                                SetupOrderUnproven => "setup",
                                VariablePrefix => "prefix",
                                _ => "registration",
                            },
                            reason,
                        )),
                    }
                } else if state.rejection.is_none() && parent.kind == PythonKind::FastApiApp {
                    if let Some((site, app)) = &mut state.constructor_failure {
                        if site.start_byte == child.identity.construction_byte
                            && parent.identity.construction_byte < site.start_byte
                        {
                            app.get_or_insert_with(|| parent.identity.clone());
                        }
                    }
                }
            }
            if let Some(evidence) = &mut self.evidence {
                let reachable = !failed && !state.ended();
                if reachable && shape && unguarded {
                    evidence.observe_source_include(bindings, file, object, &mount);
                }
                evidence.observe_mount(bindings, file, object, read, &mount, reachable);
            }
            if !failed && !mount.reasons.is_empty() {
                let module_write = schedule::executes_in_module(call);
                self.withhold_targets(
                    file,
                    mount
                        .attributed
                        .iter()
                        .filter(|id| id.file == file.path || module_write)
                        .cloned(),
                );
                if module_write {
                    self.withhold_write(bindings, file, object);
                }
            }
            self.result.mounts.push(mount);
        } else if let Some(fact) = fact(bindings, file, origin, ordinal, &context) {
            if let Some(evidence) = &mut self.evidence {
                evidence.trace(
                    bindings,
                    fact.attributed.as_ref(),
                    fact.constructor_hint.as_ref(),
                );
            }
            if let Some(parent) = parent.filter(|_| !failed) {
                result.stop_after_refused_write(&self.refused_into, &parent.identity, &fact.site);
                let seq = result.sequences.entry(parent.identity.clone()).or_default();
                if seq.stop.is_none() {
                    let reasons = fact.reasons.first().map(|&(_, reason)| reason);
                    let unscheduled = state.barred_since(parent.identity.construction_byte);
                    let leaf = fact.path.as_ref().and_then(|path| path.literal.as_deref());
                    let admitted = fact.family != "legacy"
                        && !unscheduled
                        && options(
                            bindings,
                            file,
                            call,
                            &["path", "endpoint", "name"],
                            family_keys(fact.family),
                        )
                        && matches!(
                            fact.callback.as_ref().map(|cb| &cb.status),
                            Some(CallbackStatus::Resolved { .. })
                        );
                    let path = router_prefix(bindings, parent, self.evidence.as_ref())
                        .ok()
                        .zip(leaf)
                        .map(|(prefix, leaf)| prefix + leaf);
                    if let Some(evidence) = &mut self.evidence {
                        if parent.kind == PythonKind::FastApiApp
                            && admitted
                            && reasons.is_none()
                            && path.as_ref().is_some_and(|path| !path.starts_with('/'))
                        {
                            evidence.unsupported.insert(fact.site.clone());
                        }
                    }
                    if let Some(path) =
                        path.filter(|p| admitted && reasons.is_none() && installed(p, parent.kind))
                    {
                        seq.slots.push(Slot {
                            origin: result.facts.len(),
                            path,
                            via: None,
                            copy_link: None,
                        });
                    } else {
                        let reason = if unscheduled {
                            SetupOrderUnproven
                        } else {
                            reasons.unwrap_or(UnsupportedRegistration)
                        };
                        seq.stop = Some((fact.site.clone(), reason));
                    }
                }
            }
            if parent.is_none() && !failed && schedule::executes_in_module(call) {
                self.withhold_write(bindings, file, object);
            }
            self.result.facts.push(fact);
        } else if !failed && schedule::executes_in_module(call) {
            if let Some(owner) = route_list_mutation(file, object, method) {
                self.observe_write(
                    bindings,
                    file,
                    owner,
                    call,
                    super::publication::Trigger::RouteListWrite,
                );
                self.withhold_write(bindings, file, owner);
            } else if let Some(evidence) = &mut self.evidence {
                evidence.observe_other_call(bindings, file, call, object, method);
            }
        }
    }
}

fn slots_of<'s>(sequences: &'s BTreeMap<RouterId, Sequence>, id: &RouterId) -> &'s [Slot] {
    sequences
        .get(id)
        .map_or(&[][..], |seq| seq.slots.as_slice())
}

impl Snapshots {
    fn copy<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        parent: &PythonRouter<'a>,
        child: &PythonRouter<'a>,
        include: Result<&str, Reason>,
        mount: &mut Mount,
        refused_into: &RefusedWrites,
        reached: &BTreeSet<RouterId>,
        index: usize,
        budget: &mut CopyBudget,
        copy_links: &mut Vec<CopyLink>,
        evidence: Option<&mut ReplayEvidence>,
    ) -> Result<(), (Reason, Option<Site>)> {
        let parent_prefix = router_prefix(bindings, parent, evidence.as_deref())
            .map_err(|reason| (reason, None))?;
        router_prefix(bindings, child, evidence.as_deref()).map_err(|reason| (reason, None))?;
        if !reached.contains(&child.identity) {
            return Err((SetupOrderUnproven, None));
        }
        let prefix = include.map_err(|reason| (reason, Some(mount.site.clone())))?;
        self.stop_after_refused_write(refused_into, &parent.identity, &mount.site);
        let child_seq = self.sequences.get(&child.identity);
        let slots = child_seq.map_or(&[][..], |seq| seq.slots.as_slice());
        // A refused earlier mount into the child may have installed routes the sequence lacks.
        let refused_into_child = refused_into.contains(&child.identity);
        let stop = child_seq
            .and_then(|seq| seq.stop.as_ref().map(|(_, reason)| *reason))
            .or(refused_into_child.then_some(SetupOrderUnproven));
        let len = slots.len();
        mount.version = Some(Version { len, stop });
        if stop.is_some()
            || self
                .sequences
                .get(&parent.identity)
                .is_some_and(|seq| seq.stop.is_some())
        {
            return Err((SetupOrderUnproven, None));
        }
        if prefix.is_empty() {
            budget.visit(len, 0)?;
            if slots.iter().any(|slot| slot.path.is_empty()) {
                return Err((UnsupportedRegistration, Some(mount.site.clone())));
            }
        }
        // Validate every composed path before pushing any copy (DESIGN 12.8): a failure pushes
        // none and stops the parent's sequence at this include.
        let (mut room, mut bytes) = (budget.copies, budget.bytes);
        let mut validated = 0;
        for child_slot in slots_of(&self.sequences, &child.identity) {
            let size = parent_prefix.len() + prefix.len() + child_slot.path.len();
            budget.visit(1, 0)?;
            if room == 0 || size > bytes {
                break;
            }
            room -= 1;
            bytes -= size;
            budget.visit(0, size)?;
            validated += 1;
            let path = format!("{parent_prefix}{prefix}{}", child_slot.path);
            if !installed(&path, parent.kind) {
                if parent.kind == PythonKind::FastApiApp && !path.starts_with('/') {
                    if let Some(evidence) = evidence {
                        evidence
                            .unsupported
                            .insert(self.facts[child_slot.origin].site.clone());
                    }
                }
                self.sequences
                    .entry(parent.identity.clone())
                    .or_default()
                    .stop
                    .get_or_insert((mount.site.clone(), UnsupportedRegistration));
                return Err((UnsupportedRegistration, None));
            }
        }
        for ordinal in 0..validated {
            let child_slot = &self.sequences[&child.identity].slots[ordinal];
            let size = parent_prefix.len() + prefix.len() + child_slot.path.len();
            let slot = Slot {
                origin: child_slot.origin,
                path: format!("{parent_prefix}{prefix}{}", child_slot.path),
                via: Some((index, ordinal)),
                copy_link: Some(copy_links.len()),
            };
            copy_links.push(CopyLink {
                site: mount.site.clone(),
                ordinal,
                child_link: child_slot.copy_link,
            });
            self.sequences
                .entry(parent.identity.clone())
                .or_default()
                .slots
                .push(slot);
            budget.copies -= 1;
            budget.bytes -= size;
        }
        if validated != 0 || len == 0 {
            if let Some(evidence) = evidence {
                evidence.include_lifespans(&parent.identity, &child.identity);
            }
        }
        if validated == len {
            Ok(())
        } else {
            Err((ExpansionTruncated, None))
        }
    }
}

impl CopyBudget {
    fn visit(&mut self, count: usize, bytes: usize) -> Result<(), (Reason, Option<Site>)> {
        let Some(remaining) = self.visits.checked_sub(count) else {
            return Err((ExpansionTruncated, None));
        };
        self.visits = remaining;
        self.validation_bytes = self
            .validation_bytes
            .checked_sub(bytes)
            .ok_or((ExpansionTruncated, None))?;
        Ok(())
    }
}
