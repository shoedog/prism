//! FastAPI registration source facts: one per call on an attributable receiver (private).
use super::{
    arguments, attribute, children, flask::receiver, literal_methods, literal_string, normalized,
    site, ungroup, PythonArg, PythonArgs,
};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{
    handler::{has_opaque_decorator, python_callback, python_decorated_callback, PythonUse},
    receivers::{PythonBindings, PythonKind, PythonMember, PythonValue, SetupContext},
    Callback, CallbackStatus, DeclaredPath, MethodSet, Protocol, Reason, Receiver, RouterId, Site,
};
use tree_sitter::Node;

mod constructor;
mod lifespan;
pub(in crate::framework_entries::routes) mod publication;
mod schedule;
pub(in crate::framework_entries::routes) mod site_ruling;
pub(in crate::framework_entries::routes) mod snapshots;

pub(crate) struct FastApiFact {
    pub site: Site,
    pub position: (String, usize, usize),
    pub receiver: Receiver,
    pub attributed: Option<RouterId>,
    pub kind: Option<PythonKind>,
    pub family: &'static str,
    pub protocol: Protocol,
    constructor_hint: Option<Site>,
    pub path: Option<DeclaredPath>,
    pub methods: Option<MethodSet>,
    pub methods_text: Option<String>,
    pub default_methods: Option<MethodSet>,
    pub callback: Option<Callback>,
    pub setup_guard: Option<String>,
    pub reasons: Vec<(&'static str, Reason)>,
}

fn registration(name: &str, decorated: bool) -> Option<&'static str> {
    let verb = "get put post delete options head patch trace".split(' ');
    Some(match (decorated, name) {
        (true, _) if verb.clone().any(|v| v == name) => "verb",
        (true, "api_route") => "api_route",
        (true, "websocket") => "websocket",
        (true, "route") | (false, "add_route" | "add_websocket_route") => "legacy",
        (false, "add_api_route") => "add_api_route",
        (false, "add_api_websocket_route") => "add_api_websocket_route",
        _ => return None,
    })
}

struct BoundArgs<'a> {
    path: PythonArg<'a>,
    endpoint: PythonArg<'a>,
    methods: PythonArg<'a>,
    operation_id: PythonArg<'a>,
    malformed: bool,
}

fn bind_arguments<'a>(file: &ParsedFile, args: &PythonArgs<'a>, form: &str) -> BoundArgs<'a> {
    let slots: &[&str] = match form {
        "verb" | "api_route" => &["path"],
        "add_api_route" => &["path", "endpoint"],
        "websocket" => &["path", "name"],
        "add_api_websocket_route" => &["path", "endpoint", "name"],
        _ => &[],
    };
    let skipped = ["keyword_argument", "dictionary_splat", "list_splat"];
    let nodes = args.nodes();
    let positional = nodes
        .iter()
        .filter(|n| !skipped.contains(&n.kind()))
        .count();
    let bind = |name, at| match args.keyword(file, name) {
        PythonArg::Written(_) if positional > at => PythonArg::Absent,
        _ if slots.len() > at && (at == 0 || form.starts_with("add_api")) => {
            args.get(file, name, at)
        }
        _ => PythonArg::Absent,
    };
    let (path, endpoint) = (bind("path", 0), bind("endpoint", 1));
    let methods = args.keyword(file, "methods");
    BoundArgs {
        malformed: !args.accepts(file, slots, true)
            || matches!(path, PythonArg::Absent)
            || (form.starts_with("add_api") && matches!(endpoint, PythonArg::Absent))
            || (form == "verb" && matches!(methods, PythonArg::Written(_))),
        path,
        endpoint,
        methods,
        operation_id: args.keyword(file, "operation_id"),
    }
}

fn methods(
    file: &ParsedFile,
    form: &str,
    verb: &str,
    slot: PythonArg<'_>,
) -> (Option<MethodSet>, Option<MethodSet>, Option<Reason>) {
    if form == "verb" {
        return (Some(MethodSet::known([verb.to_uppercase()])), None, None);
    }
    let slot = slot.none_as_absent();
    let (PythonArg::Written(node) | PythonArg::Unknown(node)) = slot else {
        let default = form
            .ends_with("api_route")
            .then(|| MethodSet::known(["GET"]));
        return (None, default, None);
    };
    if !form.ends_with("api_route") {
        return (None, None, None);
    }
    let literal =
        matches!(slot, PythonArg::Written(_)) && matches!(ungroup(node).kind(), "list" | "tuple");
    let set = if literal {
        literal_methods(file, node)
    } else {
        MethodSet::unknown(file.node_text(&node))
    };
    let reason = matches!(set, MethodSet::Unknown { .. }).then_some(Reason::NonLiteralMethods);
    (Some(set), None, reason)
}

