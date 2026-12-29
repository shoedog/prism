//! The types whose methods prism reads in part only, because a generic type or a type outside the
//! repository gives some of them. The search for implementers passes them over, without a word.

use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::go::owner_partition::go_ignores;
use crate::resolution::go::satisfiers::{GoRequirement, Requirements};
use crate::resolution::go::settled_owner::pointed_at;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::GoTypeProvider;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Derived from the declarations after build or cache load.
#[derive(Debug, Default)]
pub(in crate::resolution::go) struct PartlyReadTypes(
    OnceLock<Vec<(GoOwnerIdentity, KnownMethods)>>,
);

impl Clone for PartlyReadTypes {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for PartlyReadTypes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for PartlyReadTypes {}

/// What prism knows of the methods of a type, embeds included.
#[derive(Debug, Default)]
struct KnownMethods {
    declared: BTreeMap<String, Vec<KnownMethod>>,
    /// A generic type is the type or one that it embeds.
    generic: bool,
    /// It embeds a type outside the repository.
    outside: bool,
    /// It embeds a type of the repository that was not read.
    unread: bool,
}

#[derive(Debug)]
struct KnownMethod {
    /// The type that declares it, whose package is part of a private name.
    of: GoOwnerIdentity,
    /// `None` for a method of an interface.
    body: Option<FunctionId>,
    generic: bool,
}

impl KnownMethods {
    fn read_in_part(&self) -> bool {
        self.generic || self.outside || self.unread
    }
}

impl CallGraph {
    /// Whether a type that was read in part may implement the interface of `required`, with a
    /// body of `method` that is not in `answered`.
    pub(super) fn go_hides_implementer(
        &self,
        required: &Requirements,
        method: &str,
        caller_file: &str,
        answered: &BTreeSet<&FunctionId>,
    ) -> bool {
        let types = &self.go_promoted_selector_snapshot().partly_read;
        let types = types.0.get_or_init(|| self.go_partly_read_types());
        types.iter().any(|(owner, known)| {
            let another = |one: &KnownMethod| {
                one.body.as_ref().is_some_and(|body| {
                    !answered.contains(body) && !go_ignores(caller_file, &body.file)
                })
            };
            known
                .declared
                .get(method)
                .is_some_and(|all| all.iter().any(another))
                && self.go_may_implement(owner, known, required)
        })
    }

    /// Whether the type that declares `method` lacks a method of `required` or has it with
    /// another signature.
    pub(super) fn go_cannot_implement(&self, method: &FunctionId, required: &Requirements) -> bool {
        let of = self.method_owners.get(method);
        let Some((name, profile)) = of.zip(self.go_file_profiles.get(&method.file)) else {
            return false;
        };
        let owner = GoOwnerIdentity {
            package_dir: dir_of(&method.file).to_string(),
            package_clause: profile.package_clause.clone(),
            name: name.split('[').next().unwrap_or(name).trim().to_string(),
        };
        let known = self.go_known_methods(&owner);
        !self.go_may_implement(&owner, &known, required)
    }

    fn go_may_implement(
        &self,
        owner: &GoOwnerIdentity,
        known: &KnownMethods,
        required: &Requirements,
    ) -> bool {
        required.iter().all(|(name, needed)| {
            let private = !name.starts_with(char::is_uppercase);
            let of_package = |one: &GoOwnerIdentity| {
                (&one.package_dir, &one.package_clause)
                    == (&needed.owner.package_dir, &needed.owner.package_clause)
            };
            let named = known.declared.get(name).into_iter().flatten();
            let named = named.filter(|one| !private || of_package(&one.of));
            let named: Vec<_> = named.collect();
            if named
                .iter()
                .any(|one| self.go_known_method_may_supply(one, needed))
            {
                return true;
            }
            // Its own method hides every embed; one further down can be hidden by an unread embed.
            if named.iter().any(|one| one.of == *owner) {
                return false;
            }
            // A type outside the repository knows none of its types.
            known.unread && (!private || of_package(owner))
                || known.outside && !private && !self.go_names_own_type(needed)
        })
    }

    fn go_known_method_may_supply(&self, one: &KnownMethod, needed: &GoRequirement) -> bool {
        let Some(body) = one.body.as_ref().filter(|_| !one.generic) else {
            return true;
        };
        let declared = self
            .go_method_declarations
            .get(&one.of)
            .into_iter()
            .flatten();
        let mut of_body = declared.filter(|method| method.function_id == *body);
        of_body.any(|method| {
            method.signature.is_none()
                || self.go_method_supplies(method, &needed.owner, &needed.signature)
        })
    }

