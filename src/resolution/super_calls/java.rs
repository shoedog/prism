//! The way up from a Java class: the names after `extends` and `implements`, read by the scope
//! rules of the language over the files of the repository, and the overloads that fit a call.

use super::{identity, Found, SuperSite};
use crate::ast::java::{is_type, JavaMethod, JavaSuperCall};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeMap;
use tree_sitter::Node;

/// A way up longer than this is not followed.
const LIMIT: usize = 32;

/// The methods of `java.lang.Object`: one that a class inherits from there wins over an interface.
const OBJECT: [&str; 9] = [
    "clone",
    "equals",
    "finalize",
    "getClass",
    "hashCode",
    "notify",
    "notifyAll",
    "toString",
    "wait",
];

/// Types of `java.lang`, which need no import, that classes extend or implement.
const LANG: [&str; 14] = [
    "Appendable",
    "AutoCloseable",
    "CharSequence",
    "ClassLoader",
    "Cloneable",
    "Comparable",
    "Error",
    "Exception",
    "Iterable",
    "Number",
    "Object",
    "Runnable",
    "RuntimeException",
    "Thread",
];

#[derive(Clone, Copy)]
struct Type<'a> {
    file: &'a str,
    parsed: &'a ParsedFile,
    node: Node<'a>,
}

/// What a type name stands for.
#[derive(Clone, Copy)]
enum Name<'a> {
    /// `false`: another type of the name can come first.
    Type(Type<'a>, bool),
    /// A type of the Java platform.
    Platform,
    Unknown,
}

pub(super) struct Reader<'a> {
    files: &'a BTreeMap<String, ParsedFile>,
    /// Package, name of a type at the top of a file of it, and these files.
    types: BTreeMap<String, BTreeMap<&'a str, Vec<&'a str>>>,
}

/// The call: the name, the number of arguments and, if the calling method hands on its own
/// parameters, their types.
struct Wanted<'a> {
    file: &'a str,
    name: &'a str,
    arguments: usize,
    types: Option<Vec<&'a str>>,
}

impl<'a> Wanted<'a> {
    fn fits(&self, at: Type<'a>) -> Vec<JavaMethod<'a>> {
        let mut found = at.parsed.java_methods(at.node, self.name);
        found.retain(|m| {
            // An abstract overload blocks lookup only when its signature matches.
            let matches_signature =
                self.types.as_ref() == Some(&m.types) || self.arguments == 0 && m.types.is_empty();
            m.admits(self.arguments)
                && (!m.private || at.file == self.file)
                && (m.callable || matches_signature)
        });
        found
    }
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
        let mut holders = vec![class];
        let wanted = Wanted {
            file,
            name: call.name,
            arguments: call.arguments.len(),
            types: call
                .method
                .and_then(|method| handed_on(parsed, call.class, method, &call)),
        };
        let found = match call.qualifier {
            None => self.above(class, &wanted),
            // A class around the call, or an interface that the class implements.
            Some(name) => match around(class, parsed.node_text(&name)) {
                Some(outer) => {
                    holders.push(outer);
                    self.above(outer, &wanted)
                }
                None => match self.named(class, name, LIMIT) {
                    Name::Type(start, one) => {
                        self.default_method(start, &wanted, LIMIT).only_if(one)
                    }
                    Name::Platform => Found::Nothing,
                    Name::Unknown => Found::Unknown,
                },
            },
        };
        let own = holders
            .into_iter()
            .flat_map(|t| t.parsed.java_methods(t.node, call.name))
            .filter_map(|m| identity(parsed, m.node, file))
            .collect();
        Some(SuperSite {
            caller: call.method.and_then(|m| identity(parsed, m, file)),
            own,
            found,
        })
    }