fn registration_call<'a>(
    file: &ParsedFile,
    call: Node<'a>,
    decorated: bool,
) -> Option<(Node<'a>, &'static str, String)> {
    let (object, name) = attribute(call.child_by_field_name("function")?)?;
    let name = normalized(file.node_text(&name)).into_owned();
    Some((object, registration(&name, decorated)?, name))
}

fn transparent_decorator<'a>(bindings: &PythonBindings<'a>, use_site: PythonUse<'a, '_>) -> bool {
    let (file, node, context) = (use_site.file, use_site.node, use_site.context);
    node.named_child(0).is_some_and(|call| {
        registration_call(file, call, true).is_some_and(|(object, form, _)| {
            form != "legacy"
                && !bind_arguments(file, &arguments(call), form).malformed
                && matches!(
                    bindings.capture_value(&file.path, object, context),
                    PythonValue::Router(_)
                )
        })
    })
}

#[allow(dead_code)] // Read by the private FastAPI tests until a public consumer lands.
pub(in crate::framework_entries::routes) fn fastapi_facts<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
) -> Vec<FastApiFact> {
    let context = SetupContext::default();
    sites(bindings, file)
        .filter_map(|(origin, ordinal)| fact(bindings, file, origin, ordinal, &context))
        .collect()
}

