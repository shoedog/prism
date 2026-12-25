//! S7: an execution link for a bare, module-bound Python class call.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId, ScopeGraphBuildInputs};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod bindings;
mod classes;
mod descriptors;
mod hooks;
mod mutations;
mod reexports;
mod routes;
mod stdlib;

use bindings::{ancestors, children, Binding, Suite, Value};
use routes::{import_path, route, Route};

const INIT: &str = "__init__";
type Position = (usize, usize);

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ConstructorCalls {
    // A present site with no target still rules out the ordinary callable ladder.
    sites: BTreeMap<String, BTreeMap<Position, (String, Option<ExecutionLink>)>>,
    incoming: BTreeMap<FunctionId, Vec<CallSite>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ExecutionLink {
    caller: FunctionId,
    target: FunctionId,
}

impl ConstructorCalls {
    fn site(&self, site: &CallSite) -> Option<&Option<ExecutionLink>> {
        if site.origin != CallSiteOrigin::Source
            || site.qualifier.is_some()
            || site.source_callee_name.is_some()
        {
            return None;
        }
        self.sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
            .filter(|(spelling, _)| spelling == &site.callee_name)
            .map(|(_, target)| target)
    }

    pub(crate) fn class_binding(&self, site: &CallSite) -> bool {
        self.site(site).is_some()
    }

    pub(crate) fn target(&self, site: &CallSite) -> Option<&FunctionId> {
        let link = self.site(site)?.as_ref()?;
        (link.caller == site.caller).then_some(&link.target)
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
    alternate_modules: BTreeSet<String>,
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
            let init = format!("{}/__init__.py", package.replace('.', "/"));
            let child = format!("{package}.{submodule}");
            if self.paths.contains(&init) {
                let facts = self.modules.get(init.as_str())?;
                if facts.suite.damaged(submodule)
                    || facts.globals.contains(submodule)
                    || self.writes.rebound(&init, submodule)
                    || facts.suite.names.contains_key("__getattr__")
                {
                    return None;
                }
                if facts.suite.names.contains_key(submodule) {
                    let Value::Import { module, member } = facts.unique(submodule)?.value else {
                        return None;
                    };
                    let resolved = import_path(&init, module)?;
                    if (resolved.as_str(), member) != (package.as_str(), Some(submodule))
                        && (resolved.as_str(), member) != (child.as_str(), None)
                    {
                        return None;
                    }
                } else if !facts.suite.stars.is_empty() {
                    return None;
                }
            }
            package = child;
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

fn function_at_call<'a>(site: &CallSite, module: &Module<'a>) -> Option<(Node<'a>, usize, usize)> {
    let file = module.file;
    let call = file
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    if call.kind() != "call" || call.byte_range() != (site.start_byte..site.end_byte) {
        return None;
    }
    let op = call.child_by_field_name("function")?;
    if op.kind() != "identifier" || file.node_text(&op) != site.callee_name {
        return None;
    }
    let mut child = call;
    let mut function = None;
    let mut outer_start = 0;
    let mut class_body = None;
    let mut deferred_scope = false;
    let mut lookup = site.start_byte;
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
                    if site.callee_name == "__class__"
                        || site.callee_name.starts_with("__") && !site.callee_name.ends_with("__")
                    {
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
        !suite.stars.is_empty() || suite.names.contains_key(site.callee_name.as_str())
    }) {
        return None;
    }
    Some((function?, outer_start, lookup))
}

impl CallGraph {
    pub(crate) fn prepare_python_constructor_scope(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        crate::build_pool::install(|| {
            self.python_local_names = super::local_names::extract(files.iter());
            self.apply_python_constructor_calls(files, inputs);
        });
    }

    pub(crate) fn apply_python_constructor_calls(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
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
                let (globals, path_changed) =
                    mutations::collect(path, file, paths, &roots, &module_suffixes, &mut writes);
                (
                    path.as_str(),
                    Module {
                        file,
                        suite,
                        globals,
                        path_changed,
                        normalized_names: file.source.is_ascii()
                            || !super::local_names::extract::has_non_ascii_identifier(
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
        mutations::follow_slot_aliases(&mut writes, &modules, paths);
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
        let universe = Universe {
            modules,
            methods,
            paths,
            writes,
            alternate_modules,
            listing_failed: inputs.is_some_and(|inputs| {
                !inputs.repo_root.as_os_str().is_empty() && inputs.python_source_paths.is_none()
            }),
        };
        let mut memo = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        let mut index = ConstructorCalls::default();
        for (caller, sites) in &self.calls {
            let Some(module) = universe.modules.get(caller.file.as_str()) else {
                continue;
            };
            let scope = self.python_local_names.get(&caller.file);
            let test_changes = universe.writes.tests.get(&caller.file);
            for site in sites {
                if site.origin != CallSiteOrigin::Source
                    || site.qualifier.is_some()
                    || site.source_callee_name.is_some()
                {
                    continue;
                }
                let name = site.callee_name.as_str();
                if !module.suite.names.contains_key(name) {
                    continue;
                }
                let Some(&(file, class, absolute)) = bindings
                    .entry((caller.file.as_str(), name))
                    .or_insert_with(|| universe.class_binding(&caller.file, name))
                    .as_ref()
                else {
                    continue;
                };
                let Some((function, outer, lookup)) = function_at_call(site, module) else {
                    continue;
                };
                let owner = function
                    .parent()
                    .filter(|p| p.kind() == "decorated_definition")
                    .unwrap_or(function);
                if !scope.is_some_and(|s| s.looks_up_module(lookup, name)) {
                    continue;
                }
                // A later builtin shadow may still resolve to the builtin during module load.
                if stdlib::builtin(name)
                    && module
                        .unique(name)
                        .is_some_and(|binding| binding.statement.end_byte() > outer)
                {
                    continue;
                }
                if test_changes.is_some_and(|changes| changes.rebound(&caller.file, name)) {
                    continue;
                }
                let target = if absolute
                    && crate::anon_owner::emitted_identity(module.file, &owner, &caller.file)
                        .as_ref()
                        == Some(caller)
                {
                    memo.entry((file, class, test_changes.map(|_| caller.file.as_str())))
                        .or_insert_with(|| {
                            classes::initializer(&universe, file, class, test_changes).filter(
                                |id| self.functions.get(INIT).is_some_and(|ids| ids.contains(id)),
                            )
                        })
                        .clone()
                } else {
                    None
                };
                let entry = index
                    .sites
                    .entry(caller.file.clone())
                    .or_default()
                    .entry((site.start_byte, site.end_byte))
                    .or_insert_with(|| (name.to_owned(), None));
                if let Some(id) = target {
                    entry.1 = Some(ExecutionLink {
                        caller: caller.clone(),
                        target: id.clone(),
                    });
                    index.incoming.entry(id).or_default().push(site.clone());
                }
            }
        }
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
