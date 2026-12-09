use super::*;
use crate::framework_entries::routes::{
    python::{
        fastapi::publication::evidence::{route_list_mutation, write_owner},
        site,
    },
    Reason, Site,
};
use crate::navigation::code_context::classify_file;

#[derive(Default)]
pub(super) struct AppHandoffs<'a> {
    pub(super) blocked: BTreeSet<Allocation<'a>>,
    sites: BTreeMap<Allocation<'a>, BTreeSet<Site>>,
}

impl<'a> AppHandoffs<'a> {
    pub(super) fn observe_target(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        target: Node<'a>,
    ) {
        let subject = if target.kind() == "subscript" {
            target.child_by_field_name("value")
        } else {
            Some(target)
        };
        if let Some((owner, _)) = subject.and_then(|node| write_owner(file, node, true)) {
            self.blocked.extend(app_allocations(bindings, file, owner));
        }
    }

    pub(super) fn observe_call(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        object: Node<'a>,
        method: Node<'_>,
    ) {
        if let Some(owner) = route_list_mutation(file, object, method) {
            self.blocked.extend(app_allocations(bindings, file, owner));
        }
    }

    /// Record an attributable handoff. A candidate read without a binding proof
    /// still refuses the receiver and cannot qualify it for mount-specific proof.
    pub(super) fn observe_use(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        expression: Node<'a>,
        call: Option<Node<'a>>,
        router: &PythonRouter<'a>,
    ) -> bool {
        let owner = allocation(router);
        let unique = matches!(
            bindings.value_at(&file.path, expression, &SetupContext::default()),
            PythonValue::Router(ref reached) if allocation(reached) == owner
        ) && bindings.single_app_read(file, expression, 24);
        if !unique {
            self.blocked.insert(owner);
            return false;
        }
        if classify_file(&file.path).is_test
            || call.is_some_and(|call| {
                direct_app_slot(file, call, expression)
                    && call
                        .child_by_field_name("function")
                        .is_some_and(|callee| bindings.fastapi_app_terminal(file, callee))
            })
        {
            return true;
        }
        self.sites
            .entry(owner)
            .or_default()
            .insert(site(file, expression));
        false
    }
}

fn app_allocations<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    owner: Node<'a>,
) -> impl Iterator<Item = Allocation<'a>> {
    possible_values(bindings, file, owner)
        .into_iter()
        .filter_map(|value| match value {
            PythonValue::Router(router) if router.kind == PythonKind::FastApiApp => {
                Some(allocation(&router))
            }
            _ => None,
        })
}

fn direct_app_slot(file: &ParsedFile, call: Node<'_>, expression: Node<'_>) -> bool {
    let args = arguments(call);
    if args.unpacked()
        || call
            .child_by_field_name("arguments")
            .is_none_or(|node| node.kind() != "argument_list" || node.has_error())
    {
        return false;
    }
    let mut names = BTreeSet::new();
    let mut first = None;
    let mut keyword = None;
    for arg in args.nodes() {
        if arg.kind() == "keyword_argument" {
            let Some(name) = arg.child_by_field_name("name") else {
                return false;
            };
            let name = normalized(file.node_text(&name));
            if name == "app" {
                keyword = arg.child_by_field_name("value");
            }
            if !names.insert(name) {
                return false;
            }
        } else if names.is_empty() {
            first.get_or_insert(arg);
        } else {
            return false;
        }
    }
    match (first, keyword) {
        (Some(arg), None) | (None, Some(arg)) => ungroup(arg) == expression,
        _ => false,
    }
}

impl<'a> AttributeWrites<'a> {
    pub(super) fn app_value(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        expression: Node<'a>,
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
            | "boolean_operator"
            | "expression_list" => {
                for member in children(expression) {
                    self.app_value(bindings, file, member);
                }
            }
            "identifier" | "attribute" | "call" => {
                for value in possible_values(bindings, file, expression) {
                    if let PythonValue::Router(router) = value {
                        if router.kind == PythonKind::FastApiApp
                            && !self
                                .apps
                                .observe_use(bindings, file, expression, None, &router)
                        {
                            self.routers.insert(allocation(&router));
                        }
                    }
                }
            }
            _ => (),
        }
    }
}

impl<'a> PythonBindings<'a> {
    fn single_app_read(&self, file: &'a ParsedFile, node: Node<'a>, depth: usize) -> bool {
        if depth == 0 {
            return false;
        }
        let node = ungroup(node);
        if let Some((object, _)) = attribute(node) {
            return self.single_app_read(file, object, depth - 1);
        }
        if node.kind() != "identifier" {
            return node.kind() == "call";
        }
        let key = self.effective_key(
            file,
            super::super::python_scope(node),
            file.node_text(&node),
        );
        let writes = &self.writes[file.path.as_str()];
        let Some(scope) =
            writes.read_binding_scope(super::super::python_scope(node), &key, node.start_byte())
        else {
            return false;
        };
        let sites = writes.binding_sites(scope, &key);
        let [binding] = sites.as_slice() else {
            return false;
        };
        !writes.parameter(scope, &key)
            && (binding.kind() != "assignment"
                || binding
                    .child_by_field_name("right")
                    .is_some_and(|value| self.single_app_read(file, value, depth - 1)))
    }

    pub(in crate::framework_entries::routes) fn fastapi_app_handoffs(
        &self,
        file: &'a ParsedFile,
        call: Node<'_>,
    ) -> Option<&BTreeSet<Site>> {
        let apps = &self.mutations.as_ref()?.apps;
        let owner = (file.path.as_str(), call.start_byte());
        if apps.blocked.contains(&owner) {
            return None;
        }
        apps.sites.get(&owner)
    }

    pub(in crate::framework_entries::routes) fn fastapi_handoff_parent(
        &self,
        file: &'a ParsedFile,
        object: Node<'a>,
        ordinary: &PythonValue<'a>,
    ) -> Option<PythonRouter<'a>> {
        if !matches!(ordinary, PythonValue::Unknown(Reason::ReceiverUnproven)) {
            return None;
        }
        // Keep normal binding certification and bypass only the final allocation escape check.
        let PythonValue::Router(router) = self.evaluate(
            file,
            object,
            file.node_text(&object),
            &SetupContext::default(),
            24,
        ) else {
            return None;
        };
        (router.kind == PythonKind::FastApiApp
            && self
                .fastapi_app_handoffs(router.allocation.file, router.allocation.node)
                .is_some())
        .then_some(router)
    }
}
