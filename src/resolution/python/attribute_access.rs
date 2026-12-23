//! Which accessor a Python attribute access runs (#1133 step 2).
//!
//! `o.x` runs the getter `x` of the class of `o`, `o.x = v` its setter and `del o.x` its deleter.
//! The class comes from the evidence method calls use: `self` in an instance method, an annotated
//! formal, a constructed local. The accessor is what the class holds under the name, or its one
//! base in the same file ([`super::class_slots`]). One possible function is Exact, several are
//! NameOnly. A class known to hold no accessor of the role settles the access without an edge.
//!
//! A receiver of unknown class keeps the older rule for a plain read: every `@property`/
//! `@cached_property` of the name, NameOnly, at most three. It is never extended here: a write, a
//! read inside an assignment target and a called attribute need a known class.

use super::accessors::{function_id, Accessor};
use super::class_lineage::{base_names, names_reached, Lineage};
use super::class_slots::{stores_on_self, Object, Part, Slot, SlotReader};
use crate::ast::python::scopes::PythonBinding;
use crate::ast::{ParsedFile, PythonAttributeAccess, PythonAttributeRole as Role};
use crate::call_graph::{
    python_imported_class_route, python_imported_receiver_types, CallGraph, ClassBaseLink,
    FunctionId, PropertyAccessKind, PropertyAccessRecord, PropertyAccessSite,
    PythonImportedClassRoute,
};
use crate::languages::Language;
use crate::resolution::{
    ReceiverClassifier, ReceiverCtx, ReceiverRecoveryConfig, ResolutionConfidence,
};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

/// More getters of one name than this are no evidence for an unknown receiver.
const FANOUT_CAP: usize = 3;
/// Longest `@Base.x.setter` and base chain followed.
const MAX_DEPTH: usize = 16;

#[derive(Clone)]
struct Class<'a> {
    path: &'a str,
    parsed: &'a ParsedFile,
    node: Node<'a>,
    owner: String,
    /// Reached through an import; its bases are not followed, as for method calls.
    imported: bool,
}

impl Class<'_> {
    fn is_root(&self) -> bool {
        let language = self.parsed.language;
        language
            .class_base_names(&self.node, &self.parsed.source)
            .is_empty()
    }

    fn slot_key(&self, name: &str) -> SlotKey {
        (self.path.to_string(), self.span(), name.to_string())
    }

    fn span(&self) -> (usize, usize) {
        (self.node.start_byte(), self.node.end_byte())
    }
}

