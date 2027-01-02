//! What the called name of a Python call reads (#1087).
//!
//! The ladder finds a function by its name, or by the name of its file. Python reads one binding:
//! the nearest scope that binds the name, else the module, else the builtins. This module says for
//! a call what that binding rules out. It only removes targets and takes "certain" away.

use super::bindings::{ancestors, Value};
use super::class_decorators;
use super::reexports::Exports;
use super::{
    import_path, source_call, stdlib, CallGraph, CallSiteOrigin, FunctionId, Position, Universe,
};
use crate::ast::ParsedFile;
use crate::call_graph::CallSite;
use crate::languages::Language;
use crate::navigation::code_context::classify_file;
use crate::resolution::python::local_names::{FileScopes, Imported, Read};
use crate::resolution::{DropReason, ResolutionConfidence, ResolutionKind, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Rules {
    /// A builtin, or a class: no function has this name here.
    NoFunction,
    /// The name of a builtin that nothing visible binds, in a file that can bind out of sight.
    LikelyBuiltin,
    /// Imported from the standard library.
    Outside,
    /// Imported from modules that no file of the repository can be; their last names. A
    /// repository can be installed under another name, so a file of that last name stays possible.
    Elsewhere(BTreeSet<String>),
    /// Imported from another file: no function of the caller's file, unless that import can lead
    /// back (`true`), and then it is only possible.
    OtherFile(bool),
    SameFile(FunctionId),
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct NameReads(BTreeMap<String, BTreeMap<Position, Rules>>);

impl NameReads {
    pub(super) fn insert(&mut self, site: &CallSite, rules: Rules) {
        self.0
            .entry(site.caller.file.clone())
            .or_default()
            .insert((site.start_byte, site.end_byte), rules);
    }

    fn get(&self, site: &CallSite) -> Option<&Rules> {
        if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
            return None;
        }
        self.0
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
    }
}

/// The names under which Python can import the files of the repository.
pub(super) struct Modules {
    /// First segments: every file or folder in a folder that is no regular package.
    tops: BTreeSet<String>,
    /// Whole dotted names of the `.py` files, from every such folder.
    names: BTreeSet<String>,
}

impl Modules {
    pub(super) fn new(paths: &BTreeSet<String>) -> Self {
        let mut out = Self {
            tops: BTreeSet::new(),
            names: BTreeSet::new(),
        };
        for path in paths {
            let mut root = 0;
            loop {
                let rest = &path[root..];
                if root == 0 || !paths.contains(&format!("{}__init__.py", &path[..root])) {
                    let top = rest.split(['/', '.']).next().unwrap_or_default();
                    out.tops.insert(top.to_owned());
                    if let Some(stem) = rest.strip_suffix(".py") {
                        let name = stem.replace('/', ".");
                        if let Some(package) = name.strip_suffix(".__init__") {
                            out.names.insert(package.to_owned());
                        }
                        out.names.insert(name);
                    }
                }
                match rest.find('/') {
                    Some(slash) => root += slash + 1,
                    None => break,
                }
            }
        }
        out
    }

    /// Whether `module` can be a file of the repository in `paths`, seen from `file`.
    pub(super) fn held(&self, paths: &BTreeSet<String>, file: &str, module: &str) -> bool {
        if self.names.contains(module) {
            return true;
        }
        // A folder above the caller can be on the path, also a regular package: a script finds
        // the files beside it. The standard library comes first in practice.
        let path = module.replace('.', "/");
        !stdlib::module(top(module))
            && file.match_indices('/').any(|(slash, _)| {
                ["", "/__init__"]
                    .iter()
                    .any(|end| paths.contains(&format!("{}/{path}{end}.py", &file[..slash])))
            })
    }
}

fn top(module: &str) -> &str {
    module.split('.').next().unwrap_or_default()
}

/// `listed`: the universe knows every file of the repository, the ones not loaded too.
pub(super) fn index(universe: &Universe<'_>, cg: &CallGraph, listed: bool, out: &mut NameReads) {
    if universe.listing_failed {
        return;
    }
    let modules = Modules::new(universe.paths);
    for (caller, sites) in &cg.calls {
        let (Some(module), Some(scopes)) = (
            universe.modules.get(caller.file.as_str()),
            cg.python_local_names.get(&caller.file),
        ) else {
            continue;
        };
        let read = Reader {
            universe,
            cg,
            modules: listed.then_some(&modules),
            scopes,
            file: &caller.file,
        };
        for site in sites {
            if site.origin != CallSiteOrigin::Source
                || site.source_callee_name.is_some()
                || out.get(site).is_some()
            {
                continue;
            }
            let Some((call, _)) = source_call(site, module.file) else {
                continue;
            };
            if let Some(rules) = read.call(call) {
                out.insert(site, rules);
            }
        }
    }
}

struct Reader<'a> {
    universe: &'a Universe<'a>,
    cg: &'a CallGraph,
    /// `None`: no import can be said to lead outside.
    modules: Option<&'a Modules>,
    scopes: &'a FileScopes,
    file: &'a str,
}

