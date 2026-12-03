//! The occurrence rule of the receiver-start proof. A walk that steps below a binding (a formal
//! of the owner, or a local or module-level container) relies on what the binding holds, so
//! every occurrence of it in the file, nested callables and module level included, must be one
//! the walk accounts for. Anything else (a call argument, an alias initializer, a destructuring
//! or `for` target, a native mutator, a callback that stores, an escaping use) can put a shared
//! built-in object into a slot the walk reads, and makes the start not fresh. Only the arms that
//! a graded `sufficient` matrix row uses are admitted (DESIGN 5.2.1); every other parent kind
//! of an occurrence is not accounted for.
use super::start::Seen;
use super::*;

/// Most steps a use is followed through the expressions that carry its value.
const CARRY: usize = 64;

/// Most ancestors searched for the scope of an occurrence.
const ANCESTORS: usize = 128;

/// An occurrence too deep below its scope to resolve: it cannot be accounted for.
struct TooDeep;

impl<'a, F: FnMut(usize) -> bool> Proof<'a, '_, F> {
    /// Every occurrence of `binding` in the file is accounted for. A store `name[..] = V` is
    /// accounted for by pushing `V` onto `stores`, to be walked as one more origin. A value read
    /// from the binding that flows into another binding records that binding in `seen.flows`.
    pub(super) fn uses_accounted(
        &mut self,
        input: &GuardInput<'a>,
        binding: &AstSpan,
        name: &str,
        writes: &BTreeSet<AstSpan>,
        seen: &mut Seen,
        stores: &mut Vec<Node<'a>>,
    ) -> bool {
        let mut nodes = vec![self.file.tree.root_node()];
        while let Some(node) = nodes.pop() {
            if !self.spend(node.named_child_count() + 1) {
                return false;
            }
            if identifier(node) && self.bindings.canonical(self.text(node)) == name {
                match self.binds(node, name) {
                    Err(TooDeep) => return false,
                    Ok(Some(span)) if span.start_byte == binding.start_byte => {
                        if !self.use_accounted(input, node, writes, seen, stores) {
                            return false;
                        }
                    }
                    Ok(_) => {}
                }
            }
            nodes.extend(children(node));
        }
        true
    }

    /// The binding an identifier occurrence resolves to, by lexical scope.
    fn binds(&self, node: Node<'a>, name: &str) -> Result<Option<AstSpan>, TooDeep> {
        let mut scope = None;
        for (depth, ancestor) in std::iter::successors(Some(node), Node::parent).enumerate() {
            if depth >= ANCESTORS {
                return Err(TooDeep);
            }
            if is_scope(ancestor) {
                scope = Some(ancestor);
                break;
            }
        }
        let Some(scope) = scope else {
            return Ok(None);
        };
        Ok(self
            .bindings
            .lexical_entry(scope, node, name)
            .and_then(Option::as_ref)
            .cloned())
    }

    /// The binding a plain identifier names, with its spelling: a holder the walk must classify.
    fn holder_of(&self, node: Node<'a>) -> Option<(AstSpan, String)> {
        let node = peel(node);
        if !identifier(node) {
            return None;
        }
        let name = self.bindings.canonical(self.text(node));
        let span = self.binds(node, name).ok()??;
        Some((span, name.to_owned()))
    }

    /// The root identifier of a member or subscript chain.
    fn chain_root(&self, node: Node<'a>) -> Option<Node<'a>> {
        let mut chain = peel(node);
        while matches!(chain.kind(), "member_expression" | "subscript_expression") {
            chain = peel(field(chain, "object")?);
        }
        identifier(chain).then_some(chain)
    }

    /// The object a store lands in is one the walk already reached, or is proven fresh by the
    /// same start walk (a formal, or slots of fresh literals).
    fn fresh_target(&mut self, input: &GuardInput<'a>, left: Node<'a>, seen: &mut Seen) -> bool {
        let Some((binding, _)) = self.chain_root(left).and_then(|root| self.holder_of(root)) else {
            return false;
        };
        if seen.reached(binding.start_byte) {
            return true;
        }
        let Some(root) = self.chain_root(left) else {
            return false;
        };
        let leaves = self.walk_leaves(input, root, seen);
        !leaves.is_empty() && leaves.iter().all(|leaf| leaf.fresh)
    }

    /// The nearest callable around `node` is the owner of the fact.
    fn in_owner(&self, input: &GuardInput<'a>, node: Node<'a>) -> bool {
        std::iter::successors(node.parent(), Node::parent)
            .find(|ancestor| is_owner(*ancestor))
            .is_some_and(|ancestor| ancestor.id() == input.owner.id())
    }

    fn use_accounted(
        &mut self,
        input: &GuardInput<'a>,
        occurrence: Node<'a>,
        writes: &BTreeSet<AstSpan>,
        seen: &mut Seen,
        stores: &mut Vec<Node<'a>>,
    ) -> bool {
        let mut value = occurrence;
        // Reached through at least one member or subscript step: a slot of the binding.
        let mut stepped = false;
        if writes
            .iter()
            .any(|write| write.start_byte == occurrence.start_byte())
        {
            // A write of the binding itself: the walk follows what it assigns. The value of an
            // assignment expression goes on to whatever holds it.
            match occurrence.parent() {
                Some(parent)
                    if parent.kind() == "assignment_expression"
                        && field(parent, "left") == Some(occurrence) =>
                {
                    value = parent;
                }
                _ => return true,
            }
        }
        for _ in 0..CARRY {
            let Some(parent) = value.parent() else {
                return false;
            };
            match parent.kind() {
                // Erased-type and grouping syntax: the same value.
                "parenthesized_expression"
                | "non_null_expression"
                | "as_expression"
                | "satisfies_expression"
                | "type_assertion"
                | "array"
                | "object" => value = parent,
                "pair" if field(parent, "value") == Some(value) => match parent.parent() {
                    Some(object) => value = object,
                    None => return false,
                },
                "member_expression" | "subscript_expression" => {
                    if field(parent, "object") == Some(value) {
                        value = parent;
                        stepped = true;
                    } else {
                        // The key of a lookup is only read.
                        return parent.kind() == "subscript_expression"
                            && field(parent, "index") == Some(value);
                    }
                }
                "expression_statement" => return true,
                "return_statement" => return self.in_owner(input, parent),
                // Earlier operands are evaluated and dropped (the TSX variants of the graded
                // rows hold the store as one); the last carries the value.
                "sequence_expression" => {
                    if children(parent).last() != Some(value) {
                        return true;
                    }
                    value = parent;
                }
                // A comparison reads the value without running its code; every other
                // operator (`+`, `<`, `instanceof`, ...) converts it, and the logical ones
                // carry it on.
                "binary_expression" => {
                    // A private brand test (`#x in value`) runs no trap either.
                    let brand = operator(parent, self.file) == "in"
                        && field(parent, "left")
                            .is_some_and(|left| left.kind() == "private_property_identifier");
                    return brand
                        || matches!(operator(parent, self.file), "==" | "!=" | "===" | "!==");
                }
                "unary_expression" => {
                    return matches!(operator(parent, self.file), "typeof" | "!" | "void")
                }
                "variable_declarator" => {
                    if field(parent, "value") != Some(value) {
                        return false;
                    }
                    let Some(holder) = field(parent, "name").and_then(|name| self.holder_of(name))
                    else {
                        return false;
                    };
                    seen.flows.insert(holder.0.start_byte, holder);
                    return true;
                }
                "assignment_expression" | "augmented_assignment_expression" => {
                    let op = if parent.kind() == "assignment_expression" {
                        "="
                    } else {
                        operator(parent, self.file)
                    };
                    let carries = matches!(op, "=" | "||=" | "&&=" | "??=");
                    if field(parent, "right") == Some(value) {
                        if !carries {
                            return true;
                        }
                        // A plain variable receives the value. A store into another object
                        // runs its setter or trap with the value, so the object must itself be
                        // proven fresh by this walk.
                        let Some(left) = field(parent, "left").map(peel) else {
                            return false;
                        };
                        if !identifier(left) && !self.fresh_target(input, left, seen) {
                            return false;
                        }
                        let Some(holder) = self.chain_root(left).and_then(|r| self.holder_of(r))
                        else {
                            return false;
                        };
                        seen.flows.insert(holder.0.start_byte, holder);
                        value = parent;
                    } else if field(parent, "left") == Some(value) {
                        // The fact's own store is one more store, when it can write a slot that
                        // a later step reads: its value is walked like any other.
                        let own =
                            parent.id() == input.store.id() || value.id() == input.target.id();
                        if own && !(stepped && carries) {
                            return true;
                        }
                        if !stepped || !carries {
                            return false;
                        }
                        match field(parent, "right") {
                            Some(right) => stores.push(right),
                            None => return false,
                        }
                        value = parent;
                        stepped = false;
                    } else {
                        return false;
                    }
                }
                "arguments" => {
                    let Some(call) = parent.parent() else {
                        return false;
                    };
                    let position = children(parent).position(|arg| arg == value);
                    let args: Vec<_> = children(parent).map(peel).collect();
                    return match call.kind() {
                        "new_expression" => self.retaining_constructor(call),
                        "call_expression" => {
                            // An own-slot presence check reads the object and a key.
                            if let Some(check) = self.own_call(call) {
                                let path: &[&str] = if check.legacy {
                                    &["Object", "prototype", "hasOwnProperty"]
                                } else {
                                    &["Object", "hasOwn"]
                                };
                                return self.native(call, check.namespace, path)
                                    && (!check.legacy
                                        || self
                                            .unwritten(call, &["Function", "prototype", "call"]));
                            }
                            // A membership test on a local native collection keeps nothing.
                            if position == Some(0) && self.membership_test(call) {
                                return true;
                            }
                            let Some(callee) = field(call, "function")
                                .and_then(|callee| self.native_path(callee))
                                .map(|path| path.join("."))
                            else {
                                return false;
                            };
                            let Some(position) = position else {
                                return false;
                            };
                            match callee.as_str() {
                                // The deep copy reads its argument and keeps nothing of it.
                                "structuredClone" => position == 0 && args.len() == 1,
                                // A new object with the argument as its prototype: the result is
                                // one more holder of the slots, and a getter of the descriptors
                                // runs with it as `this`.
                                "Object.create" if position == 0 && args.len() == 1 => {
                                    value = call;
                                    continue;
                                }
                                // The slots are copied into the first argument, by assignment: a
                                // setter of the target, or of its prototype, receives each one.
                                "Object.assign" if position > 0 => {
                                    // The target is a fresh literal or an object with no
                                    // prototype; a named target is not admitted.
                                    match args.first() {
                                        Some(first)
                                            if self.plain_literal(*first)
                                                || self.plain_object(*first) => {}
                                        _ => return false,
                                    }
                                    value = call;
                                    continue;
                                }
                                _ => false,
                            }
                        }
                        _ => false,
                    };
                }
                _ => return false,
            }
        }
        false
    }

    /// A new object with no prototype, or one that is a plain literal: no setter to run.
    fn plain_object(&mut self, node: Node<'a>) -> bool {
        let Some(path) = (node.kind() == "call_expression")
            .then(|| field(node, "function"))
            .flatten()
            .and_then(|callee| self.native_path(callee))
        else {
            return false;
        };
        let Some([prototype]) = self.args(node) else {
            return false;
        };
        path == ["Object", "create"]
            && (prototype.kind() == "null" || self.plain_literal(prototype))
    }

    /// `collection.has(value)` on a local built by an unshadowed native `Set`, `WeakSet`, `Map` or
    /// `WeakMap`, whose every other occurrence is a call of one of its methods: the test reads
    /// the argument and keeps nothing of it.
    fn membership_test(&mut self, call: Node<'a>) -> bool {
        let Some((collection, "has")) = self.method(call) else {
            return false;
        };
        let Some((binding, name)) = self.holder_of(collection) else {
            return false;
        };
        let Some(constructor) = self.initializer(collection) else {
            return false;
        };
        let Some(path) = (constructor.kind() == "new_expression")
            .then(|| field(constructor, "constructor"))
            .flatten()
            .and_then(|callee| self.native_path(callee))
        else {
            return false;
        };
        matches!(path.as_slice(), ["Set" | "WeakSet" | "Map" | "WeakMap"])
            && !self.natives.written(&[path[0], "prototype", "has"])
            && self.only_called(&binding, &name)
    }

    /// Every occurrence of the binding is its declaration or the object of a method call.
    fn only_called(&mut self, binding: &AstSpan, name: &str) -> bool {
        let mut nodes = vec![self.file.tree.root_node()];
        while let Some(node) = nodes.pop() {
            if !self.spend(node.named_child_count() + 1) {
                return false;
            }
            if identifier(node) && self.bindings.canonical(self.text(node)) == name {
                match self.binds(node, name) {
                    Err(TooDeep) => return false,
                    Ok(Some(span)) if span.start_byte == binding.start_byte => {
                        let declaration = node.parent().is_some_and(|parent| {
                            parent.kind() == "variable_declarator"
                                && field(parent, "name") == Some(node)
                        });
                        let called = node
                            .parent()
                            .filter(|member| {
                                member.kind() == "member_expression"
                                    && field(*member, "object") == Some(node)
                            })
                            .and_then(|member| member.parent().map(|call| (member, call)))
                            .is_some_and(|(member, call)| {
                                call.kind() == "call_expression"
                                    && field(call, "function") == Some(member)
                            });
                        if !declaration && !called {
                            return false;
                        }
                    }
                    Ok(_) => {}
                }
            }
            nodes.extend(children(node));
        }
        true
    }

    /// `new WeakSet(..)` on the unshadowed global keeps its elements as keys it never gives back.
    fn retaining_constructor(&mut self, construction: Node<'a>) -> bool {
        field(construction, "constructor")
            .and_then(|callee| self.native_path(callee))
            .is_some_and(|path| path == ["WeakSet"])
    }
}
