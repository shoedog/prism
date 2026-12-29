//! Compare the parts of a signature independently of unread type names.

use crate::call_graph::CallGraph;
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::GoMethodDeclaration;
use crate::resolution::go::satisfiers::{array_lengths::array_shape, GoRequirement};
use crate::resolution::go::settled_owner::pointed_at;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::{
    type_alias::predeclared, CanonNameKind, CanonSignatureToken, GoTypeProvider,
};
use std::iter::Peekable;
use std::slice::Iter;

fn plain_decimal(text: &str) -> bool {
    (text == "0" || !text.starts_with('0')) && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn constructor(path: &str, name: &str) -> bool {
    path.is_empty() && matches!(name, "map" | "chan" | "func" | "struct")
}

#[derive(PartialEq, Eq)]
enum Head<'a> {
    Name {
        path: &'a str,
        name: &'a str,
        qualified: bool,
    },
    Pointer,
    Slice,
    Array(&'a str),
    Map,
    Channel {
        send: bool,
        receive: bool,
    },
    Function(usize),
    Variadic,
    EmptyStruct,
}

struct Type<'a> {
    head: Head<'a>,
    children: Vec<Type<'a>>,
}

/// Read the canonical spelling, where both parameter and result lists are
/// parenthesized and every array dimension has a placeholder.
struct Types<'a> {
    tokens: Peekable<Iter<'a, CanonSignatureToken>>,
    lengths: std::vec::IntoIter<&'a str>,
}

impl<'a> Types<'a> {
    fn eat(&mut self, symbol: char) -> bool {
        self.tokens
            .next_if_eq(&&CanonSignatureToken::Symbol(symbol))
            .is_some()
    }

    fn expect(&mut self, symbol: char) -> Option<()> {
        self.eat(symbol).then_some(())
    }

    fn list(&mut self, end: char) -> Option<Vec<Type<'a>>> {
        let mut items = Vec::new();
        if !self.eat(end) {
            items.push(self.ty()?);
            while self.eat(',') {
                items.push(self.ty()?);
            }
            self.expect(end)?;
        }
        Some(items)
    }

    fn function(&mut self) -> Option<Type<'a>> {
        self.expect('(')?;
        let mut children = self.list(')')?;
        let inputs = children.len();
        self.expect('(')?;
        children.extend(self.list(')')?);
        Some(Type {
            head: Head::Function(inputs),
            children,
        })
    }

    fn ty(&mut self) -> Option<Type<'a>> {
        use CanonSignatureToken::{Name, Symbol};
        let mut children = Vec::new();
        let head = match self.tokens.next()? {
            Symbol('*') => Head::Pointer,
            Symbol('.') => {
                self.expect('.')?;
                self.expect('.')?;
                Head::Variadic
            }
            Symbol('[') if self.eat(']') => Head::Slice,
            Symbol('[') => {
                self.expect('0')?;
                self.expect(']')?;
                Head::Array(self.lengths.next()?)
            }
            Symbol('<') => {
                self.expect('-')?;
                let Name { path, name, .. } = self.tokens.next()? else {
                    return None;
                };
                if !path.is_empty() || name != "chan" {
                    return None;
                }
                self.expect(' ')?;
                Head::Channel {
                    send: false,
                    receive: true,
                }
            }
            Name { path, name, .. } if path.is_empty() && name == "chan" => {
                let send_only = self.eat('<');
                if send_only {
                    self.expect('-')?;
                }
                self.expect(' ')?;
                Head::Channel {
                    send: true,
                    receive: !send_only,
                }
            }
            Name { path, name, .. } if path.is_empty() && name == "func" => return self.function(),
            Name { path, name, .. } if path.is_empty() && name == "map" => {
                self.expect('[')?;
                children.push(self.ty()?);
                self.expect(']')?;
                Head::Map
            }
            Name { path, name, .. } if path.is_empty() && name == "struct" => {
                self.expect('{')?;
                self.expect('}')?;
                return Some(Type {
                    head: Head::EmptyStruct,
                    children,
                });
            }
            Name { path, name, kind } => {
                if self.eat('[') {
                    children = self.list(']')?;
                }
                let head = Head::Name {
                    path,
                    name,
                    qualified: *kind == CanonNameKind::Qualified,
                };
                return Some(Type { head, children });
            }
            _ => return None,
        };
        children.push(self.ty()?);
        Some(Type { head, children })
    }
}