/// What a name is bound to, where all its bindings say one thing.
enum Bound {
    Nothing,
    Hidden,
    Class,
    Imports(Vec<Imported>, bool),
}

impl Reader<'_> {
    fn call(&self, call: Node<'_>) -> Option<Rules> {
        let file = self.universe.modules[self.file].file;
        let mut node = call.child_by_field_name("function")?;
        let mut tail = Vec::new();
        while node.kind() == "attribute" {
            tail.push(file.node_text(&node.child_by_field_name("attribute")?));
            node = node.child_by_field_name("object")?;
        }
        if node.kind() != "identifier" {
            return None;
        }
        let head = file.node_text(&node);
        let known = |name: &str| self.cg.functions.contains_key(name);
        let known_name = known(tail.first().copied().unwrap_or(head));
        let qualified = !tail.is_empty();
        if qualified && !known_name {
            return None;
        }
        tail.reverse();
        match self.bound(call, head)? {
            Bound::Hidden if !qualified && known_name => Some(Rules::LikelyBuiltin),
            Bound::Nothing | Bound::Class if !qualified && known_name => Some(Rules::NoFunction),
            Bound::Imports(names, in_function)
                if known_name
                    || names
                        .iter()
                        .filter_map(|name| name.member.as_deref())
                        .any(known) =>
            {
                self.imports(&names, head, &tail, in_function)
            }
            _ => None,
        }
    }

    fn bound(&self, call: Node<'_>, name: &str) -> Option<Bound> {
        // `_Class__name` can be bound as `__name` in the class.
        if name.starts_with('_') && !name.starts_with("__") && name[1..].contains("__") {
            return None;
        }
        match self.scopes.read(call.start_byte(), name) {
            Some(Read::Imports(names)) => return Some(Bound::Imports(names.to_vec(), true)),
            Some(Read::Other) => return None,
            Some(Read::Module) => {}
            // Outside every function a class body, a lambda and a comprehension have names of
            // their own without a recorded scope.
            None if ancestors(call).any(|n| {
                n.kind() == "class_definition"
                    || region_binds(self.universe.modules[self.file].file, n, call, name)
            }) =>
            {
                return None
            }
            None => {}
        }
        let module = &self.universe.modules[self.file];
        if !module.normalized_names
            || !module.suite.stars.is_empty()
            || module.suite.damaged(name)
            || module.globals.contains(name)
            || self.universe.writes.rebound(self.file, name)
        {
            return None;
        }
        let Some(bindings) = module.suite.names.get(name) else {
            return if self.scopes.bare.complete() {
                Some(Bound::Nothing)
            } else {
                stdlib::builtin(name).then_some(Bound::Hidden)
            };
        };
        if module
            .class(name)
            .is_some_and(|class| class_decorators::binds_class(self.universe, self.file, class))
        {
            return Some(Bound::Class);
        }
        let names = bindings.iter().map(|binding| match binding.value {
            Value::Import { module, member } => Some(Imported {
                module: module.to_owned(),
                member: member.map(str::to_owned),
            }),
            _ => None,
        });
        Some(Bound::Imports(names.collect::<Option<_>>()?, false))
    }

    fn imports(
        &self,
        names: &[Imported],
        head: &str,
        tail: &[&str],
        in_function: bool,
    ) -> Option<Rules> {
        let mut lasts = BTreeSet::new();
        let mut outside = true;
        let mut held = false;
        for name in names {
            let mut module: String = name.module.split_whitespace().collect();
            // `import a.b` binds `a`; `a.b.f()` names the module `a.b`.
            if name.member.is_none() && tail.len() > 1 {
                module.push('.');
                module.push_str(&tail[..tail.len() - 1].join("."));
            }
            let writes = &self.universe.writes;
            if name
                .member
                .as_deref()
                .is_some_and(|member| writes.outside_rebound(&module, member))
                || tail.split_last().is_some_and(|(last, prefix)| {
                    if let Some(member) = &name.member {
                        let mut owner = format!("{module}.{member}");
                        if !prefix.is_empty() {
                            owner.push('.');
                            owner.push_str(&prefix.join("."));
                        }
                        writes.outside_rebound(&owner, last)
                    } else {
                        writes.outside_rebound(&module, last)
                    }
                })
            {
                return None;
            }
            let modules = match self.modules {
                Some(modules)
                    if !module.starts_with('.')
                        && !modules.held(self.universe.paths, self.file, &module)
                        && !name.member.as_deref().is_some_and(|member| {
                            modules.held(
                                self.universe.paths,
                                self.file,
                                &format!("{module}.{member}"),
                            )
                        }) =>
                {
                    modules
                }
                _ => {
                    held = true;
                    continue;
                }
            };
            outside &= stdlib::module(top(&module)) && !modules.tops.contains(top(&module));
            lasts.extend(module.rsplit('.').next().map(str::to_owned));
        }
        if held {
            return (tail.is_empty() && lasts.is_empty())
                .then(|| self.other_file(names, head, in_function))
                .flatten();
        }
        Some(if outside {
            Rules::Outside
        } else {
            Rules::Elsewhere(lasts)
        })
    }

    /// Every import names another file; a function of this file is not what the call reads.
    fn other_file(&self, names: &[Imported], text: &str, in_function: bool) -> Option<Rules> {
        // A function of this file that no module-level `def` binds is out of reach of any import.
        let module = &self.universe.modules[self.file];
        let own = in_function && module.suite.names.contains_key(text);
        if !own {
            return Some(Rules::OtherFile(false));
        }
        let mut back = false;
        for name in names {
            let member = name.member.as_deref()?;
            let absolute = import_path(self.file, &name.module)?;
            let super::Route::File(file) = self.universe.import_route(&absolute) else {
                back = true;
                continue;
            };
            if file == self.file {
                return None;
            }
            if names.len() == 1 {
                if let Some(def) =
                    Exports::returns_to(self.universe, self.file, &name.module, member, text)
                {
                    return Some(Rules::SameFile(def));
                }
            }
            back |= !self
                .universe
                .modules
                .get(file.as_str())
                .and_then(|module| module.unique(member))
                .is_some_and(|b| matches!(b.value, Value::Function(_) | Value::Class(_)));
        }
        Some(Rules::OtherFile(back))
    }
}

