//! The occurrence rule of the receiver-start proof. A walk that steps below a binding (a formal
//! of the owner, or a local or module-level container) relies on what the binding holds, so
//! every occurrence of it in the file, nested callables and module level included, must be one
//! the walk accounts for. Anything else (a call argument, an alias initializer, a destructuring
//! or `for` target, a native mutator, a callback that stores, an escaping use) can put a shared
//! built-in object into a slot the walk reads, and makes the start not fresh.
use super::start::Seen;
use super::*;

/// Natives that only read their arguments and return a boolean, strings or a deep copy.
const READ_ONLY: [&str; 8] = [
    "structuredClone",
    "Object.hasOwn",
    "Object.keys",
    "Object.getOwnPropertyNames",
    "Reflect.has",
    "Reflect.ownKeys",
    "Array.isArray",
    "JSON.stringify",
];

/// Most steps a use is followed through the expressions that carry its value.
const CARRY: usize = 64;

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
            if identifier(node)
                && self.bindings.canonical(self.text(node)) == name
                && self.binds(node, name) == Some(binding.start_byte)
                && !self.use_accounted(input, node, writes, seen, stores)
            {
                return false;
            }
            nodes.extend(children(node));
        }
        true
    }

    /// The binding an identifier occurrence resolves to, by lexical scope.
    fn binds(&self, node: Node<'a>, name: &str) -> Option<usize> {
        let scope = std::iter::successors(Some(node), Node::parent)
            .take(128)
            .find(|scope| is_scope(*scope))?;
        self.bindings
            .lexical_entry(scope, node, name)
            .and_then(Option::as_ref)
            .map(|span| span.start_byte)
    }

    fn binding_of(&self, node: Node<'a>) -> Option<usize> {
        let node = peel(node);
        if !identifier(node) {
            return None;
        }
        let name = self.bindings.canonical(self.text(node));
        self.binds(node, name)
    }

    /// The root identifier of a member or subscript chain.
    fn chain_root(&self, node: Node<'a>) -> Option<Node<'a>> {
        let mut chain = peel(node);
        while matches!(chain.kind(), "member_expression" | "subscript_expression") {
            chain = peel(field(chain, "object")?);
        }
        identifier(chain).then_some(chain)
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
                "parenthesized_expression"
                | "non_null_expression"
                | "as_expression"
                | "satisfies_expression"
                | "type_assertion"
                | "array" => value = parent,
                "object" => value = parent,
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
                "expression_statement" | "template_substitution" | "computed_property_name" => {
                    return true
                }
                "if_statement" | "while_statement" | "do_statement" | "switch_statement"
                | "for_statement" => return true,
                "for_in_statement" => {
                    // Only the keys of a `for ... in` are taken from the binding.
                    return field(parent, "right") == Some(value)
                        && operator(parent, self.file) == "in";
                }
                "return_statement" => return self.in_owner(input, parent),
                "arrow_function" => {
                    return field(parent, "body") == Some(value) && parent.id() == input.owner.id()
                }
                "ternary_expression" => {
                    if field(parent, "condition") == Some(value) {
                        return true;
                    }
                    value = parent;
                }
                "sequence_expression" => {
                    if children(parent).last() != Some(value) {
                        return true;
                    }
                    value = parent;
                }
                "binary_expression" => {
                    if !matches!(operator(parent, self.file), "||" | "&&" | "??") {
                        return true;
                    }
                    value = parent;
                }
                "unary_expression" => return operator(parent, self.file) != "delete",
                "variable_declarator" => {
                    if field(parent, "value") != Some(value) {
                        return false;
                    }
                    let Some(holder) = field(parent, "name").and_then(|name| self.binding_of(name))
                    else {
                        return false;
                    };
                    seen.flows.insert(holder);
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
                        let Some(holder) = field(parent, "left")
                            .and_then(|left| self.chain_root(left))
                            .and_then(|root| self.binding_of(root))
                        else {
                            return false;
                        };
                        seen.flows.insert(holder);
                        value = parent;
                    } else if field(parent, "left") == Some(value) {
                        if parent.id() == input.store.id() || value.id() == input.target.id() {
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
                                name if READ_ONLY.contains(&name) => true,
                                // A new object with the argument as its prototype: a store
                                // through the result lands on the result.
                                "Object.create" if position == 0 => true,
                                // The result holds a copy of the slots: the value goes on.
                                "Array.from" | "Array.of" | "Object.fromEntries" => {
                                    value = call;
                                    continue;
                                }
                                // The slots are copied into the first argument.
                                "Object.assign" if position > 0 => {
                                    let into = children(parent).next().map(peel);
                                    match into {
                                        Some(first)
                                            if matches!(first.kind(), "object" | "array")
                                                || self.creates_object(first) => {}
                                        Some(first) => match self.binding_of(first) {
                                            Some(holder) => {
                                                seen.flows.insert(holder);
                                            }
                                            None => return false,
                                        },
                                        None => return false,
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

    /// A call of the native `Object.create`: a new ordinary object.
    fn creates_object(&mut self, node: Node<'a>) -> bool {
        node.kind() == "call_expression"
            && field(node, "function")
                .and_then(|callee| self.native_path(callee))
                .is_some_and(|path| path == ["Object", "create"])
    }

    /// `new WeakSet(..)` on the unshadowed global keeps its elements as keys it never gives back.
    fn retaining_constructor(&mut self, construction: Node<'a>) -> bool {
        field(construction, "constructor")
            .and_then(|callee| self.native_path(callee))
            .is_some_and(|path| path == ["WeakSet"])
    }
}