    /// The method that a lookup above the class `from` finds.
    fn above(&self, from: Type<'a>, wanted: &Wanted<'a>) -> Found {
        let mut class = from;
        let mut sure = true;
        let mut first: Option<(Type<'a>, Vec<JavaMethod<'a>>)> = None;
        // The classes above `from`; a method can come from an interface of theirs.
        let mut interfaces = Vec::new();
        for _ in 0..LIMIT {
            let base = match self.base(class) {
                Some(Name::Type(base, base_sure)) => {
                    // `new I() { .. }` extends `Object`.
                    if base.node.kind() == "interface_declaration" {
                        None
                    } else {
                        sure &= base_sure;
                        Some(base)
                    }
                }
                Some(Name::Platform) => {
                    // The platform can have an overload that fits better.
                    return first.map_or(Found::Nothing, |f| overloads(f, false));
                }
                Some(Name::Unknown) => {
                    return first.map_or(Found::Unknown, |f| overloads(f, false));
                }
                None => None,
            };
            let Some(base) = base else {
                // `Object` ends the way; without a method so far, the interfaces are left.
                return match first {
                    Some(found) => overloads(found, sure),
                    None if OBJECT.contains(&wanted.name) => Found::Nothing,
                    None => self.default_of(&interfaces, wanted).only_if(sure),
                };
            };
            class = base;
            interfaces.push(class);
            let here = wanted.fits(class);
            match &first {
                None if here.is_empty() => {}
                None => {
                    let same = |m: &JavaMethod<'_>| wanted.types.as_ref() == Some(&m.types);
                    if let [only] = &here.iter().filter(|m| same(m)).collect::<Vec<_>>()[..] {
                        // The types of the arguments are the ones of this overload.
                        return methods(class, &[only], sure);
                    }
                    first = Some((class, here));
                }
                // An overload that `first` does not override may fit better.
                Some((_, found)) => {
                    sure &= here
                        .iter()
                        .all(|m| found.iter().any(|f| f.types == m.types));
                }
            }
        }
        Found::Unknown
    }

    /// A method with a body in the interface `at` or above it.
    fn default_method(&self, at: Type<'a>, wanted: &Wanted<'a>, left: usize) -> Found {
        let here = wanted.fits(at);
        if !here.is_empty() {
            let certain = here.len() == 1 && !here[0].variadic;
            return methods(at, &here.iter().collect::<Vec<_>>(), certain);
        }
        self.default_above(at, wanted, left)
    }

