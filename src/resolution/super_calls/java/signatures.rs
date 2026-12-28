use super::names::LANG;
use super::{Lookup, Name, Reader, Type, TypeKey};
use crate::ast::java::{
    is_type, java_type_arguments, java_type_parameters, JavaImport, JavaMethod,
};
use crate::ast::ParsedFile;
use std::collections::BTreeMap;

pub(super) type Bindings<'a> = BTreeMap<&'a str, TypeKey<'a>>;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Signature<'a>(Vec<(String, Vec<Reference<'a>>)>);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Reference<'a> {
    Type(TypeKey<'a>),
    Parameter(TypeKey<'a>),
    /// The path of an import, or the name with the package and the imports on demand of its file.
    Outside(Vec<&'a str>, Option<String>, Vec<Vec<&'a str>>),
}

impl Signature<'_> {
    pub(super) fn empty() -> Self {
        Self(Vec::new())
    }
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
        let mut types = Vec::new();
        for parameter in &method.types {
            if parameter.written.is_empty() {
                return None;
            }
            let mut references = Vec::new();
            for reference in &parameter.references {
                let head = *at.parsed.java_type_names(*reference).first()?;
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
                let enclosing = std::iter::once(at.node).chain(
                    std::iter::successors(at.node.parent(), |n| n.parent()).filter(|n| is_type(*n)),
                );
                for node in enclosing {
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
                    _ => outside(at.parsed, head),
                };
                references.push(key);
            }
            types.push((parameter.written.clone(), references));
        }
        Some(Signature(types))
    }
}

/// A type that no loaded file declares.
fn outside<'a>(parsed: &'a ParsedFile, name: &'a str) -> Reference<'a> {
    let imports: Vec<_> = parsed.java_imports().into_iter().collect();
    let one = |i: &&JavaImport<'a>| !i.all && i.names.last() == Some(&name);
    if let Some(import) = imports.iter().find(one) {
        return Reference::Outside(import.names.clone(), None, Vec::new());
    }
    let on_demand = imports.into_iter().filter(|i| i.all && !i.is_static);
    let mut on_demand: Vec<_> = on_demand.map(|i| i.names).collect();
    on_demand.sort();
    let package = (!LANG.contains(&name)).then(|| parsed.java_package());
    Reference::Outside(vec![name], package, on_demand)
}
