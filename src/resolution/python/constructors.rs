//! S7: an execution link for a module-bound Python class call.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId, ScopeGraphBuildInputs};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod bindings;
mod class_decorators;
mod class_methods;
mod class_order;
mod classes;
mod descriptors;
mod hooks;
mod initializers;
mod module_calls;
mod module_namespace;
mod mutations;
mod name_reads;
mod overload_stubs;
mod reexports;
mod routes;
mod stdlib;
mod super_calls;
mod super_subclasses;
mod super_targets;

use bindings::{ancestors, children, Binding, Suite, Value};
use routes::{import_path, route, Route};

const INIT: &str = "__init__";
type Position = (usize, usize);

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ConstructorCalls {
    sites: BTreeMap<String, BTreeMap<Position, ConstructorSite>>,
    incoming: BTreeMap<FunctionId, Vec<CallSite>>,
    class_methods: class_methods::ClassMethods,
    super_calls: super_calls::SuperCalls,
    name_reads: name_reads::NameReads,
    module_calls: module_calls::ModuleCalls,
    pub(in crate::resolution) overloads: overload_stubs::Overloads,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ConstructorSite {
    spelling: String,
    qualified: bool,
    blocks_fallback: bool,
    link: Option<ExecutionLink>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExecutionLink {
    caller: FunctionId,
    pub(crate) target: FunctionId,
    // The import route reaches this class even when it inherits the target initializer.
    called_file: String,
    called_name: String,
}

impl ExecutionLink {
    pub(crate) fn called_class(&self) -> (&str, &str) {
        (&self.called_file, &self.called_name)
    }
}

impl ConstructorCalls {
    fn site(&self, site: &CallSite) -> Option<&ConstructorSite> {
        if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
            return None;
        }
        self.sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
            .filter(|entry| {
                entry.spelling == site.callee_name && entry.qualified == site.qualifier.is_some()
            })
    }

    pub(crate) fn class_binding(&self, site: &CallSite) -> bool {
        site.qualifier.is_none() && self.site(site).is_some_and(|entry| entry.blocks_fallback)
    }

    pub(crate) fn target(&self, site: &CallSite) -> Option<&FunctionId> {
        Some(&self.link(site)?.target)
    }

    pub(crate) fn link(&self, site: &CallSite) -> Option<&ExecutionLink> {
        let link = self.site(site)?.link.as_ref()?;
        (link.caller == site.caller).then_some(link)
    }

    pub(crate) fn incoming(&self) -> impl Iterator<Item = (&FunctionId, &CallSite)> {
        self.incoming
            .iter()
            .flat_map(|(target, sites)| sites.iter().map(move |site| (target, site)))
    }

    pub(crate) fn callers(&self, target: &FunctionId) -> impl Iterator<Item = &CallSite> {
        self.incoming.get(target).into_iter().flatten()
    }
}

struct Module<'a> {
    file: &'a ParsedFile,
    suite: Suite<'a>,
    globals: BTreeSet<&'a str>,
    normalized_names: bool,
    path_changed: bool,
    /// Whether `__all__`, as written, hands a star importer no dunder name; read once.
    plain_all: std::cell::OnceCell<bool>,
    import_machinery: std::cell::OnceCell<bool>,
    writes_itself: std::cell::OnceCell<bool>,
    namespace: std::cell::OnceCell<module_namespace::Namespace>,
}