    fn default_of(&self, classes: &[Type<'a>], wanted: &Wanted<'a>) -> Found {
        let mut out = Found::Nothing;
        for class in classes {
            match self.default_above(*class, wanted, LIMIT) {
                Found::Nothing => {}
                found => {
                    if out != Found::Nothing && out != found {
                        return Found::Unknown;
                    }
                    out = found;
                }
            }
        }
        out
    }

    fn default_above(&self, at: Type<'a>, wanted: &Wanted<'a>, left: usize) -> Found {
        let Some(left) = left.checked_sub(1) else {
            return Found::Unknown;
        };
        let mut out = Found::Nothing;
        for name in at.parsed.java_interfaces(at.node) {
            let found = match self.named(at, name, left) {
                Name::Type(interface, one) => {
                    self.default_method(interface, wanted, left).only_if(one)
                }
                Name::Platform => Found::Nothing,
                Name::Unknown => Found::Unknown,
            };
            if out != Found::Nothing && found != Found::Nothing && out != found {
                return Found::Unknown;
            }
            if found != Found::Nothing {
                // The interface next to this one can declare the method again.
                out = found;
            }
        }
        out
    }

    /// What the class extends; `None` for `Object`.
    fn base(&self, class: Type<'a>) -> Option<Name<'a>> {
        match class.node.kind() {
            "enum_constant" => {
                let of = std::iter::successors(class.node.parent(), |n| n.parent());
                let node = of.into_iter().find(|n| n.kind() == "enum_declaration")?;
                Some(Name::Type(Type { node, ..class }, true))
            }
            "enum_declaration" | "record_declaration" => Some(Name::Platform),
            _ => {
                let name = class.parsed.java_base(class.node)?;
                Some(self.named(class, name, LIMIT))
            }
        }
    }

    /// The type that `name`, written in the header of `at`, stands for.
    fn named(&self, at: Type<'a>, name: Node<'a>, left: usize) -> Name<'a> {
        let names = at.parsed.java_type_names(name);
        let Some((first, rest)) = names.split_first() else {
            return Name::Unknown;
        };
        match self.simple(at, first, left) {
            Name::Unknown if !rest.is_empty() => self.qualified(at.file, &names),
            found => rest.iter().fold(found, |outer, name| match outer {
                Name::Type(outer, sure) => self.member(outer, name, sure, left),
                other => other,
            }),
        }
    }

    fn simple(&self, at: Type<'a>, name: &str, left: usize) -> Name<'a> {
        let Some(left) = left.checked_sub(1) else {
            return Name::Unknown;
        };
        let mut sure = true;
        let mut node = at.node;
        while let Some(parent) = node.parent() {
            let found = match parent.kind() {
                "block" => at
                    .parsed
                    .java_declared_type(parent, name)
                    .filter(|decl| decl.start_byte() <= node.start_byte()),
                _ => None,
            };
            if let Some(node) = found {
                return Name::Type(Type { node, ..at }, sure);
            }
            // The types that a class declares or inherits are in scope in its body.
            let in_body = node.kind().ends_with("_body");
            if in_body && (is_type(parent) || parent.kind() == "object_creation_expression") {
                let around = Type { node: parent, ..at };
                match self.member(around, name, sure, left) {
                    Name::Type(found, sure) => return Name::Type(found, sure),
                    Name::Platform => {}
                    Name::Unknown => sure = false,
                }
            }
            node = parent;
        }
        let imports = at.parsed.java_imports();
        for import in &imports {
            if import.all || import.names.last() != Some(&name) {
                continue;
            }
            match self.qualified(at.file, &import.names) {
                Name::Type(found, one) => return Name::Type(found, one && sure),
                // `import static` can name a method.
                _ if import.is_static => {}
                other => return other,
            }
        }
        if let Some((found, one)) = self.top(at.file, &at.parsed.java_package(), name) {
            return Name::Type(found, one && sure);
        }
        let mut found = imports.iter().filter(|i| i.all).filter_map(|i| {
            let names: Vec<_> = i.names.iter().copied().chain([name]).collect();
            match self.qualified(at.file, &names) {
                Name::Type(found, one) => Some(Name::Type(found, one && sure)),
                _ => None,
            }
        });
        match (found.next(), found.next()) {
            (Some(one), None) => one,
            (None, _) if LANG.contains(&name) => Name::Platform,
            _ => Name::Unknown,
        }
    }

    /// The type `name` that `of` declares or inherits. `Platform` says that there is none.
    fn member(&self, of: Type<'a>, name: &str, sure: bool, left: usize) -> Name<'a> {
        let Some(left) = left.checked_sub(1) else {
            return Name::Unknown;
        };
        if let Some(node) = of.parsed.java_declared_type(of.node, name) {
            return Name::Type(Type { node, ..of }, sure);
        }
        let base = of.parsed.java_base(of.node);
        let supers = base.into_iter().chain(of.parsed.java_interfaces(of.node));
        let mut out = Name::Platform;
        for above in supers {
            let found = match self.named(of, above, left) {
                Name::Type(above, one) => match self.member(above, name, sure && one, left) {
                    // Another type of the name of `above` can have the member.
                    Name::Platform if !one => Name::Unknown,
                    found => found,
                },
                other => other,
            };
            match found {
                Name::Type(..) => return found,
                Name::Platform => {}
                Name::Unknown => out = Name::Unknown,
            }
        }
        out
    }

    /// `a.b.Outer.Inner`: the package ends before the first name that is a type of it.
    fn qualified(&self, from: &str, names: &[&str]) -> Name<'a> {
        for i in 1..names.len() {
            let Some((top, one)) = self.top(from, &names[..i].join("."), names[i]) else {
                continue;
            };
            return names[i + 1..]
                .iter()
                .fold(Name::Type(top, one), |outer, name| match outer {
                    Name::Type(outer, sure) => self.member(outer, name, sure, LIMIT),
                    other => other,
                });
        }
        match names.first() {
            Some(&("java" | "javax")) => Name::Platform,
            _ => Name::Unknown,
        }
    }

    /// The type at the top of a package. The file in the source folder of `from` is the one. From
    /// another folder the nearest file is taken without certainty: a repository can hold the
    /// package twice, and a review can have loaded only one of the two.
    fn top(&self, from: &str, package: &str, name: &str) -> Option<(Type<'a>, bool)> {
        let files = self.types.get(package)?.get(name)?;
        let folder = self.source_folder(from);
        let beside: Vec<_> = files
            .iter()
            .filter(|f| folder.is_some() && self.source_folder(f) == folder)
            .collect();
        let steps = |file: &str| {
            let same = file.split('/').zip(from.split('/'));
            let same = same.take_while(|(a, b)| a == b).count();
            // Up from the one and down to the other.
            file.split('/').count() + from.split('/').count() - 2 * same
        };
        let (file, certain) = match (&beside[..], &files[..]) {
            ([file], _) => (**file, true),
            _ => {
                let least = files.iter().map(|f| steps(f)).min()?;
                let mut nearest = files.iter().filter(|f| steps(f) == least);
                let file = nearest.next()?;
                if nearest.next().is_some() {
                    return None;
                }
                (*file, false)
            }
        };
        let parsed = self.files.get(file)?;
        let node = parsed
            .java_top_types()
            .find(|t| parsed.java_name(*t) == Some(name))?;
        Some((Type { file, parsed, node }, certain))
    }

    /// The directory of `file` without the directories of its package.
    fn source_folder<'f>(&self, file: &'f str) -> Option<&'f str> {
        let directory = file.rsplit_once('/').map_or("", |(d, _)| d);
        let package = self.files.get(file)?.java_package().replace('.', "/");
        directory.strip_suffix(package.as_str())
    }
}

