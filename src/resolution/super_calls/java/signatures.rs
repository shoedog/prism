use super::names::{member_scope, LANG};
use super::{Lookup, Name, Reader, Type, TypeKey};
use crate::ast::java::{java_type_arguments, java_type_parameters, JavaMethod};
use std::collections::BTreeMap;

pub(super) type Bindings<'a> = BTreeMap<&'a str, TypeKey<'a>>;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Signature<'a>(Vec<(String, Vec<Reference<'a>>)>);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Reference<'a> {
    Type(TypeKey<'a>),
    Parameter(TypeKey<'a>),
    Imported(Vec<&'a str>),
    Lang(&'a str),
    SameFile(&'a str),
}

/// Carry a class parameter through a base argument that names that parameter directly.
pub(super) fn forward<'a>(
    child: Type<'a>,
    base: Type<'a>,
    bindings: &Bindings<'a>,
) -> Bindings<'a> {
    let Some(header) = child.parsed.java_base(child.node) else {
        return Bindings::new();
    };
    java_type_parameters(base.node)
        .zip(java_type_arguments(header))
        .filter_map(|(parameter, arg)| {
            if arg.kind() != "type_identifier" {
                return None;
            }
            let name = child.parsed.node_text(&arg);
            let child_parameter =
                java_type_parameters(child.node).find(|n| child.parsed.node_text(n) == name)?;
            let key = bindings
                .get(name)
                .copied()
                .unwrap_or((child.file, child_parameter.id()));
            Some((base.parsed.node_text(&parameter), key))
        })
        .collect()
}

impl<'a> Reader<'a> {
    pub(super) fn signature(
        &self,
        at: Type<'a>,
        method: &JavaMethod<'a>,
        bindings: &Bindings<'a>,
        lookup: &mut Lookup<'a>,
    ) -> Option<Signature<'a>> {
        let enclosing =
            std::iter::successors(at.node.parent(), |n| n.parent()).filter_map(member_scope);
        if enclosing.clone().any(|n| n.kind() == "enum_constant") {
            return None;
        }
        let enclosing = std::iter::once(at.node).chain(enclosing);
        let mut types = Vec::new();
        for parameter in &method.types {
            if parameter.written.is_empty() {
                return None;
            }
            let mut references = Vec::new();
            for reference in &parameter.references {
                let names = at.parsed.java_type_names(*reference);
                let head = *names.first()?;
                if at.parsed.node_text(reference).contains('<') {
                    return None;
                }
                let mut scopes = std::iter::successors(Some(method.node), |node| node.parent());
                let parameter = scopes.find_map(|scope| {
                    java_type_parameters(scope)
                        .find(|n| at.parsed.node_text(n) == head)
                        .map(|parameter| (scope, parameter))
                });
                if let Some((scope, parameter)) = parameter {
                    if scope != at.node || reference.kind() != "type_identifier" {
                        return None;
                    }
                    let id = bindings
                        .get(head)
                        .copied()
                        .unwrap_or((at.file, parameter.id()));
                    references.push(Reference::Parameter(id));
                    continue;
                }
                // A member type can change the meaning of the same written name.
                for node in enclosing.clone() {
                    if !matches!(
                        self.member(Type { node, ..at }, head, lookup),
                        Name::Missing
                    ) {
                        return None;
                    }
                }
                let key = match self.named(at, *reference, lookup) {
                    Name::Type(ty, true) => Reference::Type(ty.key()),
                    Name::Type(_, false) => return None,
                    Name::Platform(path) if path.is_empty() => return None,
                    _ => outside(at, head)?,
                };
                references.push(key);
            }
            types.push((parameter.written.clone(), references));
        }
        Some(Signature(types))
    }
}

/// A type that no loaded file declares.
fn outside<'a>(at: Type<'a>, name: &'a str) -> Option<Reference<'a>> {
    let imports = at.parsed.java_imports();
    let mut single = imports
        .iter()
        .filter(|i| !i.all && i.names.last() == Some(&name));
    match (single.next(), single.next()) {
        (Some(i), None) if !i.is_static => return Some(Reference::Imported(i.names.clone())),
        (None, _) if LANG.contains(&name) && !imports.iter().any(|i| i.all) => {
            return Some(Reference::Lang(name));
        }
        _ => {}
    }
    // Top-level classes share the file's imports and package scope.
    (at.node.parent()?.kind() == "program").then_some(Reference::SameFile(at.file))
}