impl<'a> Module<'a> {
    fn unique(&self, name: &str) -> Option<Binding<'a>> {
        if !self.normalized_names || self.globals.contains(name) {
            return None;
        }
        let binding = self.suite.single(name)?;
        self.suite
            .stars
            .iter()
            .all(|star| star.end_byte() <= binding.statement.start_byte())
            .then_some(binding)
    }

    fn class(&self, name: &str) -> Option<Node<'a>> {
        let Value::Class(node) = self.unique(name)?.value else {
            return None;
        };
        Some(node)
    }

    fn imported_member(&self, expression: &str, at: usize) -> Option<(String, String)> {
        let (module, member, tail) = self.import_binding(expression, at)?;
        let mut path = module.to_owned();
        let mut tail = tail.to_owned();
        if let Some(member) = member {
            if tail.is_empty() {
                return Some((path, member.to_owned()));
            }
            tail = format!("{member}.{tail}");
        }
        let (prefix, name) = tail.rsplit_once('.').unwrap_or(("", &tail));
        if name.is_empty() {
            return None;
        }
        if !prefix.is_empty() {
            if !path.ends_with('.') {
                path.push('.');
            }
            path.push_str(prefix);
        }
        Some((path, name.to_owned()))
    }

    fn import_binding<'b>(
        &self,
        expression: &'b str,
        at: usize,
    ) -> Option<(&'a str, Option<&'a str>, &'b str)> {
        let (head, tail) = expression.split_once('.').unwrap_or((expression, ""));
        if !self.normalized_names || self.globals.contains(head) {
            return None;
        }
        let binding = self
            .suite
            .single(head)
            .or_else(|| self.suite.package_import(head, at))?;
        if self
            .suite
            .stars
            .iter()
            .any(|star| star.start_byte() >= binding.statement.end_byte() && star.start_byte() < at)
        {
            return None;
        }
        if binding.statement.end_byte() > at {
            return None;
        }
        let Value::Import { module, member } = binding.value else {
            return None;
        };
        Some((module, member, tail))
    }
}

struct Universe<'a> {
    modules: BTreeMap<&'a str, Module<'a>>,
    paths: &'a BTreeSet<String>,
    writes: mutations::Writes,
    /// `writes` as a `super()` proof reads them: a write through a star import reaches the class
    /// also where `__all__` seems to hide it.
    base_writes: mutations::Writes,
    alternate_modules: BTreeSet<String>,
    alternate_package_names: BTreeSet<&'a str>,
    methods: BTreeSet<&'a str>,
    listing_failed: bool,
}

impl Universe<'_> {
    fn mutated(&self, file: &str, class: &str) -> bool {
        self.writes.mutated(file, class)
    }

    fn sibling_module(&self, file: &str, module: &str) -> bool {
        if module.starts_with('.') {
            return false;
        }
        file.rsplit_once('/').is_some_and(|(folder, _)| {
            let stem = module.replace('.', "/");
            !self.paths.contains(&format!("{folder}/__init__.py"))
                && routes::has_root(&stem, self.paths)
                && routes::has_root(&format!("{folder}/{stem}"), self.paths)
        })
    }

    fn qualified_member(&self, file: &str, expr: &str, at: usize) -> Option<(String, String)> {
        let module = self.modules.get(file)?;
        let (parent, imported, suffix) = module.import_binding(expr, at)?;
        if self.writes.rebound(file, expr.split('.').next()?) || self.sibling_module(file, parent) {
            return None;
        }
        let mut package = import_path(file, parent)?;
        let hops = imported
            .into_iter()
            .chain(suffix.split('.').filter(|part| !part.is_empty()));
        let mut hops = hops.peekable();
        while let Some(submodule) = hops.next() {
            if hops.peek().is_none() {
                break;
            }
            package = self.package_hop(&package, submodule)?.0;
        }
        module.imported_member(expr, at)
    }

    fn has_alternate_module(&self, module: &str) -> bool {
        !stdlib::module(module.split('.').next().unwrap_or_default())
            && self.alternate_modules.contains(&module.replace('.', "/"))
    }

    fn import_route(&self, module: &str) -> Route {
        if self.listing_failed {
            return Route::Unproved;
        }
        let route = route(module, self.paths);
        if let Route::File(path) = &route {
            for (slash, _) in path.match_indices('/') {
                let init = format!("{}/__init__.py", &path[..slash]);
                if init != *path
                    && self.paths.contains(&init)
                    && !self.modules.get(init.as_str()).is_some_and(|module| {
                        !module.suite.damaged("__path__")
                            && !module.path_changed
                            && !self.mutated(&init, "__path__")
                    })
                {
                    return Route::Unproved;
                }
            }
        }
        route
    }

    fn class_binding<'a>(
        &'a self,
        file: &'a str,
        name: &'a str,
    ) -> Option<(&'a str, &'a str, bool)> {
        let origin = self.modules.get(file)?;
        let binding = origin.unique(name)?;
        if self.writes.rebound(file, name) {
            return None;
        }
        match binding.value {
            Value::Class(_) => Some((file, name, true)),
            Value::Import {
                module,
                member: Some(member),
            } => {
                if self.sibling_module(file, module) {
                    return None;
                }
                let absolute = import_path(file, module)?;
                let Route::File(path) = self.import_route(&absolute) else {
                    return None;
                };
                let (&path, module_facts) = self.modules.get_key_value(path.as_str())?;
                (module_facts.class(member).is_some() && !self.writes.rebound(path, member))
                    .then_some((path, member, !module.starts_with('.')))
            }
            _ => None,
        }
    }
}

