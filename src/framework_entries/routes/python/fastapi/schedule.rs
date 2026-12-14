//! Follow only module-body imports from a FastAPI entry.
use super::{
    normalized,
    publication::{
        evidence::{write_owner, ReplayEvidence},
        Trigger,
    },
    site, sites,
    snapshots::{allocation_target, ModuleReplay, Replay, Snapshots},
    ParsedFile, PythonBindings,
};
use crate::framework_entries::routes::receivers::{
    import_items, python_scope, source_path, write_targets, ModuleLocation,
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

const MAX_IMPORT_DEPTH: usize = 64;
const MAX_REPLAY_STEPS: usize = 262_144;

#[derive(Clone, Copy)]
enum Event<'a> {
    Import(Node<'a>),
    Allocate(Node<'a>),
    Write {
        owner: Node<'a>,
        node: Node<'a>,
        kind: Trigger,
    },
    Site(Node<'a>, usize),
}

impl<'a> Event<'a> {
    fn node(self) -> Node<'a> {
        match self {
            Self::Import(node)
            | Self::Allocate(node)
            | Self::Site(node, _)
            | Self::Write { node, .. } => node,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Complete,
    Uncertain,
    Cutoff,
}

pub(super) struct Plan<'a> {
    publication: bool,
    events: BTreeMap<&'a str, Vec<Event<'a>>>,
    package_path_writes: BTreeSet<&'a str>,
    witnesses: BTreeSet<&'a str>,
    remaining: usize,
}

impl<'a> Plan<'a> {
    pub(super) fn new(bindings: &'a PythonBindings<'a>, publication: bool) -> Self {
        let witnesses = bindings
            .python_paths()
            .flat_map(|path| path.strip_suffix(".py").unwrap_or(path).split('/'))
            .collect();
        let mut package_path_writes = BTreeSet::new();
        let events =
            bindings
                .files
                .iter()
                .map(|(&path, &file)| {
                    let mut events: Vec<_> = sites(bindings, file)
                        .map(|(node, ordinal)| Event::Site(node, ordinal))
                        .collect();
                    events.extend(bindings.nodes(path).iter().filter_map(
                        |&node| match node.kind() {
                            "import_statement" | "import_from_statement"
                                if executes_in_module(node) =>
                            {
                                Some(Event::Import(node))
                            }
                            "call" if allocation_target(node).is_some() => {
                                Some(Event::Allocate(node))
                            }
                            _ => None,
                        },
                    ));
                    events.extend(
                        bindings
                            .nodes(path)
                            .iter()
                            .filter(|node| {
                                matches!(
                                    node.kind(),
                                    "assignment" | "augmented_assignment" | "delete_statement"
                                ) && executes_in_module(**node)
                            })
                            .flat_map(|&node| {
                                write_targets(node)
                                    .into_iter()
                                    .map(move |target| (node, target))
                            })
                            .filter_map(|(node, target)| {
                                let target = if target.kind() == "subscript" {
                                    target.child_by_field_name("value")?
                                } else {
                                    target
                                };
                                if path.ends_with("/__init__.py")
                                    && normalized(file.node_text(&target)) == "__path__"
                                    && python_scope(target) == file.tree.root_node()
                                {
                                    package_path_writes.insert(path);
                                }
                                write_owner(file, target, publication)
                                    .map(|(owner, kind)| Event::Write { owner, node, kind })
                            }),
                    );
                    events.sort_by_key(|event| match *event {
                        Event::Site(node, ordinal) if node.kind() == "decorator" => {
                            (node.parent().unwrap_or(node).start_byte(), ordinal)
                        }
                        Event::Site(node, _)
                        | Event::Allocate(node)
                        | Event::Write { owner: node, .. }
                        | Event::Import(node) => (node.start_byte(), 0),
                    });
                    (path, events)
                })
                .collect();
        Self {
            publication,
            events,
            package_path_writes,
            witnesses,
            remaining: MAX_REPLAY_STEPS,
        }
    }

    pub(super) fn replay_entry(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        work_limit: usize,
        scheduled: bool,
    ) -> (
        Snapshots,
        Option<ReplayEvidence>,
        BTreeMap<&'a str, Outcome>,
        bool,
    ) {
        let replay = Replay::new(work_limit, self.publication);
        let mut run = Schedule {
            bindings,
            plan: self,
            replay,
            active: BTreeSet::new(),
            outcomes: BTreeMap::new(),
            completed: BTreeSet::new(),
            base: bindings.module_base(file),
            scheduled,
        };
        let mut initial = Outcome::Complete;
        if scheduled {
            if let Some(name) = bindings.qualified_module_in_base(file, run.base) {
                initial = run.load_prefixes(&name, (file, file.tree.root_node()));
            }
        }
        let entry_pending = !run.outcomes.contains_key(file.path.as_str());
        let uncertain_initializer = entry_pending
            && initial == Outcome::Uncertain
            && run
                .outcomes
                .values()
                .any(|&outcome| outcome == Outcome::Uncertain);
        if entry_pending {
            run.replay_module(file, initial);
        }
        let (snapshots, evidence) = run.replay.into_snapshots();
        (snapshots, evidence, run.outcomes, uncertain_initializer)
    }
}

pub(super) fn executes_in_module(node: Node<'_>) -> bool {
    !std::iter::successors(node.parent(), |parent| parent.parent())
        .any(|parent| matches!(parent.kind(), "function_definition" | "lambda"))
}

struct Schedule<'a, 'p> {
    bindings: &'p PythonBindings<'a>,
    plan: &'p mut Plan<'a>,
    replay: Replay,
    active: BTreeSet<&'a str>,
    outcomes: BTreeMap<&'a str, Outcome>,
    completed: BTreeSet<&'a str>,
    base: &'a str,
    scheduled: bool,
}

impl<'a> Schedule<'a, '_> {
    fn spend(&mut self) -> bool {
        if !self.scheduled {
            return true;
        }
        let Some(remaining) = self.plan.remaining.checked_sub(1) else {
            return false;
        };
        self.plan.remaining = remaining;
        true
    }

    fn replay_module(&mut self, file: &'a ParsedFile, initial: Outcome) -> Outcome {
        use Outcome::*;
        let path = file.path.as_str();
        if let Some(&outcome) = self.outcomes.get(path) {
            return outcome;
        }
        if self.active.len() == MAX_IMPORT_DEPTH || !self.active.insert(path) {
            return Uncertain;
        }
        let mut state = ModuleReplay::default();
        let can_start = initial == Complete && !file.tree.root_node().has_error();
        let exhausted = can_start && !self.spend();
        if exhausted {
            self.entry_cutoff(
                file,
                self.plan.events[path]
                    .first()
                    .map(|event| event.node())
                    .unwrap_or_else(|| file.tree.root_node()),
            );
        }
        if !can_start || exhausted {
            state.import_failed(0, true);
        }
        for index in 0..self.plan.events[path].len() {
            let event = self.plan.events[path][index];
            if !self.spend() {
                self.entry_cutoff(file, event.node());
                state.import_failed(0, true);
            }
            match event {
                Event::Import(node) if !state.ended() => {
                    let outermost = self.replay.begin_import();
                    let outcome = self.import(file, node, state.can_import());
                    if outermost {
                        self.replay.finish_import(file, node, outcome == Complete);
                    }
                    match outcome {
                        Complete => {}
                        Uncertain => state.import_failed(node.start_byte(), false),
                        Cutoff => state.import_failed(node.start_byte(), true),
                    }
                }
                Event::Allocate(call) => {
                    self.replay.allocate(self.bindings, file, call, &mut state)
                }
                Event::Site(origin, ordinal) => self.replay.visit(
                    self.bindings,
                    file,
                    origin,
                    ordinal,
                    &self.completed,
                    &mut state,
                ),
                Event::Write { owner, node, kind } if !state.ended() => {
                    self.replay
                        .observe_write(self.bindings, file, owner, node, kind);
                    if kind == Trigger::RouteListWrite {
                        self.replay.withhold_write(self.bindings, file, owner);
                    }
                }
                Event::Import(_) | Event::Write { .. } => {}
            }
        }
        self.active.remove(path);
        let outcome = if state.ended() {
            Cutoff
        } else if state.can_import() {
            self.completed.insert(path);
            Complete
        } else {
            Uncertain
        };
        self.replay.finish(state);
        self.outcomes.insert(path, outcome);
        outcome
    }

    fn entry_cutoff(&mut self, file: &ParsedFile, node: Node<'_>) {
        if let Some(evidence) = &mut self.replay.evidence {
            evidence.cutoff(site(file, node), None);
        }
    }

    fn external(&self, name: &str) -> bool {
        name.split('.').next().is_some_and(|root| {
            !root.is_empty() && root.is_ascii() && !self.plan.witnesses.contains(root)
        })
    }

    fn import(&mut self, file: &'a ParsedFile, node: Node<'a>, can_replay: bool) -> Outcome {
        use Outcome::*;
        let repository = can_replay
            && !node.has_error()
            && self.scheduled
            && node.parent() == Some(file.tree.root_node());
        if let Some(from) = node.child_by_field_name("module_name") {
            if self.external(&source_path(file, from)) {
                return Complete;
            }
            if !repository {
                return Uncertain;
            }
            let Some(module) = self.bindings.import_module_in_base(file, from, self.base) else {
                return Uncertain;
            };
            let owner = self.bindings.module_file_in_base(&module, self.base);
            let current_package = owner.is_some_and(|owner| owner.path == file.path)
                && file.path.ends_with("/__init__.py");
            if !current_package {
                let outcome = self.load(&module, (file, node));
                if outcome != Complete {
                    return outcome;
                }
            }
            let mut members = import_items(node).peekable();
            if members.peek().is_none() {
                return Uncertain; // A repository wildcard can execute additional modules.
            }
            for (name, _) in members {
                if !self.spend() {
                    self.entry_cutoff(file, node);
                    return Cutoff;
                }
                let name = source_path(file, name);
                if let Some(owner) = owner {
                    let before = if current_package {
                        node.start_byte()
                    } else {
                        owner.tree.root_node().end_byte()
                    };
                    match self.bindings.scheduled_member(owner, &name, before) {
                        Ok(true) => continue,
                        Ok(false) => {}
                        Err(()) => return Uncertain,
                    }
                }
                let outcome = self.load(&format!("{module}.{name}"), (file, node));
                if outcome != Complete {
                    return outcome;
                }
            }
            return Complete;
        }

        let mut items = import_items(node).peekable();
        if items.peek().is_none() {
            return Uncertain;
        }
        for (name, _) in items {
            let name = source_path(file, name);
            if self.external(&name) {
                continue;
            }
            if !repository {
                return Uncertain;
            }
            let outcome = self.load(&name, (file, node));
            if outcome != Complete {
                return outcome;
            }
        }
        Complete
    }

    fn load_prefixes(&mut self, module: &str, source: (&ParsedFile, Node<'_>)) -> Outcome {
        for (end, _) in module.match_indices('.') {
            let outcome = self.load_one(&module[..end], true, source);
            if outcome != Outcome::Complete {
                return outcome;
            }
        }
        Outcome::Complete
    }

    fn load(&mut self, module: &str, source: (&ParsedFile, Node<'_>)) -> Outcome {
        match self.load_prefixes(module, source) {
            Outcome::Complete => self.load_one(module, false, source),
            blocked => blocked,
        }
    }

    fn load_one(&mut self, module: &str, prefix: bool, source: (&ParsedFile, Node<'_>)) -> Outcome {
        use ModuleLocation::*;
        use Outcome::*;
        if !self.spend() {
            self.entry_cutoff(source.0, source.1);
            return Cutoff;
        }
        match self.bindings.module_location_in_base(module, self.base) {
            Namespace => Complete,
            File(path) if !prefix || path.ends_with("/__init__.py") => {
                if prefix && self.plan.package_path_writes.contains(path) {
                    return Uncertain;
                }
                let Some(&target) = self.bindings.files.get(path) else {
                    return Uncertain;
                };
                // Receiver and escape evidence also has to resolve the module from this base.
                if target.tree.root_node().has_error()
                    || self.bindings.module_base(target) != self.base
                    || self
                        .bindings
                        .qualified_module_in_base(target, self.base)
                        .as_deref()
                        != Some(module)
                {
                    return Uncertain;
                }
                if prefix && self.active.contains(path) {
                    Complete // Importing a submodule does not re-enter its active package.
                } else {
                    self.replay_module(target, Complete)
                }
            }
            _ => Uncertain,
        }
    }
}
