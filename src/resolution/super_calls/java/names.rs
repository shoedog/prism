use super::{is_type, platform, Lookup, Name, Reader, Type};
use crate::ast::java::{has_modifier, java_member_access, java_type_parameters, JavaAccess};
use tree_sitter::Node;

/// The usual types of `java.lang`, which need no import.
pub(super) const LANG: [&str; 28] = [
    "Appendable",
    "AutoCloseable",
    "Boolean",
    "Byte",
    "CharSequence",
    "Character",
    "Class",
    "ClassLoader",
    "Cloneable",
    "Comparable",
    "Double",
    "Enum",
    "Error",
    "Exception",
    "Float",
    "Integer",
    "Iterable",
    "Long",
    "Number",
    "Object",
    "Runnable",
    "RuntimeException",
    "Short",
    "String",
    "StringBuilder",
    "Thread",
    "Throwable",
    "Void",
];

/// Whether every package can name the type: it and the types around it are public.
fn is_public(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), |n| n.parent())
        .filter(|n| is_type(*n))
        .all(|n| {
            let owner = n.parent().map_or("", |body| body.kind());
            matches!(owner, "interface_body" | "annotation_type_body") || has_modifier(n, "public")
        })
}

/// The owner whose member types are in scope in this body.
pub(super) fn member_scope(body: Node<'_>) -> Option<Node<'_>> {
    let owner = body.parent()?;
    (body.kind().ends_with("_body")
        && (is_type(owner)
            || matches!(owner.kind(), "object_creation_expression" | "enum_constant")))
    .then_some(owner)
}

impl<'a> Reader<'a> {
    /// The type that `name`, written in the header of `at`, stands for.
    pub(super) fn named(&self, at: Type<'a>, name: Node<'a>, lookup: &mut Lookup<'a>) -> Name<'a> {
        if !lookup.budget.step() {
            return Name::Unknown;
        }
        let names = at.parsed.java_type_names(name);
        let Some((first, rest)) = names.split_first() else {
            return Name::Unknown;
        };
        let found = match self.simple(at, first, lookup) {
            Name::Unknown if !rest.is_empty() => self.qualified(at.file, &names, lookup),
            found => rest.iter().fold(found, |outer, name| match outer {
                Name::Type(outer, sure) => self.member(outer, name, lookup).only_if(sure),
                Name::Platform(path) if !path.is_empty() => {
                    Name::Platform(format!("{path}.{name}"))
                }
                Name::Object => Name::Unknown,
                other => other,
            }),
        };
        match found {
            Name::Missing => Name::Unknown,
            other => other,
        }
    }

    fn simple(&self, at: Type<'a>, name: &'a str, lookup: &mut Lookup<'a>) -> Name<'a> {
        let mut sure = true;
        let mut node = at.node;
        loop {
            if java_type_parameters(node).any(|n| at.parsed.node_text(&n) == name) {
                return Name::Unknown;
            }
            let Some(parent) = node.parent() else { break };
            let found = match parent.kind() {
                "block" | "switch_block_statement_group" => at
                    .parsed
                    .java_declared_type(parent, name)
                    .filter(|decl| decl.start_byte() <= node.start_byte()),
                _ => None,
            };
            if let Some(node) = found {
                return Name::Type(Type { node, ..at }, sure);
            }
            if let Some(owner) = member_scope(node) {
                sure &= owner.kind() != "enum_constant";
                let around = Type { node: owner, ..at };
                match self.member(around, name, lookup).only_if(sure) {
                    Name::Type(found, sure) => return Name::Type(found, sure),
                    Name::Missing => {}
                    _ => sure = false,
                }
            }
            node = parent;
        }
        let imports = at.parsed.java_imports();
        let package = at.parsed.java_package();
        let visible =
            |found: Type<'a>| found.parsed.java_package() == package || is_public(found.node);
        for import in &imports {
            if import.all || import.names.last() != Some(&name) {
                continue;
            }
            match self.qualified(at.file, &import.names, lookup) {
                Name::Type(found, one) if visible(found) => return Name::Type(found, one && sure),
                Name::Type(..) => return Name::Unknown,
                Name::Missing if import.is_static => {}
                // An unread static import might name a type.
                _ if import.is_static => sure = false,
                other => return other.only_if(sure),
            }
        }
        if let Some((found, one)) = self.top(at.file, &package, name) {
            return Name::Type(found, one && sure);
        }
        let mut found = imports.iter().filter(|i| i.all).filter_map(|i| {
            let names: Vec<_> = i.names.iter().copied().chain([name]).collect();
            match self.qualified(at.file, &names, lookup) {
                Name::Type(found, one) if visible(found) => Some(Name::Type(found, one && sure)),
                _ => None,
            }
        });
        match (found.next(), found.next()) {
            (Some(one), None) => one,
            (None, _) if name == "Object" && sure => Name::Object,
            (None, _) if LANG.contains(&name) => {
                Name::Platform(format!("java.lang.{name}")).only_if(sure)
            }
            _ => Name::Unknown,
        }
    }

    /// The type `name` declared or inherited by `of`.
    pub(super) fn member(&self, of: Type<'a>, name: &'a str, lookup: &mut Lookup<'a>) -> Name<'a> {
        let key = (of.key(), name);
        if let Some(result) = lookup.members.get(&key) {
            return result.clone();
        }
        if !lookup.budget.step() {
            return Name::Unknown;
        }
        lookup.members.insert(key, Name::Unknown);
        let result = self.find_member(of, name, lookup);
        lookup.members.insert(key, result.clone());
        result
    }

    fn find_member(&self, of: Type<'a>, name: &'a str, lookup: &mut Lookup<'a>) -> Name<'a> {
        if let Some(node) = of.parsed.java_declared_type(of.node, name) {
            return Name::Type(Type { node, ..of }, true);
        }
        let mut out = self.inherited_member(of, self.base(of, lookup), name, lookup);
        let mut complete = matches!(out, Name::Missing | Name::Type(_, true));
        for above in of.parsed.java_interfaces(of.node) {
            let above = self.named(of, above, lookup);
            match self.inherited_member(of, above, name, lookup) {
                Name::Missing => {}
                Name::Type(found, one) => {
                    complete &= one;
                    if let Name::Type(previous, _) = out {
                        if previous.key() != found.key() {
                            return Name::Unknown;
                        }
                    }
                    out = Name::Type(found, one);
                }
                _ => complete = false,
            }
        }
        out.only_if(complete)
    }

    fn inherited_member(
        &self,
        child: Type<'a>,
        parent: Name<'a>,
        name: &'a str,
        lookup: &mut Lookup<'a>,
    ) -> Name<'a> {
        match parent {
            Name::Type(parent, one) => {
                let member = self.member(parent, name, lookup);
                if let Name::Type(found, sure) = member {
                    let owner = found.node.parent().and_then(|body| body.parent());
                    let access = java_member_access(owner.unwrap_or(parent.node), found.node);
                    let inherited = match access {
                        JavaAccess::Inherited => true,
                        JavaAccess::Private => false,
                        JavaAccess::Package => {
                            found.parsed.java_package() == child.parsed.java_package()
                        }
                    };
                    if !inherited {
                        return Name::Missing.only_if(one && sure);
                    }
                }
                member.only_if(one)
            }
            Name::Platform(path) if platform::excludes_member(&path, name) => Name::Missing,
            Name::Object | Name::Missing => Name::Missing,
            _ => Name::Unknown,
        }
    }

    /// `a.b.Outer.Inner`: the package ends before the first name that is a type of it.
    fn qualified(&self, from: &str, names: &[&'a str], lookup: &mut Lookup<'a>) -> Name<'a> {
        for i in 1..names.len() {
            let Some((top, one)) = self.top(from, &names[..i].join("."), names[i]) else {
                continue;
            };
            return names[i + 1..]
                .iter()
                .fold(Name::Type(top, one), |outer, name| match outer {
                    Name::Type(outer, sure) => self.member(outer, name, lookup).only_if(sure),
                    other => other,
                });
        }
        match names {
            ["java", "lang", "Object"] => Name::Object,
            ["java" | "javax", ..] => Name::Platform(names.join(".")),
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