    /// Whether the signature names a type that the repository declares.
    fn go_names_own_type(&self, needed: &GoRequirement) -> bool {
        let names = GoTypeProvider::signature_names(&needed.signature);
        names.iter().any(|(path, name)| match path {
            Some(path) => !self.go_import_facts.index.lookup(path).dirs.is_empty(),
            None => self
                .go_declaration_kind_index
                .contains_key(&GoOwnerIdentity {
                    name: name.clone(),
                    ..needed.owner.clone()
                }),
        })
    }

    fn go_partly_read_types(&self) -> Vec<(GoOwnerIdentity, KnownMethods)> {
        let plain = |owner: &GoOwnerIdentity| GoOwnerIdentity {
            name: owner
                .name
                .split('[')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string(),
            ..owner.clone()
        };
        let declared = self.go_method_declarations.keys().map(plain);
        let structs = self.go_field_types.keys().cloned();
        let owners: BTreeSet<_> = declared.chain(structs).collect();
        let known = owners.into_iter().map(|owner| {
            let known = self.go_known_methods(&owner);
            (owner, known)
        });
        known
            .filter(|(_, known)| known.read_in_part() && !known.declared.is_empty())
            .collect()
    }

    /// What `owner`, a generic type under its bare name, declares and embeds, level by level: of
    /// two methods with one name the one nearer to `owner` hides the other.
    fn go_known_methods(&self, owner: &GoOwnerIdentity) -> KnownMethods {
        let mut known = KnownMethods::default();
        let mut seen = BTreeSet::from([owner.clone()]);
        let mut level = vec![owner.clone()];
        while !level.is_empty() {
            let mut declared = BTreeMap::<String, Vec<KnownMethod>>::new();
            let mut embeds = Vec::new();
            for owner in &level {
                self.go_declared_methods(owner, &mut declared, &mut known);
                self.go_known_embeds(owner, &mut embeds, &mut known);
            }
            for (name, methods) in declared {
                known.declared.entry(name).or_insert(methods);
            }
            embeds.retain(|owner| seen.insert(owner.clone()));
            level = embeds;
        }
        known
    }

    fn go_declared_methods(
        &self,
        owner: &GoOwnerIdentity,
        declared: &mut BTreeMap<String, Vec<KnownMethod>>,
        known: &mut KnownMethods,
    ) {
        let own = self.go_method_declarations.get_key_value(owner).into_iter();
        for (written, methods) in own.chain(self.go_generic_receivers(owner)) {
            let generic = written.name != owner.name;
            known.generic |= generic;
            for method in methods {
                let name = method.method_name.clone();
                declared.entry(name).or_default().push(KnownMethod {
                    of: written.clone(),
                    body: Some(method.function_id.clone()),
                    generic,
                });
            }
        }
        let interfaces = self.go_interface_declarations.get(owner).into_iter();
        for name in interfaces
            .flatten()
            .flat_map(|interface| &interface.methods)
        {
            declared.entry(name.clone()).or_default().push(KnownMethod {
                of: owner.clone(),
                body: None,
                generic: false,
            });
        }
    }

    fn go_known_embeds(
        &self,
        of: &GoOwnerIdentity,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        let interfaces = self.go_interface_declarations.get(of).into_iter().flatten();
        let mut written: Vec<(&str, &str)> = interfaces
            .flat_map(|one| {
                one.embedded_types
                    .iter()
                    .map(|text| (text.as_str(), one.defining_file.as_str()))
            })
            .collect();
        // A type defined by a struct has its embeds.
        let entry = self.go_declaration_kind_index.get(of);
        let of_struct = entry.and_then(|entry| entry.underlying_struct.as_ref());
        for one in self
            .go_field_types
            .get(of_struct.unwrap_or(of))
            .into_iter()
            .flatten()
        {
            known.unread |= !one.unresolved_embedded_fields.is_empty();
            written.extend(
                one.embedded_fields
                    .values()
                    .map(|text| (text.as_str(), one.defining_file.as_str())),
            );
        }
        for (text, file) in written {
            let bare = text.split('[').next().unwrap_or(text);
            known.generic |= bare != text;
            match self.go_named_type(of_struct.unwrap_or(of), bare, file) {
                Some(Some(owner)) => match self.go_declaration_kind_index.get(&owner) {
                    Some(entry) => {
                        let target = pointed_at(&entry.kind).cloned();
                        known.unread |= target.is_none();
                        embeds.push(target.unwrap_or(owner));
                    }
                    // `error` and the like, or a name that a dot import brings.
                    None => known.outside = true,
                },
                Some(None) => known.outside = true,
                None => known.unread = true,
            }
        }
    }
}
