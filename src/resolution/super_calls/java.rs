//! Java superclass and superinterface candidates.

mod names;
mod platform;
mod signatures;

use super::{identity, Budget, Found, SuperSite};
use crate::ast::java::{is_read, is_type, JavaAccess, JavaMethod};
use crate::ast::ParsedFile;
use crate::languages::Language;
use signatures::{Bindings, Signature};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy)]
struct Type<'a> {
    file: &'a str,
    parsed: &'a ParsedFile,
    node: Node<'a>,
}

type TypeKey<'a> = (&'a str, usize);

impl<'a> Type<'a> {
    fn key(self) -> TypeKey<'a> {
        (self.file, self.node.id())
    }

    fn is_interface(self) -> bool {
        self.node.kind() == "interface_declaration"
    }

    fn top_level(self) -> TypeKey<'a> {
        let node = std::iter::successors(Some(self.node), |n| n.parent())
            .filter(|n| is_type(*n))
            .last()
            .unwrap_or(self.node);
        (self.file, node.id())
    }
}

#[derive(Clone)]
enum Name<'a> {
    Type(Type<'a>, bool),
    Object,
    /// The full name; empty for a type of the platform that is not known for certain.
    Platform(String),
    Missing,
    Unknown,
}

impl Name<'_> {
    fn only_if(self, certain: bool) -> Self {
        match self {
            Self::Type(at, one) => Self::Type(at, one && certain),
            Self::Platform(_) if !certain => Self::Platform(String::new()),
            Self::Missing | Self::Object if !certain => Self::Unknown,
            _ => self,
        }
    }
}

struct Lookup<'a> {
    budget: Budget,
    members: BTreeMap<(TypeKey<'a>, &'a str), Name<'a>>,
}

pub(super) struct Reader<'a> {
    files: &'a BTreeMap<String, ParsedFile>,
    types: BTreeMap<String, BTreeMap<&'a str, Vec<&'a str>>>,
}

struct Wanted<'a> {
    class: Type<'a>,
    name: &'a str,
    arguments: usize,
    explicit_type_arguments: bool,
    forwarded: Option<Signature<'a>>,
}

struct Candidate<'a> {
    owner: Type<'a>,
    method: JavaMethod<'a>,
    signature: Option<Signature<'a>>,
    class_path: bool,
}

enum InterfaceStep<'a> {
    Enter(Name<'a>),
    Exit(TypeKey<'a>),
}

struct Candidates<'a> {
    methods: Vec<Candidate<'a>>,
    parents: BTreeMap<TypeKey<'a>, Vec<TypeKey<'a>>>,
    order: Vec<TypeKey<'a>>,
    /// Every ancestor up to `Object` is read.
    complete: bool,
    unresolved: bool,
    object_competes: bool,
}

impl<'a> Reader<'a> {
    pub(super) fn new(files: &'a BTreeMap<String, ParsedFile>) -> Self {
        let mut types: BTreeMap<String, BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
        for (file, parsed) in files.iter().filter(|(_, p)| p.language == Language::Java) {
            let package = types.entry(parsed.java_package()).or_default();
            for name in parsed.java_top_types().filter_map(|t| parsed.java_name(t)) {
                package.entry(name).or_default().push(file);
            }
        }
        Self { files, types }
    }

    pub(super) fn read(
        &self,
        file: &'a str,
        parsed: &'a ParsedFile,
        node: Node<'a>,
    ) -> Option<SuperSite> {
        let call = parsed.java_super_call(node)?;
        let class = Type {
            file,
            parsed,
            node: call.class,
        };
        let mut lookup = Lookup {
            budget: Budget::new(),
            members: BTreeMap::new(),
        };
        let explicit_type_arguments = node.child_by_field_name("type_arguments").is_some();
        let of_method = call
            .method
            .filter(|_| !explicit_type_arguments)
            .and_then(|method| {
                let own = parsed
                    .java_methods(class.node, parsed.java_name(method)?)
                    .into_iter()
                    .find(|m| m.node == method)?;
                let same = own.names.len() == call.arguments.len()
                    && own.names.iter().zip(&call.arguments).all(|(name, arg)| {
                        arg.kind() == "identifier" && parsed.node_text(arg) == *name
                    });
                same.then(|| self.signature(class, &own, &Bindings::new(), &mut lookup))
                    .flatten()
            });
        let wanted = Wanted {
            class,
            name: call.name,
            arguments: call.arguments.len(),
            explicit_type_arguments,
            forwarded: of_method,
        };
        let outer = call
            .qualifier
            .and_then(|name| around(class, parsed.node_text(&name)));
        let mut found = if let Some(name) = call.qualifier.filter(|_| outer.is_none()) {
            let start = self.named(class, name, &mut lookup);
            self.collect(class, Some(start), &wanted, &mut lookup)
        } else {
            self.collect(outer.unwrap_or(class), None, &wanted, &mut lookup)
        };
        if lookup.budget.exhausted {
            found = Found::Unknown;
        }
        let own = std::iter::once(class)
            .chain(outer)
            .flat_map(|t| t.parsed.java_methods(t.node, call.name))
            .filter_map(|m| identity(parsed, m.node, file))
            .collect();
        Some(SuperSite {
            caller: call.method.and_then(|m| identity(parsed, m, file)),
            own,
            form: super::Form::SuperMethod,
            found,
        })
    }

