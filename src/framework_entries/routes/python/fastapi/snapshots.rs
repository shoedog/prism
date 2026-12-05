//! Private replay of native API installations in a single module body.
use super::*;
use crate::framework_entries::routes::{
    receivers::{python_scope, PythonRouter},
    MountPrefix,
    Reason::*,
};
use std::collections::{BTreeMap, BTreeSet};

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
    pub stop: Option<(Site, Reason)>,
}

pub(crate) struct Slot {
    pub origin: usize,
    pub path: String,
    // (source mount index, child slot index). The mount carries the child allocation.
    pub via: Option<(usize, usize)>,
}

fn prefix(file: &ParsedFile, arg: PythonArg<'_>) -> MountPrefix {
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

fn prefix_text(prefix: &MountPrefix) -> Result<&str, Reason> {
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
fn family_keys(family: &str) -> (&'static [&'static str], &'static [&'static str]) {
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

const ROUTER_KEYS: (&[&str], &[&str]) = (
    &["prefix", "tags"],
    &["responses", "include_in_schema", "dependencies"],
);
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

/// A non-installing keyword's value: native asserts each response is a dict, and
/// `FastAPI.setup` asserts a truthy title and version.
fn ignorable_value<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    key: &str,
    value: Node<'a>,
) -> bool {
    match key {
        "title" | "version" => {
            matches!(value.kind(), "string" | "concatenated_string")
                && literal_string(file, value).is_some_and(|text| !text.is_empty())
        }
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

fn options<'a>(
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
                    "docs_url" | "redoc_url" | "openapi_url" => value.kind() == "none",
                    "name" | "operation_id" => {
                        value.kind() == "none" || literal_string(file, value).is_some()
                    }
                    _ => true,
                }
            })
}

fn allocation_target(call: Node<'_>) -> Option<Node<'_>> {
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

fn constructor_prefix<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    node: Node<'a>,
    kind: PythonKind,
) -> Result<String, Reason> {
    if kind == PythonKind::FastApiApp {
        let keys = (
            &["docs_url", "redoc_url", "openapi_url"][..],
            &["responses", "include_in_schema", "title", "version"][..],
        );
        return options(bindings, file, node, &[], keys)
            .then(String::new)
            .ok_or(UnsupportedRegistration);
    }
    if !options(bindings, file, node, &[], ROUTER_KEYS) {
        return Err(UnsupportedRegistration);
    }
    let prefix = prefix(file, arguments(node).keyword(file, "prefix"));
    prefix_text(&prefix).map(str::to_owned)
}

fn router_prefix<'a>(
    bindings: &PythonBindings<'a>,
    router: &PythonRouter<'a>,
) -> Result<String, Reason> {
    let PythonMember { file, node } = router.allocation;
    constructor_prefix(bindings, file, node, router.kind)
}

fn rejected_constructor<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    context: &SetupContext<'a>,
) -> Option<Site> {
    // The constructor raises on a bad literal prefix whatever its other arguments are, so the
    // check is independent of the inert lists (DESIGN 12.8): any other argument that raises
    // ends the module's replay at the same statement.
    bindings.nodes(&file.path).iter().copied().find_map(|call| {
        if call.kind() != "call" || allocation_target(call).is_none() {
            return None;
        }
        let written = prefix(file, arguments(call).keyword(file, "prefix"));
        let callee = call.child_by_field_name("function")?;
        (matches!(prefix_text(&written), Err(UnsupportedRegistration))
            && matches!(
                bindings.capture_value(&file.path, callee, context),
                PythonValue::Constructor(PythonKind::Blueprint)
            ))
        .then(|| site(file, call))
    })
}

/// The first segment of every in-repo module path: each directory, and each `X.py` stem.
fn module_witnesses<'a>(bindings: &PythonBindings<'a>) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    for path in bindings.files.keys() {
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                found.insert(part);
            } else if let Some(stem) = part.strip_suffix(".py") {
                found.insert(stem);
            }
        }
    }
    found
}