enum Receiver<'a> {
    /// An object of the class; `true` for the `self` of the function that runs the access.
    Instance(Class<'a>, bool),
    /// The class itself: only a `classproperty` runs.
    Class(Class<'a>),
    /// `self`, but another binding of the name can reach the access.
    Rebound(Class<'a>),
    /// `self` in a class whose identity is ambiguous.
    Refused,
    Unknown,
}

/// The accessors an access runs.
#[derive(Default)]
struct Chosen {
    functions: BTreeSet<FunctionId>,
    exact: bool,
    /// The class does not settle the access: the older rule applies beside `functions`.
    open: bool,
    /// The class only annotates the name and its bases are not all known: an accessor of a class
    /// above it still runs.
    from_above: bool,
}

/// File and span of a class, a name in it.
type SlotKey = (String, (usize, usize), String);

struct Resolver<'a> {
    graph: &'a CallGraph,
    files: &'a BTreeMap<String, ParsedFile>,
    classifier: Box<dyn ReceiverClassifier>,
    proven_types: BTreeMap<String, BTreeSet<String>>,
    /// The getters an unknown receiver can reach, by name.
    fanout: BTreeMap<&'a str, BTreeSet<&'a FunctionId>>,
    lineage: OnceCell<Lineage>,
    slots: RefCell<BTreeMap<SlotKey, Slot>>,
    /// The bindings of a name in a function, by the id of its node.
    bindings: RefCell<BTreeMap<(usize, String), Rc<Vec<PythonBinding>>>>,
    /// Answers of [`Resolver::held`]; `true` for a class reached through an import.
    held: RefCell<BTreeMap<(SlotKey, bool), Held>>,
}

impl CallGraph {
    /// Record the accessor reads and writes of every Python function. Whole-program derived;
    /// `python_accessors` and `property_getters` must be complete.
    pub(crate) fn apply_python_attribute_accesses(&mut self, files: &BTreeMap<String, ParsedFile>) {
        if self.python_accessors.is_empty() {
            return;
        }
        let found = Resolver::new(self, files).run();
        self.property_accesses = found.records;
        self.property_access_fanout_skips = found.fanout_skips;
        self.property_access_store_skips = found.store_skips;
        self.property_access_settled_without_accessor = found.settled;
    }
}

#[derive(Default)]
struct Found {
    records: BTreeSet<PropertyAccessRecord>,
    fanout_skips: usize,
    store_skips: usize,
    settled: usize,
}

impl<'a> Resolver<'a> {
    fn new(graph: &'a CallGraph, files: &'a BTreeMap<String, ParsedFile>) -> Self {
        let mut fanout: BTreeMap<&str, BTreeSet<&FunctionId>> = BTreeMap::new();
        for ((_, name), getters) in &graph.property_getters {
            fanout.entry(name).or_default().extend(getters);
        }
        Resolver {
            graph,
            files,
            classifier: ReceiverRecoveryConfig::default().classifier(),
            proven_types: python_imported_receiver_types(
                &graph.import_bindings,
                &graph.indexed_files,
                &graph.clean_class_spans,
                &graph.python_inert_initializers,
            ),
            fanout,
            lineage: OnceCell::new(),
            slots: RefCell::default(),
            bindings: RefCell::default(),
            held: RefCell::default(),
        }
    }

    fn run(&self) -> Found {
        let accessors = self.graph.python_accessors.keys();
        let names: BTreeSet<&str> = accessors.map(|id| id.name.as_str()).collect();
        let mut found = Found::default();
        for (path, parsed) in self.files {
            if parsed.language != Language::Python {
                continue;
            }
            for function in parsed.all_functions() {
                let accesses = parsed.python_attribute_accesses(&function, &names);
                if accesses.is_empty() {
                    continue;
                }
                let Some(enclosing) = function_id(path, parsed, &function) else {
                    continue;
                };
                for access in accesses {
                    self.record(path, parsed, &enclosing, access, &mut found);
                }
            }
        }
        found
    }

    fn record(
        &self,
        path: &'a str,
        parsed: &'a ParsedFile,
        enclosing: &FunctionId,
        access: PythonAttributeAccess<'a>,
        found: &mut Found,
    ) {
        let node = access.node;
        let Some(attribute) = node.child_by_field_name("attribute") else {
            return;
        };
        let name = parsed.node_text(&attribute);
        let receiver = self.receiver(path, parsed, node);
        let mut add = |functions: BTreeSet<FunctionId>, exact: bool, kind| {
            let confidence = if exact {
                ResolutionConfidence::Exact
            } else {
                ResolutionConfidence::NameOnly
            };
            for accessor in functions {
                found.records.insert(PropertyAccessRecord {
                    enclosing: enclosing.clone(),
                    accessor,
                    site: PropertyAccessSite {
                        file: path.to_string(),
                        line: node.start_position().row + 1,
                        start_byte: node.start_byte(),
                        end_byte: node.end_byte(),
                    },
                    kind,
                    confidence,
                });
            }
        };
        let mut recorded = false;
        let mut settled = false;
        let mut over_cap = false;
        if matches!(access.role, Role::Read | Role::Called | Role::ReadWrite) {
            let chosen = self.choose(&receiver, name, Accessor::Getter);
            let plain = access.role == Role::Read && !access.in_target;
            let (kept, skipped) = match plain {
                true => self.older_rule(&receiver, name, &chosen),
                false => (BTreeSet::new(), false),
            };
            over_cap = skipped;
            settled = !chosen.open && chosen.functions.is_empty() && kept.is_empty();
            recorded |= !chosen.functions.is_empty();
            let kept = kept.difference(&chosen.functions).cloned().collect();
            add(chosen.functions, chosen.exact, PropertyAccessKind::Read);
            add(kept, false, PropertyAccessKind::Read);
        }
        let write = match access.role {
            Role::Write | Role::ReadWrite => Some(Accessor::Setter),
            Role::Delete => Some(Accessor::Deleter),
            Role::Read | Role::Called => None,
        };
        if let Some(role) = write {
            let chosen = self.choose(&receiver, name, role);
            recorded |= !chosen.functions.is_empty();
            add(chosen.functions, chosen.exact, PropertyAccessKind::Write);
        }
        found.fanout_skips += usize::from(over_cap);
        found.settled += usize::from(settled && access.role == Role::Read);
        let skipped_target = write.is_some() || access.in_target;
        found.store_skips +=
            usize::from(skipped_target && !recorded && self.fanout.contains_key(name));
    }

    /// The class of the receiver, by the evidence method calls use. An outer function lends its
    /// evidence as long as nothing in between binds the name. The evidence is about one binding:
    /// where another one can reach the access, no edge is Exact.
    fn receiver(&self, path: &'a str, parsed: &'a ParsedFile, node: Node<'a>) -> Receiver<'a> {
        let Some(object) = node
            .child_by_field_name("object")
            .filter(|object| object.kind() == "identifier")
        else {
            return Receiver::Unknown;
        };
        let name = parsed.node_text(&object);
        let mut own = true;
        let mut inner = node;
        for scope in parsed.python_running_scopes(node) {
            if parsed.python_bound_between(inner, scope, name) {
                return Receiver::Unknown;
            }
            let function = scope.child_by_field_name("definition").unwrap_or(scope);
            let formal = parsed.python_has_formal(&function, name);
            let bindings = self.bindings(parsed, function, name);
            if scope.kind() != "lambda" {
                let known = match name {
                    "self" => self.self_receiver(path, parsed, scope, own),
                    "cls" => self.cls_receiver(path, parsed, scope),
                    _ => self.classified_receiver(path, parsed, scope, name, node, object),
                };
                if let Some(known) = known {
                    let below = inner != node;
                    let others = parsed.python_bindings_reaching(&bindings, node, scope, below);
                    // The classifier has counted the assignments before its own site.
                    let rebound = match formal {
                        true => others > 0,
                        false => below && others > 1,
                    };
                    let shared = bindings.iter().any(PythonBinding::is_shared);
                    return match known {
                        known if !rebound && !shared => known,
                        Receiver::Instance(class, _) if name == "self" => Receiver::Rebound(class),
                        _ => Receiver::Unknown,
                    };
                }
                own = false;
            }
            if formal || !bindings.is_empty() || function.has_error() {
                return Receiver::Unknown;
            }
            inner = scope;
        }
        match self.class_named(path, parsed, name) {
            Some(class) => Receiver::Class(class),
            None => Receiver::Unknown,
        }
    }

    fn bindings(
        &self,
        parsed: &ParsedFile,
        function: Node<'_>,
        name: &str,
    ) -> Rc<Vec<PythonBinding>> {
        let mut known = self.bindings.borrow_mut();
        let found = known.entry((function.id(), name.to_string()));
        let found = found.or_insert_with(|| {
            let body = function.child_by_field_name("body");
            Rc::new(body.map_or_else(Vec::new, |body| parsed.python_bindings(body, name)))
        });
        found.clone()
    }

    fn self_receiver(
        &self,
        path: &'a str,
        parsed: &'a ParsedFile,
        scope: Node<'a>,
        own: bool,
    ) -> Option<Receiver<'a>> {
        let id = function_id(path, parsed, &scope)?;
        if !parsed.python_is_self_instance_method(&scope)
            || !self.graph.method_owners.contains_key(&id)
        {
            return None;
        }
        Some(match self.enclosing_class(path, parsed, &id) {
            Some(class) => Receiver::Instance(class, own),
            None if own => Receiver::Refused,
            None => Receiver::Unknown,
        })
    }

    fn cls_receiver(
        &self,
        path: &'a str,
        parsed: &'a ParsedFile,
        scope: Node<'a>,
    ) -> Option<Receiver<'a>> {
        if !parsed.python_is_class_method(&scope) {
            return None;
        }
        let id = function_id(path, parsed, &scope)?;
        self.enclosing_class(path, parsed, &id).map(Receiver::Class)
    }

    fn enclosing_class(
        &self,
        path: &'a str,
        parsed: &'a ParsedFile,
        method: &FunctionId,
    ) -> Option<Class<'a>> {
        if self.graph.method_class_span_ambiguous.contains(method) {
            return None;
        }
        let owner = self.graph.method_owners.get(method)?;
        let span = *self.graph.method_class_span.get(method)?;
        class_at(path, parsed, span, owner, false)
    }

    fn classified_receiver(
        &self,
        path: &'a str,
        parsed: &'a ParsedFile,
        scope: Node<'a>,
        name: &str,
        node: Node<'a>,
        object: Node<'a>,
    ) -> Option<Receiver<'a>> {
        let classified = self.classifier.classify(ReceiverCtx {
            receiver_expr: Some(object),
            qualifier: Some(name),
            fn_node: scope,
            call_line: node.start_position().row + 1,
            call_start_byte: node.start_byte(),
            parsed,
            recv_var: None,
            file_imports: self.graph.imports.get(path),
            proven_imported_receiver_types: self.proven_types.get(path),
        });
        match classified.recovered {
            Some(recovered) => Some(
                self.class_named(path, parsed, &recovered.static_type)
                    .map_or(Receiver::Unknown, |class| Receiver::Instance(class, false)),
            ),
            None => classified.materialized.then_some(Receiver::Unknown),
        }
    }

    fn class_named(&self, path: &'a str, parsed: &'a ParsedFile, name: &str) -> Option<Class<'a>> {
        let graph = self.graph;
        match python_imported_class_route(
            path,
            name,
            graph.import_bindings.get(path).map(Vec::as_slice),
            &graph.indexed_files,
            &graph.clean_class_spans,
            &graph.python_inert_initializers,
        ) {
            PythonImportedClassRoute::Proven {
                defining_file,
                owner,
            } => {
                let key = (defining_file, owner);
                let span = *graph.clean_class_spans.get(&key)?;
                let (path, parsed) = self.files.get_key_value(&key.0)?;
                class_at(path, parsed, span, &key.1, true)
            }
            PythonImportedClassRoute::NotImported => {
                let key = (path.to_string(), name.to_string());
                let span = *graph.clean_class_spans.get(&key)?;
                class_at(path, parsed, span, name, false)
            }
            PythonImportedClassRoute::Blocked => None,
        }
    }

    /// The functions the class runs for `role` under `name`.
    fn choose(&self, receiver: &Receiver<'a>, name: &str, role: Accessor) -> Chosen {
        let open = || Chosen {
            open: true,
            ..Chosen::default()
        };
        let (class, on_class) = match receiver {
            Receiver::Instance(class, _) => (class, false),
            Receiver::Rebound(class) if role == Accessor::Getter => (class, false),
            Receiver::Class(class) => (class, true),
            Receiver::Rebound(_) | Receiver::Refused | Receiver::Unknown => return open(),
        };
        if on_class && role != Accessor::Getter {
            return open();
        }
        let slot = match self.held(class, name, 0) {
            Held::Slot(slot) => slot,
            Held::Nothing if !on_class => return Chosen::default(),
            Held::Annotated if !on_class => {
                return Chosen {
                    from_above: true,
                    ..Chosen::default()
                }
            }
            Held::Nothing | Held::Annotated | Held::Open => return open(),
        };
        let mut chosen = Chosen {
            open: slot.maybe_unbound || on_class,
            ..Chosen::default()
        };
        for object in &slot.objects {
            let Object::Property {
                getter,
                setter,
                deleter,
                on_class: runs_on_class,
            } = object
            else {
                continue;
            };
            let part = match role {
                Accessor::Setter => setter,
                Accessor::Deleter => deleter,
                _ if on_class && !runs_on_class => continue,
                _ => getter,
            };
            match part {
                Part::Is(function) => {
                    chosen.functions.insert(function.clone());
                }
                Part::Unknown => chosen.open = true,
                Part::Missing => {}
            }
        }
        let rebound = matches!(receiver, Receiver::Rebound(_));
        chosen.open |= rebound;
        chosen.exact = slot.objects.len() == 1 && !slot.maybe_unbound && !rebound;
        chosen
    }

    /// What an object of the class finds under `name`: in the class, else in its one same-file
    /// base, as a method call does.
    fn held(&self, class: &Class<'a>, name: &str, depth: usize) -> Held {
        let key = (class.slot_key(name), class.imported);
        if let Some(held) = self.held.borrow().get(&key) {
            return held.clone();
        }
        let held = self.read_held(class, name, depth);
        self.held.borrow_mut().insert(key, held.clone());
        held
    }

    fn read_held(&self, class: &Class<'a>, name: &str, depth: usize) -> Held {
        let own = self.slot(class, name, depth);
        if !own.objects.is_empty() {
            return Held::Slot(own);
        }
        let mut field = own.annotated || stores_on_self(class.parsed, class.node, name);
        if class.is_root() {
            let dynamic = ["__getattr__", "__getattribute__"]
                .iter()
                .any(|hook| !self.slot(class, hook, depth).objects.is_empty());
            return if dynamic && !field {
                Held::Open
            } else {
                Held::Nothing
            };
        }
        let mut current = class.clone();
        for step in 0..MAX_DEPTH {
            if current.is_root() {
                // Every base up to the root is read, and none binds the name.
                return if field { Held::Nothing } else { Held::Open };
            }
            let Some(base) = self.one_base(&current) else {
                break;
            };
            let slot = self.slot(&base, name, depth);
            if !slot.objects.is_empty() {
                return if step == 0 && !class.imported {
                    Held::Slot(slot)
                } else {
                    Held::Open
                };
            }
            field |= stores_on_self(base.parsed, base.node, name);
            current = base;
        }
        if own.annotated {
            Held::Annotated
        } else {
            Held::Open
        }
    }

    fn one_base(&self, class: &Class<'a>) -> Option<Class<'a>> {
        let key = (class.path.to_string(), class.span());
        match self.graph.class_bases.get(&key)?.as_slice() {
            [ClassBaseLink::SameFile { span, owner }] => {
                class_at(class.path, class.parsed, *span, owner, class.imported)
            }
            _ => None,
        }
    }

    fn slot(&self, class: &Class<'a>, name: &str, depth: usize) -> Slot {
        let key = class.slot_key(name);
        if let Some(slot) = self.slots.borrow().get(&key) {
            return slot.clone();
        }
        let inherited = |owner: &str| {
            if depth >= MAX_DEPTH {
                return None;
            }
            let base = self.class_named(class.path, class.parsed, owner)?;
            match self.held(&base, name, depth + 1) {
                Held::Slot(slot) if !slot.maybe_unbound => Some(slot.objects),
                _ => None,
            }
        };
        let slot = SlotReader {
            path: class.path,
            parsed: class.parsed,
            name,
            inherited: &inherited,
        }
        .read(class.node);
        self.slots.borrow_mut().insert(key, slot.clone());
        slot
    }

    /// The getters a plain read keeps from the rule for unknown receivers, and whether the cap
    /// cut them off. A known class keeps those of its subclasses, since the object can be one, and
    /// those of the classes above it where it only annotates the name; a `Protocol` keeps all,
    /// since an implementer need not name it.
    fn older_rule(
        &self,
        receiver: &Receiver<'a>,
        name: &str,
        chosen: &Chosen,
    ) -> (BTreeSet<FunctionId>, bool) {
        let class = match receiver {
            Receiver::Refused | Receiver::Rebound(_) => return Default::default(),
            // An open `self` never fell back to other classes.
            Receiver::Instance(_, true) => return Default::default(),
            Receiver::Instance(class, false) if !chosen.open => Some(class),
            _ => None,
        };
        let Some(getters) = self.fanout.get(name) else {
            return Default::default();
        };
        if getters.len() > FANOUT_CAP {
            return (BTreeSet::new(), class.is_none());
        }
        let related = class.filter(|class| !is_protocol(class)).map(|class| {
            let lineage = self.lineage();
            let mut related = names_reached(&lineage.below, &class.owner);
            if chosen.from_above {
                related.extend(names_reached(&lineage.above, &class.owner));
            }
            related
        });
        let kept = getters.iter().filter(|getter| {
            related.as_ref().is_none_or(|related| {
                let owner = self.graph.method_owners.get(**getter);
                owner.is_some_and(|owner| related.contains(owner.as_str()))
            })
        });
        (kept.map(|getter| (*getter).clone()).collect(), false)
    }

    fn lineage(&self) -> &Lineage {
        self.lineage.get_or_init(|| {
            let mut lineage = Lineage::default();
            let python = self.files.values();
            for parsed in python.filter(|parsed| parsed.language == Language::Python) {
                lineage.collect(parsed, parsed.tree.root_node());
            }
            lineage
        })
    }
}

#[derive(Clone)]
enum Held {
    Slot(Slot),
    /// The class is known to have no accessor of the name.
    Nothing,
    /// The class only annotates the name, and a base is not known.
    Annotated,
    Open,
}

fn class_at<'a>(
    path: &'a str,
    parsed: &'a ParsedFile,
    (start, end): (usize, usize),
    owner: &str,
    imported: bool,
) -> Option<Class<'a>> {
    let root = parsed.tree.root_node();
    let mut node = root.descendant_for_byte_range(start, end)?;
    while node.kind() != "class_definition" {
        node = node.parent()?;
    }
    ((node.start_byte(), node.end_byte()) == (start, end)).then(|| Class {
        path,
        parsed,
        node,
        owner: owner.to_string(),
        imported,
    })
}

fn is_protocol(class: &Class<'_>) -> bool {
    base_names(class.parsed, class.node).contains(&"Protocol")
}
