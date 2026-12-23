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

use super::accessors::{accessor_decorator, function_id, Accessor};
use super::class_lineage::Lineage;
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
    ReceiverClassifier, ReceiverCtx, ReceiverRecovery, ReceiverRecoveryConfig, ResolutionConfidence,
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
        let bases = language.class_base_names(&self.node, &self.parsed.source);
        bases.is_empty() && !self.has_header_keyword()
    }

    /// `metaclass=M` or `**kw` in the header: more than the bases decides what the class holds.
    fn has_header_keyword(&self) -> bool {
        self.node
            .child_by_field_name("superclasses")
            .is_some_and(|header| {
                let mut cursor = header.walk();
                let found = header
                    .named_children(&mut cursor)
                    .any(|item| matches!(item.kind(), "keyword_argument" | "dictionary_splat"));
                found
            })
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
/// With the length of the chain of copies that led here: what is left of [`MAX_DEPTH`] is part of
/// the question, else the answer would depend on which access asked first.
type DepthKey = (SlotKey, usize);

struct Resolver<'a> {
    graph: &'a CallGraph,
    files: &'a BTreeMap<String, ParsedFile>,
    classifier: Box<dyn ReceiverClassifier>,
    proven_types: BTreeMap<String, BTreeSet<String>>,
    /// The getters an unknown receiver can reach, by name.
    fanout: BTreeMap<&'a str, BTreeSet<&'a FunctionId>>,
    lineage: OnceCell<Lineage<'a>>,
    slots: RefCell<BTreeMap<DepthKey, Slot>>,
    /// The bindings of a name in a function, by the id of its node.
    bindings: RefCell<BTreeMap<(usize, String), Rc<Vec<PythonBinding>>>>,
    /// Answers of [`Resolver::held`]; `true` for a class reached through an import.
    held: RefCell<BTreeMap<(DepthKey, bool), Held>>,
}