/// Start bytes of the imports that can run repository code (DESIGN 12.8, F1): an import counted
/// at module run time is no barrier only when it is absolute and no repository file or
/// directory has the first segment of any module it names.
fn barrier_imports(
    bindings: &PythonBindings<'_>,
    file: &ParsedFile,
    witnesses: &BTreeSet<&str>,
) -> Vec<usize> {
    let external = |name: Node| {
        let text = file.node_text(&name);
        let root = text.split('.').next().unwrap_or_default().trim();
        root.is_ascii() && !root.is_empty() && !witnesses.contains(root)
    };
    let counted = |node: &Node| {
        !std::iter::successors(node.parent(), |parent| parent.parent())
            .any(|parent| matches!(parent.kind(), "function_definition" | "lambda"))
    };
    let transparent = |node: &Node| match node.kind() {
        "import_from_statement" => node
            .child_by_field_name("module_name")
            .is_some_and(external),
        _ => {
            let names: Vec<_> = children(*node)
                .into_iter()
                .map(|name| match name.kind() {
                    "aliased_import" => name.child_by_field_name("name").unwrap_or(name),
                    _ => name,
                })
                .collect();
            !names.is_empty() && names.into_iter().all(external)
        }
    };
    bindings
        .nodes(&file.path)
        .iter()
        .filter(|node| {
            matches!(node.kind(), "import_statement" | "import_from_statement")
                && counted(node)
                && !transparent(node)
        })
        .map(Node::start_byte)
        .collect()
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

fn installed(path: &str, kind: PythonKind) -> bool {
    compiles(path) && (kind != PythonKind::FastApiApp || path.starts_with('/'))
}

pub(crate) fn collect(bindings: &PythonBindings<'_>, work_limit: usize) -> Snapshots {
    let mut result = Snapshots::default();
    let (mut copies, mut visits, mut bytes) = (work_limit.min(65_536), 131_072, 8_388_608);
    let context = SetupContext::default();
    // Receivers of refused mounts so far, by identity (DESIGN 12.8, F4).
    let mut refused_into = BTreeSet::new();
    let witnesses = module_witnesses(bindings);
    for file in bindings.files.values().copied() {
        let barriers = barrier_imports(bindings, file, &witnesses);
        let barrier_between =
            |from: usize, to: usize| barriers.iter().any(|&at| at > from && at < to);
        let mut constructor_failure =
            rejected_constructor(bindings, file, &context).map(|site| (site, None));
        // A barrier import before the constructor means the raise is not proven reached: the
        // tail is withheld, but no rejection is claimed.
        let constructor_barred =
            constructor_failure
                .as_ref()
                .is_some_and(|(site, _): &(Site, Option<RouterId>)| {
                    barriers.iter().any(|&at| at < site.start_byte)
                });
        let mut rejection = None;
        // A duplicate `router` argument raises natively, barrier or not: the replay ends there.
        let mut aborted = false;
        for (origin, ordinal) in sites(bindings, file) {
            let call = match origin.kind() {
                "decorator" => match origin.named_child(0) {
                    Some(call) => call,
                    None => continue,
                },
                _ => origin,
            };
            let Some((object, method)) = call.child_by_field_name("function").and_then(attribute)
            else {
                continue;
            };
            let capture = |read| bindings.capture_value(&file.path, read, &context);
            let value = capture(object);
            let parent = match &value {
                PythonValue::Router(router) if local(file, object, router) => Some(router),
                _ => None,
            };
            let constructor_failed = constructor_failure
                .as_ref()
                .is_some_and(|(site, _)| site.start_byte < origin.start_byte());
            let failed = rejection.is_some() || constructor_failed || aborted;
            if origin == call && normalized(file.node_text(&method)) == "include_router" {
                let args = arguments(call);
                let read = args.get(file, "router", 0).written();
                let child_value = read
                    .map(&capture)
                    .unwrap_or(PythonValue::Unknown(MountChildUnproven));
                let child = match (&child_value, read) {
                    (PythonValue::Router(router), Some(read)) if local(file, read, router) => {
                        Some(router.clone())
                    }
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
                {
                    continue;
                }
                let parent_receiver = receiver(capture(object));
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
                    PythonValue::Router(router) if router.identity.file != file.path => {
                        reasons.push(("setup", SetupOrderUnproven))
                    }
                    _ if !shape => reasons.push(("registration", UnsupportedRegistration)),
                    _ if child.is_none() => reasons.push(("child", MountChildUnproven)),
                    PythonValue::Router(router)
                        if barrier_between(
                            parent.map_or(0, |p| p.identity.construction_byte),
                            origin.start_byte(),
                        ) || barrier_between(
                            router.identity.construction_byte,
                            origin.start_byte(),
                        ) =>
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
                    statement: call.parent().unwrap().start_byte(),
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
                    if nodes.first().is_some_and(|first| {
                        !matches!(
                            first.kind(),
                            "keyword_argument" | "list_splat" | "dictionary_splat"
                        )
                    }) && nodes.iter().any(router_keyword)
                    {
                        aborted = true;
                        if barrier_between(parent.identity.construction_byte, origin.start_byte()) {
                            let seq = result.sequences.entry(parent.identity.clone()).or_default();
                            seq.stop
                                .get_or_insert((mount.site.clone(), SetupOrderUnproven));
                        } else {
                            let app = (parent.kind == PythonKind::FastApiApp)
                                .then(|| parent.identity.clone());
                            rejection = Some((mount.site.clone(), app));
                        }
                    }
                }
                if let (Some(parent), Some(child), true) =
                    (parent, child.as_ref(), mount.reasons.is_empty())
                {
                    if !failed {
                        let app = (parent.kind == PythonKind::FastApiApp)
                            .then(|| parent.identity.clone());
                        match result.copy(
                            bindings,
                            parent,
                            child,
                            prefix_result,
                            &mut mount,
                            &refused_into,
                            index,
                            &mut copies,
                            &mut visits,
                            &mut bytes,
                        ) {
                            Ok(()) => (),
                            Err((reason, Some(site))) => {
                                rejection = Some((site, app));
                                if mount.version.is_some() {
                                    mount.reasons.push(("registration", reason));
                                }
                            }
                            Err((ExpansionTruncated, None)) => {
                                let seq =
                                    result.sequences.entry(parent.identity.clone()).or_default();
                                seq.stop = Some((mount.site.clone(), ExpansionTruncated));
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
                    } else if rejection.is_none() && parent.kind == PythonKind::FastApiApp {
                        if let Some((site, app)) = &mut constructor_failure {
                            if site.start_byte == child.identity.construction_byte
                                && parent.identity.construction_byte < site.start_byte
                            {
                                app.get_or_insert_with(|| parent.identity.clone());
                            }
                        }
                    }
                }
                if !mount.reasons.is_empty() {
                    refused_into.extend(mount.attributed.clone());
                    if let Receiver::Router { identity, .. } = &mount.parent {
                        refused_into.insert(identity.clone());
                    }
                }
                result.mounts.push(mount);
            } else if let Some(fact) = fact(bindings, file, origin, ordinal, &context) {
                if let Some(parent) = parent.filter(|_| !failed) {
                    let seq = result.sequences.entry(parent.identity.clone()).or_default();
                    if seq.stop.is_none() {
                        let reasons = fact.reasons.first().map(|&(_, reason)| reason);
                        let unscheduled =
                            barrier_between(parent.identity.construction_byte, origin.start_byte());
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
                        let path = router_prefix(bindings, parent)
                            .ok()
                            .zip(leaf)
                            .map(|(prefix, leaf)| prefix + leaf);
                        if let Some(path) = path
                            .filter(|p| admitted && reasons.is_none() && installed(p, parent.kind))
                        {
                            seq.slots.push(Slot {
                                origin: result.facts.len(),
                                path,
                                via: None,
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
                result.facts.push(fact);
            }
        }
        result
            .rejections
            .extend(rejection.or(constructor_failure.filter(|_| !constructor_barred)));
    }
    result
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
        refused_into: &BTreeSet<RouterId>,
        index: usize,
        copies: &mut usize,
        visits: &mut usize,
        bytes: &mut usize,
    ) -> Result<(), (Reason, Option<Site>)> {
        let parent_prefix = router_prefix(bindings, parent).map_err(|reason| (reason, None))?;
        router_prefix(bindings, child).map_err(|reason| (reason, None))?;
        let prefix = include.map_err(|reason| (reason, Some(mount.site.clone())))?;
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
            *visits = visits.checked_sub(len).ok_or((ExpansionTruncated, None))?;
            if slots.iter().any(|slot| slot.path.is_empty()) {
                return Err((UnsupportedRegistration, Some(mount.site.clone())));
            }
        }
        // Validate every composed path before pushing any copy (DESIGN 12.8): a failure pushes
        // none and stops the parent's sequence at this include.
        let (mut room, mut budget) = (*copies, *bytes);
        for child_slot in slots_of(&self.sequences, &child.identity) {
            let size = parent_prefix.len() + prefix.len() + child_slot.path.len();
            if room == 0 || size > budget {
                break;
            }
            room -= 1;
            budget -= size;
            if !installed(
                &format!("{parent_prefix}{prefix}{}", child_slot.path),
                parent.kind,
            ) {
                self.sequences
                    .entry(parent.identity.clone())
                    .or_default()
                    .stop
                    .get_or_insert((mount.site.clone(), UnsupportedRegistration));
                return Err((UnsupportedRegistration, None));
            }
        }
        for ordinal in 0..len {
            let child_slot = &self.sequences[&child.identity].slots[ordinal];
            let size = parent_prefix.len() + prefix.len() + child_slot.path.len();
            if *copies == 0 || size > *bytes {
                return Err((ExpansionTruncated, None));
            }
            let slot = Slot {
                origin: child_slot.origin,
                path: format!("{parent_prefix}{prefix}{}", child_slot.path),
                via: Some((index, ordinal)),
            };
            self.sequences
                .entry(parent.identity.clone())
                .or_default()
                .slots
                .push(slot);
            *copies -= 1;
            *bytes -= size;
        }
        Ok(())
    }
}