fn source_call<'a>(site: &CallSite, file: &'a ParsedFile) -> Option<(Node<'a>, &'a str)> {
    let call = file
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    if call.kind() != "call" || call.byte_range() != (site.start_byte..site.end_byte) {
        return None;
    }
    let op = call.child_by_field_name("function")?;
    let name = match op.kind() {
        "identifier" => op,
        "attribute" => op.child_by_field_name("attribute")?,
        _ => return None,
    };
    (file.node_text(&name) == site.callee_name).then(|| (call, file.node_text(&op)))
}

fn function_at_call<'a>(
    call: Node<'a>,
    file: &'a ParsedFile,
    head: &str,
    expression: &str,
) -> Option<(Node<'a>, usize, usize)> {
    let mut child = call;
    let mut function = None;
    let mut outer_start = 0;
    let mut class_body = None;
    let mut deferred_scope = false;
    let mut lookup = call.start_byte();
    for parent in ancestors(call) {
        match parent.kind() {
            "class_definition" | "function_definition" => {
                let body = parent.child_by_field_name("body")?;
                if child != body || parent.has_error() {
                    return None;
                }
                if children(parent).any(|n| n.kind() == "type_parameter") {
                    return None;
                }
                if parent.kind() == "function_definition" {
                    function.get_or_insert(parent);
                    outer_start = parent.start_byte();
                } else {
                    if expression.split('.').any(|name| {
                        name == "__class__" || name.starts_with("__") && !name.ends_with("__")
                    }) {
                        return None;
                    }
                    if function.is_none() {
                        if class_body.is_none() {
                            if deferred_scope
                                || parent
                                    .child_by_field_name("superclasses")
                                    .is_some_and(|bases| {
                                        children(bases)
                                            .any(|base| file.node_text(&base) != "object")
                                    })
                            {
                                return None;
                            }
                            class_body = Some(body);
                        }
                        lookup = parent
                            .parent()
                            .filter(|p| p.kind() == "decorated_definition")
                            .unwrap_or(parent)
                            .start_byte();
                    }
                    outer_start = parent.start_byte();
                }
            }
            "lambda"
            | "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
                if function.is_none() =>
            {
                deferred_scope = true
            }
            "decorator" | "type" | "type_alias_statement" => return None,
            "decorated_definition" => outer_start = parent.start_byte(),
            _ => {}
        }
        child = parent;
    }
    if class_body.is_some_and(|body| {
        let suite = Suite::read(body, file);
        !suite.stars.is_empty() || suite.names.contains_key(head)
    }) {
        return None;
    }
    Some((function?, outer_start, lookup))
}

impl<'a> Universe<'a> {
    /// The module and member that `expression` names through an import of `file`. A file with a
    /// star import of its own gives none.
    fn imported_origin(&self, file: &str, expression: &str, at: usize) -> Option<(String, String)> {
        let origin = self.modules.get(file)?;
        if !origin.suite.stars.is_empty() {
            return None;
        }
        if expression.contains('.') {
            return self.constructor_member(file, expression, at);
        }
        if self.writes.import_rebound(file, expression) {
            return None;
        }
        let (module, member, _) = origin.import_binding(expression, at)?;
        Some((module.to_owned(), member?.to_owned()))
    }