impl CallGraph {
    pub(super) fn go_method_may_supply(
        &self,
        method: &GoMethodDeclaration,
        needed: &GoRequirement,
    ) -> bool {
        let Some(profile) = self.go_file_profiles.get(&method.defining_file) else {
            return true;
        };
        let owner = GoOwnerIdentity {
            name: String::new(),
            package_dir: dir_of(&method.defining_file).to_string(),
            package_clause: profile.package_clause.clone(),
        };
        let Some((written, written_lengths)) = method.signature.as_deref().and_then(array_shape)
        else {
            return true;
        };
        let Some((required, required_lengths)) = array_shape(&needed.signature) else {
            return true;
        };
        let (Some(written), Some(required)) = (
            GoTypeProvider::canon_signature_tokens(&written),
            GoTypeProvider::canon_signature_tokens(&required),
        ) else {
            return true;
        };

        let parse = |tokens, lengths| Types { tokens, lengths }.function();
        let (Some(written), Some(required)) = (
            parse(written.iter().peekable(), written_lengths.into_iter()),
            parse(required.iter().peekable(), required_lengths.into_iter()),
        ) else {
            return true;
        };
        self.go_signature_types_may_match(
            (&written, &owner),
            (&required, &needed.owner),
            method.generic,
        )
    }

