//! Resolution and receiver disposition for a call through a proved class object.

use super::super::class_slots::{Object, SlotReader};
use super::bindings::{children, Suite, Value};
use super::mutations::Changes;
use super::reexports::Exports;
use super::{CallGraph, CallSite, CallSiteOrigin, FunctionId, Position, Universe};
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Site {
    caller: FunctionId,
    target: FunctionId,
    skip: usize,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ClassMethods {
    sites: BTreeMap<String, BTreeMap<Position, Site>>,
    // The skeleton uses these to retain callers/callees when a proof input changes.
    scoped_routes: BTreeMap<String, BTreeSet<String>>,
}

impl ClassMethods {
    fn get(&self, site: &CallSite) -> Option<&Site> {
        if site.origin != CallSiteOrigin::Source
            || site.source_callee_name.is_some()
            || site.qualifier.is_none()
        {
            return None;
        }
        let proof = self
            .sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))?;
        (proof.caller == site.caller && proof.target.name == site.callee_name).then_some(proof)
    }

    pub(super) fn insert_scope<'a>(
        &mut self,
        caller: &'a String,
        target: &'a String,
        dependencies: impl Iterator<Item = &'a String>,
    ) {
        for dependency in dependencies.chain([caller, target]) {
            self.scoped_routes
                .entry(dependency.clone())
                .or_default()
                .extend([caller.clone(), target.clone()]);
        }
    }

    pub(super) fn insert(&mut self, site: &CallSite, for_scope: bool, proof: Proof) {
        let caller = &site.caller.file;
        let target = &proof.target;
        if for_scope {
            self.insert_scope(caller, &target.file, proof.dependencies.iter());
        } else {
            self.sites.entry(caller.clone()).or_default().insert(
                (site.start_byte, site.end_byte),
                Site {
                    caller: site.caller.clone(),
                    target: target.clone(),
                    skip: proof.skip,
                },
            );
        }
    }
}

impl CallGraph {
    pub(crate) fn admit_python_class_method<'a>(
        &'a self,
        site: &CallSite,
        old: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let Some(proof) = self.python_constructors.class_methods.get(site) else {
            return old;
        };
        if old
            .resolved
            .iter()
            .any(|callee| callee.confidence == ResolutionConfidence::Exact)
        {
            return old;
        }
        ResolutionOutcome::hit(vec![ResolvedCallee {
            target: &proof.target,
            confidence: ResolutionConfidence::Exact,
            kind: ResolutionKind::PythonClassMethod,
        }])
    }

    /// The leading formals a proved call binds itself: a call through a class, or `super()`.
    pub(crate) fn python_class_method_offset(
        &self,
        site: &CallSite,
        target: &FunctionId,
    ) -> Option<usize> {
        self.python_constructors
            .class_methods
            .get(site)
            .and_then(|proof| (&proof.target == target).then_some(proof.skip))
            .or_else(|| self.python_super_offset(site, target))
    }

    pub(crate) fn python_class_method_offset_at(
        &self,
        caller: &(String, String, usize),
        span: Position,
        target: &(String, String, usize),
    ) -> Option<usize> {
        self.python_constructors
            .class_methods
            .sites
            .get(&caller.0)
            .and_then(|sites| sites.get(&span))
            .and_then(|proof| {
                (identity(&proof.caller, caller) && identity(&proof.target, target))
                    .then_some(proof.skip)
            })
            .or_else(|| self.python_super_offset_at(caller, span, target))
    }

    pub(crate) fn extend_python_class_scope(
        &self,
        scope: &mut BTreeSet<String>,
        changed_files: &BTreeSet<String>,
    ) {
        for file in changed_files {
            if let Some(routes) = self
                .python_constructors
                .class_methods
                .scoped_routes
                .get(file)
            {
                scope.extend(routes.iter().cloned());
            }
        }
    }
}

/// Whether `function` is the one that `owner`, `(file, name, start line)`, names.
pub(super) fn identity(function: &FunctionId, owner: &(String, String, usize)) -> bool {
    (&function.file, &function.name, function.start_line) == (&owner.0, &owner.1, owner.2)
}

#[derive(Clone)]
pub(super) struct Proof {
    pub(super) target: FunctionId,
    skip: usize,
    dependencies: BTreeSet<String>,
}