/// The class named `name` around `class`, or `class` itself.
fn around<'a>(class: Type<'a>, name: &str) -> Option<Type<'a>> {
    std::iter::successors(Some(class.node), |n| n.parent())
        .find(|n| {
            is_type(*n)
                && n.kind() != "interface_declaration"
                && class.parsed.java_name(*n) == Some(name)
        })
        .map(|node| Type { node, ..class })
}

/// The parameter types of the calling method if the arguments are its parameters, in order.
fn handed_on<'a>(
    parsed: &'a ParsedFile,
    class: Node<'a>,
    method: Node<'a>,
    call: &JavaSuperCall<'a>,
) -> Option<Vec<&'a str>> {
    let own = parsed.java_methods(class, parsed.java_name(method)?);
    let own = own.into_iter().find(|m| m.node == method)?;
    let same = own.names.len() == call.arguments.len()
        && own
            .names
            .iter()
            .zip(&call.arguments)
            .all(|(name, argument)| {
                argument.kind() == "identifier" && parsed.node_text(argument) == *name
            });
    same.then_some(own.types)
}

fn overloads((class, found): (Type<'_>, Vec<JavaMethod<'_>>), sure: bool) -> Found {
    let certain = sure && found.len() == 1 && !found[0].variadic;
    methods(class, &found.iter().collect::<Vec<_>>(), certain)
}

fn methods(class: Type<'_>, found: &[&JavaMethod<'_>], certain: bool) -> Found {
    let ids: Option<Vec<_>> = found
        .iter()
        .filter(|m| m.callable)
        .map(|m| identity(class.parsed, m.node, class.file))
        .collect();
    ids.map_or(Found::Unknown, |targets| {
        if targets.is_empty() {
            Found::Nothing
        } else {
            Found::Methods { targets, certain }
        }
    })
}