    fn collect(
        &self,
        from: Type<'a>,
        qualified: Option<Name<'a>>,
        wanted: &Wanted<'a>,
        lookup: &mut Lookup<'a>,
    ) -> Found {
        let mut out = Candidates {
            methods: Vec::new(),
            parents: BTreeMap::new(),
            order: Vec::new(),
            complete: is_read(from.node),
            unresolved: false,
            object_competes: qualified.is_none() && object_admits(wanted.name, wanted.arguments),
        };
        let mut interfaces = Vec::new();
        let mut class = from;
        let mut class_path = out.complete;
        let mut seen = BTreeSet::from([from.key()]);
        let mut bindings = Bindings::new();
        let mut direct = true;
        let mut same_package = from.parsed.java_package() == wanted.class.parsed.java_package();
        if let Some(start) = qualified {
            interfaces.push(InterfaceStep::Enter(start));
        } else {
            while lookup.budget.step() {
                let base = self.base(class, lookup);
                let Some((next, one)) = out.read_type(base) else {
                    break;
                };
                // An anonymous class implementing an interface extends Object.
                if next.is_interface() {
                    if class.node.kind() != "object_creation_expression" {
                        out.unread();
                    }
                    break;
                }
                if !seen.insert(next.key()) {
                    return Found::Unknown;
                }
                class_path &= one && is_read(next.node);
                if one {
                    out.parents.entry(class.key()).or_default().push(next.key());
                }
                bindings = signatures::forward(class, next, &bindings);
                class = next;
                out.order.push(class.key());
                same_package &= class.parsed.java_package() == wanted.class.parsed.java_package();
                self.add_methods(
                    &mut out,
                    class,
                    wanted,
                    &bindings,
                    class_path,
                    direct,
                    same_package,
                    lookup,
                );
                interfaces.extend(
                    self.interfaces(class, lookup)
                        .into_iter()
                        .map(InterfaceStep::Enter),
                );
                direct = false;
            }
        }
        let mut active = BTreeSet::new();
        let mut postorder = Vec::new();
        while let Some(step) = interfaces.pop() {
            let name = match step {
                InterfaceStep::Enter(name) => name,
                InterfaceStep::Exit(key) => {
                    active.remove(&key);
                    postorder.push(key);
                    continue;
                }
            };
            if !lookup.budget.step() {
                return Found::Unknown;
            }
            let Some((at, _)) = out.read_type(name) else {
                continue;
            };
            if !at.is_interface() {
                out.unread();
                continue;
            }
            if active.contains(&at.key()) {
                return Found::Unknown;
            }
            if !seen.insert(at.key()) {
                continue;
            }
            active.insert(at.key());
            interfaces.push(InterfaceStep::Exit(at.key()));
            self.add_methods(
                &mut out,
                at,
                wanted,
                &Bindings::new(),
                false,
                false,
                false,
                lookup,
            );
            let parents = self.interfaces(at, lookup);
            out.parents.insert(
                at.key(),
                parents
                    .iter()
                    .filter_map(|p| match p {
                        Name::Type(parent, true) => Some(parent.key()),
                        _ => None,
                    })
                    .collect(),
            );
            interfaces.extend(parents.into_iter().map(InterfaceStep::Enter));
        }
        out.order.extend(postorder.into_iter().rev());
        out.finish(wanted, &mut lookup.budget)
    }

    fn interfaces(&self, at: Type<'a>, lookup: &mut Lookup<'a>) -> Vec<Name<'a>> {
        at.parsed
            .java_interfaces(at.node)
            .into_iter()
            .map(|name| self.named(at, name, lookup))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn add_methods(
        &self,
        out: &mut Candidates<'a>,
        owner: Type<'a>,
        wanted: &Wanted<'a>,
        bindings: &Bindings<'a>,
        class_path: bool,
        direct: bool,
        same_package: bool,
        lookup: &mut Lookup<'a>,
    ) {
        for method in owner.parsed.java_methods(owner.node, wanted.name) {
            if !lookup.budget.step() {
                return;
            }
            let accessible = match method.access {
                JavaAccess::Inherited => true,
                JavaAccess::Package => same_package,
                JavaAccess::Private => direct && owner.top_level() == wanted.class.top_level(),
            };
            if accessible && !(owner.is_interface() && method.is_static) {
                let signature = self.signature(owner, &method, bindings, lookup);
                out.methods.push(Candidate {
                    owner,
                    method,
                    signature,
                    class_path,
                });
            }
        }
    }

    fn base(&self, at: Type<'a>, lookup: &mut Lookup<'a>) -> Name<'a> {
        match at.node.kind() {
            "enum_constant" => std::iter::successors(at.node.parent(), |n| n.parent())
                .find(|n| n.kind() == "enum_declaration")
                .map_or(Name::Unknown, |node| Name::Type(Type { node, ..at }, true)),
            "enum_declaration" => Name::Platform("java.lang.Enum".into()),
            "record_declaration" => Name::Platform("java.lang.Record".into()),
            _ => at
                .parsed
                .java_base(at.node)
                .map_or(Name::Object, |name| self.named(at, name, lookup)),
        }
    }
}