type ClassRoute<'a> = (&'a str, &'a str, BTreeSet<String>);
type MethodKey<'a> = (&'a str, &'a str, &'a str, Option<&'a str>);

pub(super) struct Proofs<'a> {
    universe: &'a Universe<'a>,
    routes: BTreeMap<(&'a str, &'a str, usize), Option<ClassRoute<'a>>>,
    methods: BTreeMap<MethodKey<'a>, Option<Proof>>,
}

impl<'a> Proofs<'a> {
    pub(super) fn new(universe: &'a Universe<'a>) -> Self {
        Self {
            universe,
            routes: BTreeMap::new(),
            methods: BTreeMap::new(),
        }
    }

    pub(super) fn at_call(
        &mut self,
        caller: &'a str,
        receiver: &'a str,
        name: &'a str,
        outer: usize,
        changes: Option<&'a Changes>,
    ) -> Option<Proof> {
        if name.starts_with("__") || self.universe.listing_failed {
            return None;
        }
        let universe = self.universe;
        let (file, class, route) = self
            .routes
            .entry((caller, receiver, outer))
            .or_insert_with(|| {
                let module = &universe.modules[caller];
                if !module.suite.stars.is_empty() {
                    return None;
                }
                if !receiver.contains('.') && module.class(receiver).is_some() {
                    return (!universe.writes.import_rebound(caller, receiver))
                        .then(|| (caller, receiver, BTreeSet::new()));
                }
                let mut exports = Exports::constructors(changes);
                let (file, class) =
                    universe.imported_class(caller, receiver, outer, &mut exports)?;
                Some((file, class, exports.dependencies().collect()))
            })
            .as_ref()?;
        let mut proof = self
            .methods
            .entry((file, class, name, changes.map(|_| caller)))
            .or_insert_with(|| method(universe, file, class, name, changes))
            .as_ref()?
            .clone();
        proof.dependencies.extend(route.iter().cloned());
        Some(proof)
    }
}

fn method(
    universe: &Universe<'_>,
    path: &str,
    class: &str,
    name: &str,
    changes: Option<&Changes>,
) -> Option<Proof> {
    let (chain, dependencies) =
        super::classes::method_lineage(universe, path, class, Some(name), changes)?;
    for (path, class) in chain {
        let module = &universe.modules[path];
        let body = class.child_by_field_name("body")?;
        let slot = SlotReader {
            path,
            parsed: module.file,
            name,
            inherited: &|_| None,
            accessors: Default::default(),
        }
        .read(class);
        if slot.listed || slot.unread_slots {
            return None;
        }
        if slot.objects.is_empty() && slot.maybe_unbound {
            continue;
        }
        if slot.maybe_unbound || slot.objects.len() != 1 || !slot.objects.contains(&Object::Plain) {
            return None;
        }
        let suite = Suite::read(body, module.file);
        let binding = suite.single(name)?;
        let Value::Function(_) = binding.value else {
            return None;
        };
        let mut decorators = children(binding.statement).filter(|node| node.kind() == "decorator");
        let decorator = decorators.next()?;
        if decorators.next().is_some() {
            return None;
        }
        let token = children(decorator).next()?;
        let descriptor = module.file.node_text(&token);
        let skip = match (token.kind(), descriptor) {
            ("identifier", "staticmethod") => 0,
            ("identifier", "classmethod") => 1,
            _ => return None,
        };
        if !builtin_descriptor(universe, path, &suite, descriptor) {
            return None;
        }
        let target = super::super::accessors::function_id(path, module.file, &binding.statement)?;
        return Some(Proof {
            target,
            skip,
            dependencies,
        });
    }
    None
}

/// Nothing the class body or the module of `path` says replaces the builtin `descriptor`.
pub(super) fn builtin_descriptor(
    universe: &Universe<'_>,
    path: &str,
    suite: &Suite<'_>,
    descriptor: &str,
) -> bool {
    let module = &universe.modules[path];
    !(suite.names.contains_key(descriptor)
        || suite.damaged(descriptor)
        || module.suite.names.contains_key(descriptor)
        || module.suite.damaged(descriptor)
        || module.globals.contains(descriptor)
        || !module.suite.stars.is_empty()
        || universe.writes.import_rebound(path, descriptor)
        || universe.writes.builtin_descriptor_rebound(descriptor))
}