impl CallGraph {
    /// Record the accessor reads and writes of every Python function. Whole-program derived;
    /// `python_accessors` and `property_getters` must be complete.
    pub(crate) fn apply_python_attribute_accesses(&mut self, files: &BTreeMap<String, ParsedFile>) {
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
        let names = self.accessor_names();
        let names: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        let mut found = Found::default();
        if names.is_empty() {
            return found;
        }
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

    /// The names of all accessors, those under an `if` or a `try` of a class body included, and the
    /// second names a class body gives them: `coords = tuple`.
    fn accessor_names(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for (path, parsed) in self.files {
            if parsed.language != Language::Python {
                continue;
            }
            for function in parsed.all_functions() {
                let Some(id) = function_id(path, parsed, &function) else {
                    continue;
                };
                if accessor_decorator(parsed, &function, &id.name).is_some() {
                    names.extend(second_names(parsed, function, &id.name));
                    names.insert(id.name);
                }
            }
        }
        names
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
        found.settled += usize::from(settled && access.role == Role::Read && !access.in_target);
        let skipped_target = write.is_some() || access.in_target;
        found.store_skips +=
            usize::from(skipped_target && !recorded && self.fanout.contains_key(name));
    }

    /// The class of the receiver, by the evidence method calls use. An outer function lends its
    /// evidence as long as nothing in between binds the name. The evidence is about one binding:
    /// where another one can reach the access, no edge is Exact.
    fn receiver(&self, path: &'a str, parsed: &'a ParsedFile, node: Node<'a>) -> Receiver<'a> {
        let object = node.child_by_field_name("object");
        // The grammar reads the target `*o.x` as the attribute `x` of `*o`.
        let object = object.and_then(|object| match object.kind() {
            "list_splat" => object.named_child(0),
            _ => Some(object),
        });
        let Some(object) = object.filter(|object| object.kind() == "identifier") else {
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
                    // A formal holds its class from the start, a local has the one binding that
                    // gives it.
                    let local = !formal && !matches!(name, "self" | "cls");
                    let others = bindings.iter().filter(|one| local || !one.declares());
                    let others = parsed.python_bindings_reaching(others, node, scope, below);
                    let rebound = others > usize::from(local);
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
            Some(recovered)
                if recovered.recovery == ReceiverRecovery::TypedParam
                    && bound_in_class_around(parsed, scope, &recovered.static_type) =>
            {
                Some(Receiver::Unknown)
            }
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
        // A `__getattribute__` runs before the getter and need not call it.
        let hooked = role == Accessor::Getter
            && !on_class
            && !chosen.functions.is_empty()
            && self.is_hooked(class, "__getattribute__");
        let unsure = hooked || matches!(receiver, Receiver::Rebound(_));
        chosen.open |= unsure;
        chosen.exact = slot.objects.len() == 1 && !slot.maybe_unbound && !unsure;
        chosen
    }

    /// What an object of the class finds under `name`: in the class, else in its one same-file
    /// base, as a method call does.
    fn held(&self, class: &Class<'a>, name: &str, depth: usize) -> Held {
        let key = ((class.slot_key(name), depth), class.imported);
        if let Some(held) = self.held.borrow().get(&key) {
            return held.clone();
        }
        let held = self.read_held(class, name, depth);
        // A lookup hook can answer where the class does not, `__getattribute__` even where it does.
        let hooks: &[&str] = match &held {
            Held::Nothing => &["__getattribute__", "__getattr__"],
            Held::Slot(slot) if slot.objects.iter().all(|object| *object == Object::Plain) => {
                &["__getattribute__"]
            }
            _ => &[],
        };
        let hooked = hooks.iter().any(|hook| self.is_hooked(class, hook));
        let held = if hooked { Held::Open } else { held };
        self.held.borrow_mut().insert(key, held.clone());
        held
    }

    /// Whether the class or a base that is followed defines `hook`.
    fn is_hooked(&self, class: &Class<'a>, hook: &str) -> bool {
        let mut current = Some(class.clone());
        for _ in 0..MAX_DEPTH {
            let Some(class) = current else {
                return false;
            };
            if !self.slot(&class, hook, 0).objects.is_empty() {
                return true;
            }
            current = self.one_base(&class);
        }
        false
    }

    fn read_held(&self, class: &Class<'a>, name: &str, depth: usize) -> Held {
        let mut own = self.slot(class, name, depth);
        if own.objects.is_empty() && !own.unread_slots {
            return self.above(class, name, depth, own.annotated);
        }
        // A branch that leaves the name unbound uncovers the base.
        if own.maybe_unbound {
            match self.above(class, name, depth, own.annotated) {
                Held::Slot(base) => {
                    own.objects.extend(base.objects);
                    own.maybe_unbound = base.maybe_unbound || own.unread_slots;
                }
                Held::Nothing if own.annotated => own.maybe_unbound = false,
                _ => {}
            }
        }
        if own.objects.is_empty() {
            return Held::Open;
        }
        Held::Slot(own)
    }

    /// What the bases hold under a name that the class itself does not bind.
    fn above(&self, class: &Class<'a>, name: &str, depth: usize, annotated: bool) -> Held {
        let mut field = annotated || stores_on_self(class.parsed, class.node, name);
        if class.is_root() {
            return Held::Nothing;
        }
        let mut current = class.clone();
        let mut keyword = false;
        for step in 0..MAX_DEPTH {
            if current.is_root() && !keyword {
                // Every base up to the root is read, and none binds the name.
                return if field { Held::Nothing } else { Held::Open };
            }
            keyword |= current.has_header_keyword();
            let Some(base) = self.one_base(&current) else {
                break;
            };
            let slot = self.slot(&base, name, depth);
            if slot.listed && !keyword {
                return Held::Nothing;
            }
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
        if annotated {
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
        let key = (class.slot_key(name), depth);
        if let Some(slot) = self.slots.borrow().get(&key) {
            return slot.clone();
        }
        let inherited = |owner: &str, name: &str| {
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
        let lineage = self.lineage();
        let above = |class: &Class<'_>| {
            let start = class.node.start_byte();
            lineage.above(class.path, start, &class.owner)
        };
        // An implementer of a `Protocol` need not name it.
        let related = class
            .map(|class| (class, above(class)))
            .filter(|(_, above)| !above.is_protocol);
        let kept = getters.iter().filter(|getter| {
            related.as_ref().is_none_or(|(class, above)| {
                let (owner, span) = (
                    self.graph.method_owners.get(**getter),
                    self.graph.method_class_span.get(**getter),
                );
                owner.zip(span).is_some_and(|(owner, (start, _))| {
                    let owner_above = lineage.above(&getter.file, *start, owner);
                    owner_above.can_be(class.path, &class.owner)
                        || chosen.from_above && above.can_be(&getter.file, owner)
                })
            })
        });
        (kept.map(|getter| (*getter).clone()).collect(), false)
    }

    fn lineage(&self) -> &Lineage<'a> {
        self.lineage.get_or_init(|| Lineage::new(self.files))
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

/// Whether the class body that `function` stands in binds the first name of `class`. The
/// annotations of a method run there.
fn bound_in_class_around(parsed: &ParsedFile, function: Node<'_>, class: &str) -> bool {
    let name = class.split('.').next().unwrap_or(class);
    let mut body = function;
    while let Some(parent) = body.parent() {
        match parent.kind() {
            "function_definition" => return false,
            "class_definition" => return !parsed.python_bindings(body, name).is_empty(),
            _ => body = parent,
        }
    }
    false
}

/// The names that `other = name` in the block of `definition` gives.
fn second_names(parsed: &ParsedFile, definition: Node<'_>, name: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut next = definition.next_named_sibling();
    while let Some(statement) = next {
        next = statement.next_named_sibling();
        let mut value = statement.named_child(0);
        let mut targets = Vec::new();
        while let Some(assignment) = value.filter(|value| value.kind() == "assignment") {
            targets.extend(assignment.child_by_field_name("left"));
            value = assignment.child_by_field_name("right");
        }
        if value.is_some_and(|value| parsed.node_text(&value) == name) {
            let plain = targets
                .iter()
                .filter(|target| target.kind() == "identifier");
            names.extend(plain.map(|target| parsed.node_text(target).to_string()));
        }
    }
    names
}