    fn imported_class(
        &'a self,
        file: &str,
        expression: &str,
        at: usize,
        exports: &mut reexports::Exports<'a>,
    ) -> Option<(&'a str, &'a str)> {
        let (module, member) = self.imported_origin(file, expression, at)?;
        exports.class(self, file, &module, &member)
    }
}

impl CallGraph {
    pub(crate) fn prepare_python_constructor_scope(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        crate::build_pool::install(|| {
            self.python_local_names = super::local_names::extract(files.iter());
            self.index_python_constructor_calls(files, inputs, true);
        });
    }

    pub(crate) fn apply_python_constructor_calls(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        self.index_python_constructor_calls(files, inputs, false);
    }

    fn index_python_constructor_calls(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
        for_scope: bool,
    ) {
        self.python_constructors = ConstructorCalls::default();
        if !files.values().any(|file| file.language == Language::Python) {
            return;
        }
        let convention;
        let paths = if let Some(listed) = inputs.and_then(|i| i.python_source_paths.as_deref()) {
            listed
        } else {
            convention = files.keys().cloned().collect();
            &convention
        };
        let roots = paths
            .iter()
            .filter_map(|path| {
                path.split_once('/')
                    .map(|(root, _)| root)
                    .or_else(|| path.strip_suffix(".py"))
            })
            .collect();
        let module_suffixes = paths
            .iter()
            .filter_map(|path| {
                path.strip_suffix("/__init__.py")
                    .or_else(|| path.strip_suffix(".py"))
            })
            .flat_map(|stem| {
                std::iter::once(stem).chain(stem.match_indices('/').map(|(i, _)| &stem[i + 1..]))
            })
            .map(|suffix| suffix.replace('/', "."))
            .collect();
        let mut writes = mutations::Writes::default();
        let modules = files
            .iter()
            .filter(|(_, file)| file.language == Language::Python)
            .map(|(path, file)| {
                let root = file.tree.root_node();
                let suite = Suite::read(root, file);
                let (globals, path_changed) = mutations::collect(
                    path,
                    file,
                    &suite,
                    paths,
                    &roots,
                    &module_suffixes,
                    &mut writes,
                );
                (
                    path.as_str(),
                    Module {
                        file,
                        suite,
                        globals,
                        path_changed,
                        plain_all: Default::default(),
                        import_machinery: Default::default(),
                        writes_itself: Default::default(),
                        namespace: Default::default(),
                        normalized_names: file.source.is_ascii()
                            || !super::local_names::extract::has_unstable_identifier(
                                &root,
                                file.source.as_bytes(),
                            ),
                    },
                )
            })
            .collect();
        let alternate_modules = paths
            .iter()
            .filter_map(|p| {
                let stem = p
                    .strip_suffix("/__init__.py")
                    .or_else(|| p.strip_suffix(".py"))?;
                Some(
                    stem.match_indices('/')
                        .map(move |(i, _)| stem[i + 1..].to_owned()),
                )
            })
            .flatten()
            .collect();
        let alternate_package_names = paths
            .iter()
            .filter_map(|path| {
                path.strip_suffix("/__init__.py")?
                    .rsplit_once('/')
                    .map(|(_, name)| name)
            })
            .collect();
        let methods = self
            .method_owners
            .keys()
            .filter(|id| {
                files
                    .get(&id.file)
                    .is_some_and(|file| file.language == Language::Python)
            })
            .map(|id| id.name.as_str())
            .collect();
        let mut base_writes = writes.clone();
        mutations::follow_slot_aliases(&mut writes, &modules, paths, false);
        mutations::follow_slot_aliases(&mut base_writes, &modules, paths, true);
        let universe = Universe {
            modules,
            methods,
            paths,
            writes,
            base_writes,
            alternate_modules,
            alternate_package_names,
            listing_failed: inputs.is_some_and(|inputs| {
                !inputs.repo_root.as_os_str().is_empty() && inputs.python_source_paths.is_none()
            }),
        };
        self.python_constructors.overloads =
            overload_stubs::Overloads::index(&universe, self, files);
        let mut memo = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        let mut exports = BTreeMap::new();
        let mut index = ConstructorCalls::default();
        let mut class_methods = class_methods::Proofs::new(&universe);
        for (caller, sites) in &self.calls {
            let Some(module) = universe.modules.get(caller.file.as_str()) else {
                continue;
            };
            let scope = self.python_local_names.get(&caller.file);
            let test_changes = universe.writes.tests.get(&caller.file);
            for site in sites {
                if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
                    continue;
                }
                let name = site.callee_name.as_str();
                // The diff-scope skeleton retains source spans but omits most
                // qualifiers. Read them only for these Python class proofs.
                let source = for_scope.then(|| source_call(site, module.file)).flatten();
                let qualifier = source
                    .and_then(|(_, expr)| expr.rsplit_once('.').map(|(receiver, _)| receiver))
                    .or(site.qualifier.as_deref());
                let head = qualifier.map_or(name, |text| text.split('.').next().unwrap_or(text));
                let Some(head_bindings) = module.suite.names.get(head) else {
                    continue;
                };
                let method = qualifier.is_some()
                    && !matches!(head, "self" | "cls" | "super")
                    && universe.methods.contains(name);
                let imports_class = head_bindings
                    .iter()
                    .any(|binding| matches!(binding.value, Value::Import { .. }));
                let legacy = if qualifier.is_none() {
                    *bindings
                        .entry((caller.file.as_str(), name))
                        .or_insert_with(|| universe.class_binding(&caller.file, name))
                } else {
                    None
                };
                if legacy.is_none()
                    && !imports_class
                    && !(method
                        && head_bindings
                            .iter()
                            .any(|binding| matches!(binding.value, Value::Class(_))))
                {
                    continue;
                }
                let Some((call, expression)) = source.or_else(|| source_call(site, module.file))
                else {
                    continue;
                };
                let (source_head, tail) = expression.split_once('.').unwrap_or((expression, ""));
                if source_head != head || qualifier.is_some() == tail.is_empty() {
                    continue;
                }
                let Some((function, outer, lookup)) =
                    function_at_call(call, module.file, head, expression)
                else {
                    continue;
                };
                let owner = function
                    .parent()
                    .filter(|p| p.kind() == "decorated_definition")
                    .unwrap_or(function);
                if !scope.is_some_and(|s| s.looks_up_module(lookup, head)) {
                    continue;
                }
                // A later builtin shadow may still resolve to the builtin during module load.
                if stdlib::builtin(head)
                    && module
                        .unique(head)
                        .is_some_and(|binding| binding.statement.end_byte() > outer)
                {
                    continue;
                }
                if test_changes.is_some_and(|changes| changes.rebound(&caller.file, head)) {
                    continue;
                }
                let executes =
                    crate::anon_owner::emitted_identity(module.file, &owner, &caller.file).as_ref()
                        == Some(caller);
                if executes && method {
                    if let Some((receiver, _)) = expression.rsplit_once('.') {
                        if let Some(proof) =
                            class_methods.at_call(&caller.file, receiver, name, outer, test_changes)
                        {
                            if self
                                .functions
                                .get(name)
                                .is_some_and(|ids| ids.contains(&proof.target))
                            {
                                index.class_methods.insert(site, for_scope, proof);
                            }
                        }
                    }
                }
                if legacy.is_none() && !imports_class {
                    continue;
                }
                let export_key = (
                    caller.file.as_str(),
                    if for_scope { expression } else { "" },
                );
                let class = if !executes {
                    None
                } else if let Some((file, class, true)) = legacy {
                    Some((file, class))
                } else {
                    universe.imported_class(
                        &caller.file,
                        expression,
                        outer,
                        exports
                            .entry(export_key)
                            .or_insert_with(|| reexports::Exports::constructors(test_changes)),
                    )
                };
                if qualifier.is_some()
                    && class.is_some_and(|(file, name)| {
                        universe.modules[file].class(name).is_some_and(|node| {
                            class_decorators::binds_class(&universe, file, node)
                        })
                    })
                {
                    index.name_reads.insert(site, name_reads::Rules::NoFunction);
                }
                let require_proven_bases = !matches!(legacy, Some((_, _, true)));
                let proof = if let Some((file, class)) = class {
                    memo.entry((
                        file,
                        class,
                        test_changes.map(|_| caller.file.as_str()),
                        require_proven_bases,
                    ))
                    .or_insert_with(|| {
                        classes::initializer(
                            &universe,
                            file,
                            class,
                            test_changes,
                            require_proven_bases,
                        )
                        .filter(|proof| {
                            self.functions
                                .get(INIT)
                                .is_some_and(|ids| ids.contains(&proof.target))
                        })
                    })
                    .as_ref()
                    .map(|proof| (proof, file, class))
                } else {
                    None
                };
                if legacy.is_none()
                    && (proof.is_none()
                        || !for_scope
                            && !self.resolve_call_site_binding(site).resolved.iter().all(
                                |callee| {
                                    qualifier.is_some()
                                        && callee.kind == ResolutionKind::ImportQualified
                                },
                            ))
                {
                    continue;
                }
                let entry = index
                    .sites
                    .entry(caller.file.clone())
                    .or_default()
                    .entry((site.start_byte, site.end_byte))
                    .or_insert_with(|| ConstructorSite {
                        spelling: name.to_owned(),
                        qualified: site.qualifier.is_some(),
                        blocks_fallback: legacy.is_some(),
                        link: None,
                    });
                if let Some((proof, called_file, called_name)) = proof {
                    let id = &proof.target;
                    if for_scope && !proof.dependencies.is_empty() {
                        let routes = exports
                            .get(&export_key)
                            .into_iter()
                            .flat_map(reexports::Exports::dependencies)
                            .collect::<BTreeSet<_>>();
                        index.class_methods.insert_scope(
                            &caller.file,
                            &id.file,
                            proof.dependencies.iter().chain(&routes),
                        );
                    }
                    entry.link = Some(ExecutionLink {
                        caller: caller.clone(),
                        target: id.clone(),
                        called_file: called_file.to_owned(),
                        called_name: called_name.to_owned(),
                    });
                    index
                        .incoming
                        .entry(id.clone())
                        .or_default()
                        .push(site.clone());
                }
            }
        }
        index.super_calls =
            super_calls::index(&universe, self, for_scope, &mut index.class_methods);
        if !for_scope {
            let listed = inputs.is_some_and(|i| i.python_source_paths.is_some());
            name_reads::index(&universe, self, listed, &mut index.name_reads);
            index.module_calls = module_calls::index(&universe, self);
        }
        index.overloads = std::mem::take(&mut self.python_constructors.overloads);
        self.python_constructors = index;
    }

    pub(crate) fn with_execution_link<'a>(
        &'a self,
        site: &CallSite,
        binding: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if binding.resolved.is_empty() {
            if let Some(link) = self.constructor_link(site) {
                return ResolutionOutcome::hit(vec![link]);
            }
        }
        binding
    }

    fn constructor_link(&self, site: &CallSite) -> Option<ResolvedCallee<'_>> {
        Some(ResolvedCallee {
            target: self.python_constructors.target(site)?,
            confidence: ResolutionConfidence::Exact,
            kind: ResolutionKind::PythonConstructorCall,
        })
    }

    /// The target owner is the declaration's class, even when the call uses an alias.
    pub fn python_constructor_class(&self, target: &FunctionId) -> Option<&str> {
        self.method_owners.get(target).map(String::as_str)
    }
}

impl crate::cpg::CodePropertyGraph {
    pub(crate) fn is_execution_only_caller(
        &self,
        target: petgraph::graph::NodeIndex,
        caller: petgraph::graph::NodeIndex,
    ) -> bool {
        let Some(target) = self
            .to_function_id(target)
            .filter(|target| target.name == INIT)
        else {
            return false;
        };
        let Some(caller) = self.to_function_id(caller) else {
            return false;
        };
        let cg = &self.call_graph;
        cg.python_constructors
            .callers(&target)
            .any(|site| site.caller == caller)
            && !cg.calls.get(&caller).into_iter().flatten().any(|site| {
                cg.resolve_call_site_binding_targets(site)
                    .iter()
                    .any(|r| *r.target == target)
            })
    }
}