    fn go_signature_types_may_match(
        &self,
        (left, left_owner): (&Type<'_>, &GoOwnerIdentity),
        (right, right_owner): (&Type<'_>, &GoOwnerIdentity),
        generic_receiver: bool,
    ) -> bool {
        let compare_children = || {
            left.children.len() == right.children.len()
                && left
                    .children
                    .iter()
                    .zip(&right.children)
                    .all(|(left, right)| {
                        self.go_signature_types_may_match(
                            (left, left_owner),
                            (right, right_owner),
                            generic_receiver,
                        )
                    })
        };
        // Receiver type parameters may shadow predeclared and package-local types.
        match (&left.head, &right.head) {
            (
                Head::Name {
                    qualified: false, ..
                },
                _,
            ) if generic_receiver => true,
            (
                Head::Name {
                    path: lp, name: ln, ..
                },
                Head::Name {
                    path: rp, name: rn, ..
                },
            ) => {
                self.go_signature_names_may_match((lp, ln, left_owner), (rp, rn, right_owner))
                    && (!self.go_signature_name_is_settled(lp, ln, left_owner)
                        || !self.go_signature_name_is_settled(rp, rn, right_owner)
                        || compare_children())
            }
            // An unread name could be an alias of a constructed type.
            (Head::Name { path, name, .. }, _) => {
                !self.go_signature_name_is_settled(path, name, left_owner)
            }
            (_, Head::Name { path, name, .. }) => {
                !self.go_signature_name_is_settled(path, name, right_owner)
            }
            (Head::Array(left), Head::Array(right)) => {
                (!plain_decimal(left) || !plain_decimal(right) || left == right)
                    && compare_children()
            }
            _ => left.head == right.head && compare_children(),
        }
    }

    fn go_signature_name_is_settled(
        &self,
        path: &str,
        name: &str,
        owner: &GoOwnerIdentity,
    ) -> bool {
        if path.is_empty() {
            predeclared(name).is_some() || self.go_local_signature_type(owner, name)
        } else {
            self.go_identity_names_type(path, name)
        }
    }

    fn go_signature_names_may_match(
        &self,
        (left_path, left_name, left_owner): (&str, &str, &GoOwnerIdentity),
        (right_path, right_name, right_owner): (&str, &str, &GoOwnerIdentity),
    ) -> bool {
        if !left_path.is_empty() && left_path == right_path && left_name == right_name {
            return true;
        }
        let index = &self.go_import_facts.index;
        let classify = |path: &str, name: &str, owner: &GoOwnerIdentity| {
            if path.is_empty() {
                (
                    predeclared(name).is_some(),
                    self.go_local_signature_type(owner, name),
                    false,
                )
            } else {
                (
                    false,
                    self.go_identity_names_type(path, name),
                    index.is_standard_library_path(path),
                )
            }
        };
        let (left_builtin, left_repo, left_std) = classify(left_path, left_name, left_owner);
        let (right_builtin, right_repo, right_std) = classify(right_path, right_name, right_owner);
        if left_std && (right_builtin || right_repo) || right_std && (left_builtin || left_repo) {
            return false;
        }
        match (left_builtin, right_builtin, left_repo, right_repo) {
            (true, true, _, _) => predeclared(left_name) == predeclared(right_name),
            (true, _, _, true) | (_, true, true, _) => false,
            (_, _, true, true) => {
                left_name == right_name
                    && match (left_path.is_empty(), right_path.is_empty()) {
                        (true, true) => {
                            left_owner.package_dir == right_owner.package_dir
                                && left_owner.package_clause == right_owner.package_clause
                        }
                        (true, false) => {
                            index
                                .dirs
                                .get(&left_owner.package_dir)
                                .and_then(|facts| facts.import_path.as_deref())
                                == Some(right_path)
                        }
                        (false, true) => {
                            index
                                .dirs
                                .get(&right_owner.package_dir)
                                .and_then(|facts| facts.import_path.as_deref())
                                == Some(left_path)
                        }
                        (false, false) => left_path == right_path,
                    }
            }
            _ => true,
        }
    }

    fn go_local_signature_type(&self, owner: &GoOwnerIdentity, name: &str) -> bool {
        self.go_declaration_kind_index
            .get(&GoOwnerIdentity {
                name: name.to_string(),
                ..owner.clone()
            })
            .is_some_and(|entry| !entry.unread_alias && pointed_at(&entry.kind).is_some())
    }

    pub(super) fn go_body_signature_is_settled(
        &self,
        method: &GoMethodDeclaration,
        owner: &GoOwnerIdentity,
    ) -> bool {
        !method.generic
            && !method.alias_array_length
            && method
                .signature
                .as_deref()
                .is_some_and(|written| self.go_signature_is_settled(written, owner))
    }

    pub(super) fn go_signature_is_settled(&self, signature: &str, owner: &GoOwnerIdentity) -> bool {
        let Some((shape, lengths)) = array_shape(signature) else {
            return false;
        };
        if !lengths.iter().all(|n| plain_decimal(n)) {
            return false;
        }
        GoTypeProvider::signature_names(&shape)
            .iter()
            .all(|(path, name)| match path {
                Some(path) => self.go_identity_names_type(path, name),
                None => {
                    constructor("", name)
                        || predeclared(name).is_some()
                        || self.go_local_signature_type(owner, name)
                }
            })
    }

    fn go_identity_names_type(&self, path: &str, name: &str) -> bool {
        let Some([dir]) = self
            .go_import_facts
            .index
            .by_path
            .get(path)
            .map(Vec::as_slice)
        else {
            return false;
        };
        let first = GoOwnerIdentity {
            package_dir: dir.clone(),
            package_clause: String::new(),
            name: String::new(),
        };
        self.go_declaration_kind_index
            .range(first..)
            .take_while(|(owner, _)| owner.package_dir == *dir)
            .any(|(owner, entry)| {
                owner.name == name && !entry.unread_alias && pointed_at(&entry.kind).is_some()
            })
    }

    pub(super) fn go_names_own_type(&self, needed: &GoRequirement) -> bool {
        let Some((shape, _)) = array_shape(&needed.signature) else {
            return false;
        };
        GoTypeProvider::signature_names(&shape)
            .iter()
            .any(|(path, name)| match path {
                Some(path) => self.go_identity_names_type(path, name),
                None => self
                    .go_declaration_kind_index
                    .get(&GoOwnerIdentity {
                        name: name.clone(),
                        ..needed.owner.clone()
                    })
                    .is_some_and(|entry| {
                        matches!(
                            entry.kind,
                            GoDeclarationKind::Struct { .. }
                                | GoDeclarationKind::DefinedNonInterface { .. }
                                | GoDeclarationKind::Interface { .. }
                        )
                    }),
            })
    }
}