impl<'a> Candidates<'a> {
    fn unread(&mut self) {
        self.complete = false;
        self.unresolved = true;
    }

    fn read_type(&mut self, name: Name<'a>) -> Option<(Type<'a>, bool)> {
        match name {
            Name::Type(at, sure) => {
                if !sure || !is_read(at.node) {
                    self.unread();
                }
                Some((at, sure))
            }
            Name::Platform(_) => {
                self.complete = false;
                None
            }
            Name::Object | Name::Missing => None,
            Name::Unknown => {
                self.unread();
                None
            }
        }
    }

    fn finish(self, wanted: &Wanted<'a>, budget: &mut Budget) -> Found {
        let remaining: Vec<_> = self
            .remaining(budget)
            .into_iter()
            .filter(|m| m.method.admits(wanted.arguments))
            .collect();
        if wanted.arguments == 0 && !wanted.explicit_type_arguments {
            if let Some(nearest) = remaining
                .iter()
                .find(|m| m.class_path && m.method.types.is_empty())
            {
                return targets(&[nearest], true, false);
            }
        }
        if let Some(signature) = &wanted.forwarded {
            let mut matches = remaining
                .iter()
                .copied()
                .filter(|m| !m.method.variadic && m.signature.as_ref() == Some(signature));
            if let Some(only) = matches.next() {
                // Another spelling in a nearer declaration may be an override.
                let nearer_class = self
                    .methods
                    .iter()
                    .take_while(|m| m.owner.key() != only.owner.key())
                    .any(|m| !m.owner.is_interface() && m.method.admits(wanted.arguments));
                if matches.next().is_none()
                    && !nearer_class
                    && (only.class_path
                        || self.complete
                            && !self.object_competes
                            && remaining[0].owner.key() == only.owner.key())
                {
                    return targets(&[only], true, false);
                }
            }
        }
        let certain = self.complete && remaining.len() == 1 && !self.object_competes;
        targets(&remaining, certain, self.unresolved)
    }

    /// Visit each type before its parents. Carry the signatures it hides up each known edge.
    fn remaining(&self, budget: &mut Budget) -> Vec<&Candidate<'a>> {
        let mut by_type: BTreeMap<TypeKey<'a>, Vec<&Candidate<'a>>> = BTreeMap::new();
        for method in &self.methods {
            by_type.entry(method.owner.key()).or_default().push(method);
        }
        let mut hidden: BTreeMap<TypeKey<'a>, BTreeSet<&Signature<'a>>> = BTreeMap::new();
        let mut class_signatures = BTreeSet::new();
        let mut remaining = Vec::new();
        for at in &self.order {
            let mut inherited = hidden.remove(at).unwrap_or_default();
            let methods = by_type.remove(at).unwrap_or_default();
            remaining.extend(methods.iter().copied().filter(|method| {
                !method.signature.as_ref().is_some_and(|signature| {
                    inherited.contains(signature)
                        || method.owner.is_interface() && class_signatures.contains(signature)
                })
            }));
            for method in methods {
                if let Some(signature) = &method.signature {
                    if method.method.access != JavaAccess::Private {
                        inherited.insert(signature);
                        if method.class_path {
                            class_signatures.insert(signature);
                        }
                    }
                }
            }
            if !inherited.is_empty() {
                for parent in self.parents.get(at).into_iter().flatten() {
                    if !budget.step() {
                        return Vec::new();
                    }
                    hidden.entry(*parent).or_default().extend(&inherited);
                }
            }
        }
        remaining
    }
}

fn targets(methods: &[&Candidate<'_>], certain: bool, unresolved: bool) -> Found {
    let mut targets = Vec::new();
    for m in methods.iter().filter(|m| m.method.callable) {
        let Some(id) = identity(m.owner.parsed, m.method.node, m.owner.file) else {
            return Found::Unknown;
        };
        if !targets.contains(&id) {
            targets.push(id);
        }
    }
    if targets.is_empty() {
        if unresolved && methods.is_empty() {
            Found::Unknown
        } else {
            Found::Nothing
        }
    } else {
        Found::Methods { targets, certain }
    }
}

fn around<'a>(class: Type<'a>, name: &str) -> Option<Type<'a>> {
    std::iter::successors(Some(class.node), |n| n.parent())
        .find(|n| {
            is_type(*n)
                && n.kind() != "interface_declaration"
                && class.parsed.java_name(*n) == Some(name)
        })
        .map(|node| Type { node, ..class })
}

fn object_admits(name: &str, arguments: usize) -> bool {
    match name {
        "clone" | "finalize" | "getClass" | "hashCode" | "notify" | "notifyAll" | "toString" => {
            arguments == 0
        }
        "equals" => arguments == 1,
        "wait" => arguments <= 2,
        _ => false,
    }
}