fn sites<'a>(
    bindings: &'a PythonBindings<'a>,
    file: &ParsedFile,
) -> impl Iterator<Item = (Node<'a>, usize)> + 'a {
    bindings
        .nodes(&file.path)
        .iter()
        .flat_map(|&node| match node.kind() {
            "decorated_definition" => children(node)
                .into_iter()
                .filter(|n| n.kind() == "decorator")
                .rev()
                .zip(0..)
                .collect(),
            "call"
                if node
                    .parent()
                    .is_some_and(|p| p.kind() == "expression_statement") =>
            {
                vec![(node, 0)]
            }
            _ => vec![],
        })
}

fn formal(file: &ParsedFile, object: Node, ancestors: &[Node]) -> bool {
    let is = |id: Node| id.kind() == "identifier" && file.node_text(&id) == file.node_text(&object);
    (ancestors
        .iter()
        .filter(|n| n.kind() == "function_definition"))
    .filter_map(|f| f.child_by_field_name("parameters"))
    .flat_map(children)
    .any(|p| {
        is(p)
            || p.child_by_field_name("name")
                .or(p.named_child(0))
                .is_some_and(is)
    })
}

/// Conditions holding at the site, outermost first: an elif its own, an else the negated `if`.
fn guard_text(file: &ParsedFile, origin: Node, ancestors: &[Node]) -> Option<String> {
    let cond = |n: &Node| {
        Some(
            file.node_text(&n.child_by_field_name("condition")?)
                .to_owned(),
        )
    };
    let mut found = vec![];
    for (child, parent) in std::iter::once(&origin).chain(ancestors).zip(ancestors) {
        match (parent.kind(), child.kind()) {
            ("if_statement", "elif_clause") => {}
            ("if_statement", "else_clause") => {
                found.extend(cond(parent).map(|c| format!("not ({c})")))
            }
            ("if_statement" | "elif_clause", _) => found.extend(cond(parent)),
            _ => {}
        }
    }
    found.reverse();
    if found.len() > 1 {
        for c in &mut found {
            *c = format!("({c})");
        }
    }
    (!found.is_empty()).then(|| found.join(" and "))
}

/// A non-relative `fastapi` import anywhere in the file, with no in-repo `fastapi` module.
fn imports_fastapi(bindings: &PythonBindings, file: &ParsedFile) -> bool {
    let root = |n: Node| file.node_text(&n).split(['.', ' ']).next() == Some("fastapi");
    let mut stack = vec![file.tree.root_node()];
    let hit =
        std::iter::from_fn(|| stack.pop().inspect(|n| stack.extend(children(*n)))).any(|n| match n
            .kind()
        {
            "import_statement" => children(n).into_iter().any(root),
            "import_from_statement" => n.child_by_field_name("module_name").is_some_and(root),
            _ => false,
        });
    hit && bindings.native_module(file, "fastapi")
}

fn setup_reasons(ancestors: &[Node]) -> Vec<(&'static str, Reason)> {
    let mut reasons = vec![];
    let has = |kinds: &str| {
        ancestors
            .iter()
            .any(|n| kinds.split(' ').any(|k| k == n.kind()))
    };
    if has("for_statement while_statement") {
        reasons.push(("registration", Reason::RuntimeGeneratedRegistration));
    }
    if has("function_definition lambda class_definition") {
        reasons.push(("setup", Reason::SetupActivationUnproven));
    } else if has("if_statement try_statement with_statement match_statement") {
        reasons.push(("setup", Reason::SetupGuardUnproven));
    }
    reasons
}

fn fact<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    origin: Node<'a>,
    ordinal: usize,
    context: &SetupContext<'a>,
) -> Option<FastApiFact> {
    let decorated = origin.kind() == "decorator";
    let call = origin
        .named_child(0)
        .filter(|_| decorated)
        .unwrap_or(origin);
    let (object, form, method) = registration_call(file, call, decorated)?;
    let statement = origin.parent()?;
    let def = statement.child_by_field_name("definition");
    if decorated && def.is_none_or(|def| def.kind() != "function_definition") {
        return None;
    }
    let value = bindings.capture_value(&file.path, object, context);
    let kind = match &value {
        PythonValue::Router(router) => Some(router.kind),
        _ => None,
    };
    let generator = |file: &ParsedFile, call| {
        let key = arguments(call).keyword(file, "generate_unique_id_function");
        !matches!(key.none_as_absent(), PythonArg::Absent)
    };
    let ctor_generator =
        matches!(&value, PythonValue::Router(r) if generator(r.allocation.file, r.allocation.node));
    let mut receiver = receiver(value);
    let mut attributed = None;
    let mut constructor_hint = None;
    let ancestors: Vec<_> = std::iter::successors(origin.parent(), |node| node.parent()).collect();
    if let Receiver::Unproven { reason } = &mut receiver {
        if form == "legacy" {
            return None;
        }
        if *reason == Reason::ImportedUnproven
            && bindings.terminal_router_reexport(file, object, context)
        {
            *reason = Reason::TerminalReexport;
        }
        attributed = bindings.fastapi_attribution(file, object, context);
        if attributed.is_none()
            && *reason != Reason::TerminalReexport
            && !(formal(file, object, &ancestors) && imports_fastapi(bindings, file))
        {
            constructor_hint = Some(site(
                file,
                bindings.router_hint_node(file, object, context)?,
            ));
        }
    }
    let mut reasons = setup_reasons(&ancestors);
    let bound = bind_arguments(file, &arguments(call), form);
    let written = |arg| match arg {
        PythonArg::Written(node) | PythonArg::Unknown(node) => Some(node),
        PythonArg::Absent => None,
    };
    bindings.note_candidate(file, object, context);
    if let Some(endpoint) = written(bound.endpoint) {
        bindings.note_candidate(file, endpoint, context);
    }
    let path = written(bound.path).map(|node| DeclaredPath {
        raw: file.node_text(&node).into(),
        literal: literal_string(file, node).filter(|_| matches!(bound.path, PythonArg::Written(_))),
    });
    if path.as_ref().is_some_and(|path| path.literal.is_none()) {
        reasons.push(("path", Reason::NonLiteralPath));
    }
    let (methods, default_methods, reason) = if bound.malformed {
        reasons.push(("registration", Reason::UnsupportedRegistration));
        (None, None, None)
    } else {
        methods(file, form, &method, bound.methods)
    };
    reasons.extend(reason.map(|reason| ("methods", reason)));
    // Known-empty methods leave default operation-id generation nothing to derive from.
    let no_id = written(bound.operation_id.none_as_absent())
        .is_none_or(|node| literal_string(file, node).is_some_and(|id| id.is_empty()))
        && !(ctor_generator || generator(file, call));
    if no_id && matches!(&methods, Some(MethodSet::Known { known }) if known.is_empty()) {
        reasons.push(("registration", Reason::UnsupportedRegistration));
    }
    let mut callback = match (def, written(bound.endpoint)) {
        (Some(def), _) => Some(python_decorated_callback(file, def, origin)),
        (None, Some(node)) => Some(python_callback(
            bindings,
            PythonUse {
                file,
                node,
                context,
            },
            0,
            |decorator| transparent_decorator(bindings, decorator),
        )),
        (None, None) => None,
    };
    let refusal = match &receiver {
        Receiver::Unproven { reason } => Some(*reason),
        _ => def
            .filter(|&node| {
                has_opaque_decorator(PythonMember { file, node }, Some(origin), context, |d| {
                    transparent_decorator(bindings, d)
                })
            })
            .map(|_| Reason::InnerDecorator),
    };
    if let (Some(callback), Some(reason)) = (&mut callback, refusal) {
        let name = def.and_then(|def| def.child_by_field_name("name"));
        let text = name
            .or(written(bound.endpoint))
            .map(|n| file.node_text(&n).to_owned());
        let text = text.unwrap_or_default();
        callback.status = CallbackStatus::Unresolved { text, reason };
    }
    Some(FastApiFact {
        site: site(file, origin),
        position: (file.path.clone(), statement.start_byte(), ordinal),
        receiver,
        attributed,
        kind,
        family: form,
        protocol: if method.contains("websocket") {
            Protocol::Websocket
        } else {
            Protocol::Http
        },
        constructor_hint,
        path,
        methods,
        methods_text: written(bound.methods)
            .filter(|_| !bound.malformed)
            .map(|node| file.node_text(&node).into()),
        default_methods,
        callback,
        setup_guard: guard_text(file, origin, &ancestors),
        reasons,
    })
}