fn region_binds(file: &ParsedFile, region: Node<'_>, call: Node<'_>, name: &str) -> bool {
    if region.kind() == "lambda"
        && region.child_by_field_name("body").is_some_and(|body| {
            body.byte_range().contains(&call.start_byte())
                && crate::resolution::python::local_names::extract::binds_walrus(
                    body,
                    file.source.as_bytes(),
                    name,
                )
        })
    {
        return true;
    }
    let mut cursor = region.walk();
    let mut parts = region.children(&mut cursor);
    parts.any(|part| {
        let names = match part.kind() {
            "lambda_parameters" => Some(part),
            "for_in_clause" => part.child_by_field_name("left"),
            _ => None,
        };
        names.is_some_and(|names| has_identifier(file, names, name))
    })
}

fn has_identifier(file: &ParsedFile, node: Node<'_>, name: &str) -> bool {
    let mut cursor = node.walk();
    (node.kind() == "identifier" && file.node_text(&node) == name)
        || node
            .named_children(&mut cursor)
            .any(|child| has_identifier(file, child, name))
}

fn module_name(file: &str) -> &str {
    let stem = file.strip_suffix(".py").unwrap_or(file);
    let stem = stem.strip_suffix("/__init__").unwrap_or(stem);
    stem.rsplit('/').next().unwrap_or(stem)
}

impl CallGraph {
    pub(crate) fn admit_python_name_read<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if outcome.resolved.is_empty()
            || Language::from_path(&site.caller.file) != Some(Language::Python)
            || crate::resolution::python::bare_import::hook_off()
        {
            return outcome;
        }
        let caller = &site.caller.file;
        let guessed = |kind| {
            matches!(
                kind,
                ResolutionKind::FreeSingle
                    | ResolutionKind::FreeMulti
                    | ResolutionKind::LocalDef
                    | ResolutionKind::ImportQualified
            )
        };
        if site.origin == CallSiteOrigin::IndirectResolution {
            if !classify_file(caller).is_test {
                for callee in &mut outcome.resolved {
                    if callee.kind == ResolutionKind::FreeSingle
                        && classify_file(&callee.target.file).is_test
                    {
                        callee.confidence = ResolutionConfidence::NameOnly;
                    }
                }
            }
            return outcome;
        }
        let Some(rules) = self.python_constructors.name_reads.get(site) else {
            return outcome;
        };
        let mut possible = false;
        outcome.resolved.retain(|callee| match rules {
            Rules::NoFunction | Rules::Outside => {
                !(guessed(callee.kind) || callee.kind == ResolutionKind::ImportMember)
            }
            _ if !guessed(callee.kind) => true,
            Rules::LikelyBuiltin => {
                possible = true;
                true
            }
            Rules::Elsewhere(lasts) => {
                possible = true;
                &callee.target.file != caller && lasts.contains(module_name(&callee.target.file))
            }
            Rules::OtherFile(back) => {
                let own = &callee.target.file == caller;
                possible |= own && *back;
                !own || *back
            }
            Rules::SameFile(def) => &callee.target.file != caller || callee.target == def,
        });
        if possible {
            for callee in &mut outcome.resolved {
                callee.confidence = ResolutionConfidence::NameOnly;
            }
        }
        if outcome.resolved.is_empty() {
            outcome.drop = Some(match rules {
                Rules::NoFunction => DropReason::UnknownName,
                _ => DropReason::ImportExternal,
            });
        }
        outcome
    }
}
